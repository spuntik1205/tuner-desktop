//! Views of the features in `app/features.rs`.

use super::*;
use crate::app::{FeatureMsg, SleepChoice, WELCOME_PAGES};
use crate::model::LyricsExtraMode;
use crate::translate::LANGUAGES;
use iced::widget::column;

fn semibold(p: TunerPalette) -> Font {
    Font { weight: Weight::Semibold, ..p.font }
}

fn feature_toggle<'a>(app: &TunerApp, p: TunerPalette, key: ToggleKey, on: bool) -> Element<'a, Message> {
    animated_toggler(on, app.toggle_anims[key as usize], p, move |on| {
        FeatureMsg::SetToggle(key, on).into()
    })
}

fn small_button<'a>(label: &'a str, msg: Option<Message>, p: TunerPalette) -> Element<'a, Message> {
    button(text(label).font(p.font).size(12))
        .on_press_maybe(msg)
        .padding([7, 13])
        .style(hero_glass_button(p, false, 999.0))
        .into()
}

fn main_button<'a>(label: &'a str, msg: Option<Message>, p: TunerPalette) -> Element<'a, Message> {
    let Some(msg) = msg else {
        return button(text(label).font(p.font).size(12).color(p.text_muted))
            .padding([7, 13])
            .style(hero_glass_button(p, false, 999.0))
            .into();
    };
    button(text(label).font(p.font).size(12).color(p.accent_fg))
        .on_press(msg)
        .padding([7, 13])
        .style(accent_button(p, 999.0))
        .into()
}

fn section<'a>(
    title: &str,
    rows: Vec<Element<'a, Message>>,
    p: TunerPalette,
) -> Element<'a, Message> {
    let mut col = column![section_heading(title, p)].spacing(12);
    for row in rows {
        col = col.push(row);
    }
    container(col).padding(16).width(Length::Fill).style(list_panel(p, 14.0)).into()
}

// ---- Settings

pub fn sleep_picker<'a>(app: &TunerApp, p: TunerPalette) -> Element<'a, Message> {
    pick_list(SleepChoice::ALL, Some(app.features.sleep_choice), |c| {
        FeatureMsg::SetSleepTimer(c).into()
    })
    .font(p.font)
    .text_size(12)
    .padding([5, 10])
    .style(dark_pick_list(p))
    .menu_style(dark_pick_list_menu(p))
    .into()
}

pub fn sleep_label(app: &TunerApp) -> String {
    match app.sleep_minutes_left() {
        Some(left) => format!("Sleep timer · {left} min left"),
        None => "Sleep timer".to_string(),
    }
}

fn background_rows<'a>(app: &TunerApp, p: TunerPalette) -> Vec<Element<'a, Message>> {
    let s = &app.settings;
    vec![
        setting_row(
            "Keep Playing When Closed",
            "Closing the window leaves Tuner running. Get it back from the tray icon or by opening Tuner again",
            feature_toggle(app, p, ToggleKey::CloseToBackground, s.close_to_background),
            p,
        ),
        setting_row(
            "Start With the Computer",
            "Opens Tuner in the background when you log in",
            feature_toggle(app, p, ToggleKey::StartWithSystem, s.start_with_system),
            p,
        ),
        setting_row(
            "Song Notifications",
            "Show the new song when Tuner is not in front",
            feature_toggle(app, p, ToggleKey::NotifyTrackChange, s.notify_track_change),
            p,
        ),
    ]
}

pub fn everyday_section<'a>(app: &TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let mut rows = background_rows(app, p);
    rows.push(setting_row(
        "Sync Likes",
        "Hearts you give in Tuner also appear in your YouTube Music account",
        feature_toggle(app, p, ToggleKey::SyncLikes, app.settings.sync_likes),
        p,
    ));
    rows.push(setting_row(
        &sleep_label(app),
        "Stop the music after a while",
        sleep_picker(app, p),
        p,
    ));
    section("Everyday Use", rows, p)
}

