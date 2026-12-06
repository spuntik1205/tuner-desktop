use anyhow::Context;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::{NewWindowResponse, PageLoadEvent, WebContext, WebViewBuilder};

pub const AUTH_COOKIE_PREFIX: &str = "TUNER_AUTH_COOKIE:";
const YTM_SIGNIN_URL: &str =
    "https://accounts.google.com/ServiceLogin?service=youtube&hl=en&continue=https%3A%2F%2Fmusic.youtube.com%2F";

#[derive(Debug, Clone)]
enum AuthEvent {
    PollCookies,
    PageFinishedYtm,
    NavigateSameTab(String),
}

/// Opens a native desktop webview pointed at Google / YouTube Music sign-in.
/// When authentication succeeds and the session lands on `music.youtube.com`
/// with valid SAPISID/SID cookies, prints `TUNER_AUTH_COOKIE:<header>` to
/// stdout and exits.
pub fn run_auth_window(profile_dir: PathBuf, fresh: bool) -> anyhow::Result<()> {
    if fresh && profile_dir.exists() {
        let _ = std::fs::remove_dir_all(&profile_dir);
    }
    std::fs::create_dir_all(&profile_dir)
        .with_context(|| format!("failed to prepare webview profile at {}", profile_dir.display()))?;

    let event_loop = EventLoopBuilder::<AuthEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("Sign in to YouTube Music — Tuner")
        .with_inner_size(LogicalSize::new(500.0, 720.0))
        .with_min_inner_size(LogicalSize::new(400.0, 520.0))
        .build(&event_loop)
        .context("failed to open native sign-in window")?;

    let mut web_context = WebContext::new(Some(profile_dir));
    let finish_proxy = proxy.clone();
    let popup_proxy = proxy.clone();

    #[allow(unused_mut)]
    let mut builder = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_url(YTM_SIGNIN_URL)
        .with_on_page_load_handler(move |event, url| {
            if matches!(event, PageLoadEvent::Finished) && is_music_ytm_url(&url) {
                let _ = finish_proxy.send_event(AuthEvent::PageFinishedYtm);
            }
        })
        .with_new_window_req_handler(move |url, _features| {
            if is_allowed_signin_navigation(&url) {
                let _ = popup_proxy.send_event(AuthEvent::NavigateSameTab(url));
            }
            NewWindowResponse::Deny
        });

    // Edge WebView2 on Windows already carries a Chromium identity trusted by
    // Google Sign-In. On Unix (macOS WKWebView and Linux WebKitGTK), the
    // default embedded WebView UA lacks `Version/... Safari/...`, which causes
    // YouTube Music to report "Your browser isn't optimized for YouTube Music".
    #[cfg(unix)]
    {
        builder = builder.with_user_agent(
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
        );
    }

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    let webview = builder
        .build(&window)
        .context("failed to initialize WebView for YouTube Music login")?;

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window
            .default_vbox()
            .context("GTK window missing default vbox container")?;
        builder
            .build_gtk(vbox)
            .context("failed to initialize WebKitGTK view for YouTube Music login")?
    };

    let stop_flag = Arc::new(AtomicBool::new(false));
    let thread_stop = Arc::clone(&stop_flag);
    let poll_proxy = proxy.clone();
    std::thread::spawn(move || {
        while !thread_stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(350));
            if thread_stop.load(Ordering::Relaxed) {
                break;
            }
            if poll_proxy.send_event(AuthEvent::PollCookies).is_err() {
                break;
            }
        }
    });

    let mut page_finished_ytm = false;
    let mut stable_ticks: u8 = 0;
    let mut emitted = false;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        let _keep = (&window, &web_context);

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                stop_flag.store(true, Ordering::Relaxed);
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(AuthEvent::NavigateSameTab(url)) => {
                let _ = webview.load_url(&url);
            }
            Event::UserEvent(AuthEvent::PageFinishedYtm) => {
                page_finished_ytm = true;
                if !emitted {
                    if let Some(header) = try_capture_cookie_header(&webview) {
                        emit_cookie_and_exit(&header, &stop_flag, control_flow, &mut emitted);
                    }
                }
            }
            Event::UserEvent(AuthEvent::PollCookies) if !emitted => {
                let current_url = webview.url().unwrap_or_default();
                if is_music_ytm_url(&current_url) {
                    if let Some(header) = try_capture_cookie_header(&webview) {
                        stable_ticks = stable_ticks.saturating_add(1);
                        if page_finished_ytm || stable_ticks >= 2 {
                            emit_cookie_and_exit(&header, &stop_flag, control_flow, &mut emitted);
                        }
                    } else {
                        stable_ticks = 0;
                    }
                } else {
                    page_finished_ytm = false;
                    stable_ticks = 0;
                }
            }
            _ => {}
        }
    });
}

