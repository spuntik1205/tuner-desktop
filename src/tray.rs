//! The icon near the clock that controls Tuner while its window is closed.

use tokio::sync::mpsc::UnboundedSender;

/// Requests from outside Tuner's own windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellEvent {
    Show,
    PlayPause,
    Next,
    Previous,
    Quit,
}

const MENU: [(&str, ShellEvent); 5] = [
    ("Open Tuner", ShellEvent::Show),
    ("Play / Pause", ShellEvent::PlayPause),
    ("Next", ShellEvent::Next),
    ("Previous", ShellEvent::Previous),
    ("Quit", ShellEvent::Quit),
];

fn logo(size: u32) -> Option<image::RgbaImage> {
    let img = image::load_from_memory(include_bytes!("../assets/logo.png")).ok()?;
    Some(img.resize_exact(size, size, image::imageops::FilterType::Lanczos3).to_rgba8())
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use ksni::blocking::{Handle, TrayMethods};
    use ksni::menu::StandardItem;

    struct Icon {
        tx: UnboundedSender<ShellEvent>,
        pixmap: Vec<ksni::Icon>,
        title: String,
    }

    impl ksni::Tray for Icon {
        fn id(&self) -> String {
            "tuner".into()
        }
        fn title(&self) -> String {
            self.title.clone()
        }
        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            self.pixmap.clone()
        }
        fn tool_tip(&self) -> ksni::ToolTip {
            ksni::ToolTip { title: self.title.clone(), ..Default::default() }
        }
        fn activate(&mut self, _x: i32, _y: i32) {
            let _ = self.tx.send(ShellEvent::Show);
        }
        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            MENU.iter()
                .map(|(label, event)| {
                    let event = *event;
                    StandardItem {
                        label: (*label).into(),
                        activate: Box::new(move |icon: &mut Self| {
                            let _ = icon.tx.send(event);
                        }),
                        ..Default::default()
                    }
                    .into()
                })
                .collect()
        }
    }

    pub struct Tray(Handle<Icon>);

    impl Tray {
        pub fn new(tx: UnboundedSender<ShellEvent>) -> Option<Self> {
            let mut img = logo(64)?;
            for px in img.pixels_mut() {
                px.0.rotate_right(1); // RGBA to ARGB
            }
            let pixmap = vec![ksni::Icon { width: 64, height: 64, data: img.into_raw() }];
            let icon = Icon { tx, pixmap, title: "Tuner".into() };
            // Fails on desktops without a tray, such as plain GNOME.
            icon.spawn()
                .map_err(|e| tracing::info!("No tray icon: {e}"))
                .ok()
                .map(Self)
        }

        pub fn set_title(&self, title: String) {
            self.0.update(|icon| icon.title = title);
        }
    }

    impl Drop for Tray {
        fn drop(&mut self) {
            self.0.shutdown();
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    use super::*;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    pub struct Tray(TrayIcon);

    impl Tray {
        /// Must be called on the main thread while the event loop runs.
        pub fn new(tx: UnboundedSender<ShellEvent>) -> Option<Self> {
            let menu = Menu::new();
            for (at, (label, _)) in MENU.iter().enumerate() {
                menu.append(&MenuItem::with_id(at.to_string(), label, true, None)).ok()?;
            }
            let menu_tx = tx.clone();
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
                let at = event.id().0.parse::<usize>().ok();
                if let Some((_, event)) = at.and_then(|at| MENU.get(at)) {
                    let _ = menu_tx.send(*event);
                }
            })));
            TrayIconEvent::set_event_handler(Some(move |event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    let _ = tx.send(ShellEvent::Show);
                }
            }));
            let icon = tray_icon::Icon::from_rgba(logo(32)?.into_raw(), 32, 32).ok()?;
            TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(cfg!(target_os = "macos"))
                .with_tooltip("Tuner")
                .with_icon(icon)
                .build()
                .ok()
                .map(Self)
        }

        pub fn set_title(&self, title: String) {
            // Windows cuts off or refuses longer texts.
            let title: String = title.chars().take(100).collect();
            let _ = self.0.set_tooltip(Some(title));
        }
    }
}

pub use platform::Tray;