pub fn lyrics_extras_rows<'a>(app: &TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let mode = app.settings.lyrics_extras;
    let mut rows = column![setting_row(
        "Below Each Line",
        "Show how to pronounce other scripts, and a translation. Sends the lyrics to Google Translate",
        pick_list(LyricsExtraMode::ALL, Some(mode), |m| FeatureMsg::SetLyricsExtras(m).into())
            .font(p.font)
            .padding([8, 12])
            .style(dark_pick_list(p))
            .menu_style(dark_pick_list_menu(p))
            .into(),
        p,
    )]
    .spacing(12);
    if mode.translated() {
        let names: Vec<String> = LANGUAGES.iter().map(|(_, name)| name.to_string()).collect();
        let current = LANGUAGES
            .iter()
            .find(|(code, _)| *code == app.settings.lyrics_language)
            .map(|(_, name)| name.to_string());
        rows = rows.push(setting_row(
            "Translate To",
            "Language of the translated lyrics",
            pick_list(names, current, |name| FeatureMsg::SetLyricsLanguage(name).into())
                .font(p.font)
                .padding([8, 12])
                .style(dark_pick_list(p))
                .menu_style(dark_pick_list_menu(p))
                .into(),
            p,
        ));
    }
    rows.into()
}

pub fn lastfm_section<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let mut rows = Vec::new();
    if let Some((name, _)) = &app.settings.lastfm_session {
        rows.push(setting_row(
            &format!("Connected as {name}"),
            "Songs you listen to appear on your Last.fm profile",
            small_button("Disconnect", Some(FeatureMsg::LastFmDisconnect.into()), p),
            p,
        ));
        return section("Last.fm", rows, p);
    }

    if crate::lastfm::ApiAccount::built_in().is_none() {
        rows.push(setting_row(
            "API Account",
            "This build has no Last.fm key of its own. Create a free one, then enter both values",
            small_button(
                "Create One",
                Some(Message::OpenUrl("https://www.last.fm/api/account/create".to_string())),
                p,
            ),
            p,
        ));
        let field = |hint: &'a str, value: &'a str, msg: fn(String) -> FeatureMsg| {
            text_input(hint, value)
                .font(p.font)
                .on_input(move |v| msg(v).into())
                .padding([8, 12])
                .size(12)
                .style(search_input(p, 8.0))
        };
        rows.push(
            row![
                field("API key", &app.settings.lastfm_api_key, FeatureMsg::LastFmKeyChanged),
                field("Shared secret", &app.settings.lastfm_api_secret, FeatureMsg::LastFmSecretChanged)
                    .secure(true),
            ]
            .spacing(8)
            .into(),
        );
    }

    let idle = !app.features.lastfm_busy;
    if app.features.lastfm_token.is_some() {
        rows.push(setting_row(
            "Allow Tuner on the Last.fm Page",
            "Confirm in your browser first, then finish here",
            row![
                small_button("Open Again", idle.then(|| FeatureMsg::LastFmConnect.into()), p),
                main_button("I Allowed It", idle.then(|| FeatureMsg::LastFmFinish.into()), p),
            ]
            .spacing(8)
            .into(),
            p,
        ));
    } else {
        let ready = idle && app.lastfm_api().is_some();
        rows.push(setting_row(
            "Scrobbling",
            "Keep a record of the songs you listen to on Last.fm",
            main_button("Connect", ready.then(|| FeatureMsg::LastFmConnect.into()), p),
            p,
        ));
    }
    section("Last.fm", rows, p)
}

// ---- Downloads

pub fn download_all_button<'a>(tracks: &'a [Track], p: TunerPalette) -> Element<'a, Message> {
    let msg = move || FeatureMsg::Download(tracks.to_vec()).into();
    let content = icons::icon(icons::DOWNLOAD, 15.0, p.text_primary);
    let mut btn = button(content).padding([9, 13]).style(hero_glass_button(p, false, 999.0));
    if !tracks.is_empty() {
        btn = btn.on_press_with(msg);
    }
    btn.into()
}

pub fn download_track_button<'a>(app: &TunerApp, p: TunerPalette, track: &Track) -> Element<'a, Message> {
    let saved = app.downloads.contains(&track.id);
    let waiting = app.features.downloading.as_ref().is_some_and(|t| t.id == track.id);
    let color = if saved || waiting { p.accent } else { p.text_secondary };
    let msg = if saved {
        FeatureMsg::RemoveDownload(track.id.clone())
    } else {
        FeatureMsg::Download(vec![track.clone()])
    };
    let icon = if saved { icons::DOWNLOAD_DONE } else { icons::DOWNLOAD };
    button(icons::icon(icon, 15.0, color))
        .on_press_maybe((!waiting).then(|| msg.into()))
        .padding(6)
        .style(ghost_button(p, saved))
        .into()
}