fn emit_cookie_and_exit(
    header: &str,
    stop_flag: &Arc<AtomicBool>,
    control_flow: &mut ControlFlow,
    emitted: &mut bool,
) {
    *emitted = true;
    stop_flag.store(true, Ordering::Relaxed);
    let mut stdout = std::io::stdout().lock();
    let _ = writeln!(stdout, "{AUTH_COOKIE_PREFIX}{header}");
    let _ = stdout.flush();
    *control_flow = ControlFlow::Exit;
}

fn try_capture_cookie_header(webview: &wry::WebView) -> Option<String> {
    let url = webview.url().ok()?;
    if !is_music_ytm_url(&url) {
        return None;
    }

    let mut cookies = BTreeMap::<String, String>::new();

    // Note: On macOS WKWebView, `wry::WebView::cookies_for_url` performs an exact
    // `cookie.domain() == url.domain()` check and drops `.youtube.com` cookies.
    // Reading `webview.cookies()` and matching `youtube.com` subdomains captures
    // `SAPISID`, `__Secure-3PAPISID`, and `SID` reliably across all platforms.
    if let Ok(all) = webview.cookies() {
        let mut scoped: Vec<(u8, String, String)> = Vec::new();
        for c in all {
            let domain = c
                .domain()
                .unwrap_or_default()
                .trim()
                .trim_start_matches('.')
                .to_ascii_lowercase();
            let priority = if domain == "music.youtube.com" {
                2
            } else if domain == "www.youtube.com" {
                1
            } else if domain == "youtube.com" || domain.ends_with(".youtube.com") {
                0
            } else {
                continue;
            };
            let name = c.name().trim();
            let value = c.value().trim();
            if !name.is_empty() && !value.is_empty() {
                scoped.push((priority, name.to_string(), value.to_string()));
            }
        }
        scoped.sort_by_key(|(prio, _, _)| *prio);
        for (_, name, value) in scoped {
            cookies.insert(name, value);
        }
    }

    if cookies.is_empty() {
        for target in ["https://www.youtube.com/", "https://music.youtube.com/"] {
            if let Ok(list) = webview.cookies_for_url(target) {
                for c in list {
                    let name = c.name().trim();
                    let value = c.value().trim();
                    if !name.is_empty() && !value.is_empty() {
                        cookies.insert(name.to_string(), value.to_string());
                    }
                }
            }
        }
    }

    if cookies.is_empty() {
        return None;
    }

    let joined = cookies
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ");

    crate::ytm::parse_ytm_cookie_input(&joined).ok()
}

fn is_music_ytm_url(raw: &str) -> bool {
    let Some(rest) = raw.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    host.eq_ignore_ascii_case("music.youtube.com")
}

fn is_allowed_signin_navigation(raw: &str) -> bool {
    let Some(rest) = raw.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#', ':']).next().unwrap_or("").to_ascii_lowercase();
    host == "accounts.google.com"
        || host == "music.youtube.com"
        || host == "www.youtube.com"
        || host == "consent.youtube.com"
        || host == "consent.google.com"
        || host == "myaccount.google.com"
}