pub fn downloads_tab<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let mut content = column![].spacing(14);
    if app.features.offline {
        content = content.push(
            container(
                row![
                    text("You are listening offline. Only downloaded songs can be played.")
                        .font(p.font)
                        .size(13)
                        .width(Length::Fill),
                    small_button("Reconnect", Some(FeatureMsg::Reconnect.into()), p),
                ]
                .align_y(Alignment::Center),
            )
            .padding([10, 14])
            .style(surface_panel(p, 10.0)),
        );
    }
    if let Some(track) = &app.features.downloading {
        let left = app.features.download_queue.len();
        let more = if left > 0 { format!(" · {left} more") } else { String::new() };
        content = content.push(
            container(
                row![
                    icons::icon(icons::DOWNLOAD, 15.0, p.accent),
                    text(format!("Downloading \"{}\"{more}", track.title))
                        .font(p.font)
                        .size(13)
                        .width(Length::Fill),
                    small_button("Cancel", Some(FeatureMsg::CancelDownloads.into()), p),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([10, 14])
            .style(surface_panel(p, 10.0)),
        );
    }
    let tracks = &app.downloads.tracks;
    if tracks.is_empty() {
        return content
            .push(
                text("Nothing downloaded yet. Use the download button on a song, album or playlist to listen without internet.")
                    .font(p.font)
                    .size(14)
                    .color(p.text_muted),
            )
            .into();
    }
    content = content.push(
        row![
            button(
                row![
                    icons::icon(icons::PLAY, 14.0, p.accent_fg),
                    text("Play Downloads").font(p.font).size(13).color(p.accent_fg),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .on_press_with(|| Message::PlayListAt { tracks: app.downloads.list(), index: 0 })
            .padding([9, 18])
            .style(accent_button(p, 999.0)),
            button(icons::icon(icons::SHUFFLE, 15.0, p.text_primary))
                .on_press_with(|| Message::ShuffleList(app.downloads.list()))
                .padding([9, 13])
                .style(hero_glass_button(p, false, 999.0)),
            text(format!("{} songs · {:.0} MB", tracks.len(), app.downloads.size_mb()))
                .font(p.font)
                .size(12)
                .color(p.text_muted),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    );
    let mut list = column![].spacing(4);
    for (i, item) in tracks.iter().enumerate() {
        list = list.push(track_row(app, p, &item.track, Some(i + 1), || app.downloads.list(), i));
    }
    content.push(container(list).padding(10).style(list_panel(p, 14.0))).into()
}

// ---- Add to playlist

pub fn account_playlist_buttons<'a>(
    app: &'a TunerApp,
    p: TunerPalette,
    track: &'a Track,
) -> Element<'a, Message> {
    let note = |s: &'a str| text(s).font(p.font).size(12).color(p.text_muted);
    let mut items = column![].spacing(6);
    match &app.features.account_playlists {
        None => items = items.push(note("Loading your YouTube Music playlists…")),
        Some(playlists) => {
            if !playlists.is_empty() {
                items = items.push(note("In your YouTube Music account"));
            }
            for (id, title) in playlists {
                items = items.push(
                    button(
                        row![
                            icons::icon(icons::PLAYLIST, 15.0, p.accent),
                            text(title).font(p.font).size(14),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .on_press_with(move || {
                        FeatureMsg::AddToAccountPlaylist {
                            id: id.clone(),
                            title: title.clone(),
                            track: track.clone(),
                        }
                        .into()
                    })
                    .width(Length::Fill)
                    .padding([10, 12])
                    .style(track_row_button(p, false)),
                );
            }
            if !app.library.playlists.is_empty() {
                items = items.push(note("Only on this computer"));
            }
        }
    }
    items.into()
}

// ---- Lyrics

/// A lyrics line with its romanization and translation below it.
pub fn with_line_extras<'a>(
    app: &'a TunerApp,
    line: usize,
    elem: Element<'a, Message>,
    size: u16,
    active: bool,
    p: TunerPalette,
) -> Element<'a, Message> {
    let mut extras = app.line_extras(line).peekable();
    if extras.peek().is_none() {
        return elem;
    }
    let alpha = if active { 0.78 } else { 0.30 };
    let mut col = column![elem].spacing(2);
    for extra in extras {
        col = col.push(
            text(extra)
                .font(p.font)
                .size(f32::from(size) * 0.62 + 1.0)
                .color(Color::from_rgba(1.0, 1.0, 1.0, alpha)),
        );
    }
    col.into()
}

// ---- First start

pub fn welcome_view<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let page = app.features.welcome_page;
    let (title, intro, body): (&str, &str, Element<'a, Message>) = match page {
        0 => (
            "Welcome to Tuner",
            "Your YouTube Music, in an app of its own. Two quick choices, then you sign in.",
            column![
                feature_line(icons::LYRICS, "Lyrics that follow the song, with translations", p),
                feature_line(icons::RADIO, "Endless recommendations that match your playlists", p),
                feature_line(icons::DOWNLOAD, "Downloads for when you have no internet", p),
                feature_line(icons::EQUALIZER, "Equalizer, crossfade and a mini player", p),
            ]
            .spacing(12)
            .into(),
        ),
        1 => ("Pick a look", "You can change all of this later in Settings.", look_page(app, p)),
        _ => (
            "How should Tuner behave?",
            "These are off unless you turn them on.",
            background_rows(app, p)
                .into_iter()
                .fold(column![].spacing(14), |col, row| col.push(row))
                .into(),
        ),
    };

    let last = page + 1 == WELCOME_PAGES;
    let next = if last { FeatureMsg::WelcomeDone } else { FeatureMsg::WelcomePage(page + 1) };
    let mut buttons = row![
        text(format!("{} of {WELCOME_PAGES}", page + 1)).font(p.font).size(12).color(p.text_muted),
        space::horizontal(),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if page > 0 {
        buttons =
            buttons.push(small_button("Back", Some(FeatureMsg::WelcomePage(page - 1).into()), p));
    } else {
        buttons = buttons.push(small_button("Skip", Some(FeatureMsg::WelcomeDone.into()), p));
    }
    buttons =
        buttons.push(main_button(if last { "Finish" } else { "Next" }, Some(next.into()), p));

    let panel = container(
        column![
            row![
                image(app.logo_banner_handle.clone())
                    .width(44)
                    .height(47)
                    .content_fit(ContentFit::Contain),
                column![
                    text(title).size(24).font(semibold(p)).color(p.text_primary),
                    text(intro).font(p.font).size(13).color(p.text_secondary),
                ]
                .spacing(4),
            ]
            .spacing(14)
            .align_y(Alignment::Center),
            rule::horizontal(1),
            body,
            buttons,
        ]
        .spacing(20),
    )
    .max_width(640)
    .width(Length::Fill)
    .padding(28)
    .style(list_panel(p, 16.0));
    gate_frame(panel.into(), p)
}

fn feature_line<'a>(icon: &'static [u8], label: &'a str, p: TunerPalette) -> Element<'a, Message> {
    row![
        icons::icon(icon, 20.0, p.accent),
        text(label).font(p.font).size(14).color(p.text_primary),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

fn look_page<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let mut modes = row![].spacing(8);
    for mode in UiMode::ALL {
        modes = modes.push(
            button(text(mode.to_string()).font(p.font).size(13))
                .on_press(Message::SetUiMode(mode))
                .padding([9, 16])
                .style(chip_button(p, app.settings.ui_mode == mode)),
        );
    }
    let mut accents = row![].spacing(10);
    for mode in AccentMode::ALL {
        let color = TunerPalette::from_mode(mode, None).accent;
        let chosen = app.settings.accent_mode == mode;
        accents = accents.push(
            button(space::horizontal().width(18).height(18))
                .on_press(Message::SetAccentMode(mode))
                .padding(6)
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(color)),
                    border: Border {
                        color: if chosen { Color::WHITE } else { Color::TRANSPARENT },
                        width: 2.5,
                        radius: 999.0.into(),
                    },
                    ..Default::default()
                }),
        );
    }
    column![
        setting_row("Style", "Plain dark, or a gradient that moves with the music", modes.into(), p),
        setting_row("Color", "Used for buttons and highlights", accents.into(), p),
        setting_row(
            "Gradient From Album Cover",
            "Let the gradient follow the cover of the song instead of your color",
            animated_toggler(
                app.settings.gradient_from_cover,
                app.toggle_anims[ToggleKey::GradientFromCover as usize],
                p,
                Message::ToggleGradientFromCover,
            ),
            p,
        ),
    ]
    .spacing(16)
    .into()
}
