mod extras;

use crate::app::{AuthState, LibraryTab, Message, RightPanel, Route, ToastKind, ToggleKey, TunerApp};
use crate::audio::PlaybackStatus;
use crate::model::{
    format_millis, format_seconds, AccentMode, AlbumSummary, ArtistSummary, AudioQuality,
    EqPreset, PlaylistSummary, RepeatMode, SearchCategory, ShelfItem, Track, UiMode, EQ_BANDS,
    EQ_LABELS,
};
use crate::ui::canvas::{
    AmbientBackdrop, AnimatedToggle, EqualizerCurveCanvas, SpectrumVisualizer,
};
use crate::ui::icons;
use crate::ui::theme::{
    accent_button, accent_progress_bar, card_button, chip_button,
    dark_pick_list, dark_pick_list_menu, dark_scrollable, drawer_container, elevated_panel, explicit_badge,
    ghost_button, hero_glass_button, list_panel, notch_container, pill_badge, prompt_panel,
    player_bar_container, rail_button, search_input, sheet_container, solid_pill_button,
    surface_panel, toast_container, track_row_button, track_slider, TunerPalette,
};
use iced::font::{Font, Weight};
use iced::widget::mouse_area;
use iced::widget::{
    button, canvas, column, container, image, pick_list, progress_bar, rich_text, row, rule,
    scrollable, slider, space, span, stack, text, text_input, vertical_slider,
};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length, Padding};

pub fn root_layout<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let build_toast = || -> Option<Element<'a, Message>> {
        let toast = app.toast.as_ref()?;
        let badge = container(
            row![
                container(space::horizontal().width(8).height(8)).style(move |_| container::Style {
                    background: Some(Background::Color(match toast.kind {
                        ToastKind::Info => p.accent,
                        ToastKind::Error => p.danger,
                    })),
                    border: Border {
                        radius: 999.0.into(),
                        width: 0.0,
                        color: Color::TRANSPARENT,
                    },
                    ..Default::default()
                }),
                text(&toast.text).font(p.font).size(13).color(p.text_primary),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .padding([10, 18]),
        )
        .style(toast_container(p, matches!(toast.kind, ToastKind::Error)));

        Some(
            container(badge)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::End)
                .padding(Padding {
                    top: 0.0,
                    right: 24.0,
                    bottom: 12.0,
                    left: 24.0,
                })
                .into(),
        )
    };

    if app.settings.show_welcome || app.auth_state != AuthState::Authenticated {
        let auth = if app.settings.show_welcome {
            extras::welcome_view(app, p)
        } else {
            auth_gate_view(app, p)
        };
        return if let Some(overlay) = build_toast() {
            stack![auth, overlay]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            auth
        };
    }

    let workspace_upper = || -> Element<'a, Message> {
        let rail = rail_view(app, p);
        let sheet = main_sheet_view(app, p);

        let mut workspace = row![rail, sheet].spacing(6).height(Length::Fill);

        if let Some(panel) = app.displayed_right_panel {
            let t = app.right_panel_anim.clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - t).powi(3);
            let panel_w = (340.0 * eased).round().max(1.0);
            let drawer = match panel {
                RightPanel::Lyrics => lyrics_drawer(app, p),
                RightPanel::Queue => queue_drawer(app, p),
                RightPanel::Equalizer => equalizer_drawer(app, p),
            };
            workspace = workspace.push(
                container(drawer)
                    .width(panel_w)
                    .height(Length::Fill)
                    .clip(true),
            );
        }

        let base = container(workspace)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                top: 6.0,
                right: 8.0,
                bottom: 4.0,
                left: 6.0,
            });

        let toast_slot: Element<'a, Message> = if !app.displayed_cinema {
            build_toast().unwrap_or_else(|| space::horizontal().width(0).height(0).into())
        } else {
            space::horizontal().width(0).height(0).into()
        };

        stack![base, toast_slot]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };

    if app.displayed_cinema {
        let c_t = app.cinema_anim.clamp(0.0, 1.0);
        let c_eased = 1.0 - (1.0 - c_t).powi(3);
        let cinema_slide = (1.0 - c_eased) * 64.0;

        let cinema_overlay = mouse_area(
            container(cinema_view(app, p))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    top: cinema_slide,
                    right: 0.0,
                    bottom: 0.0,
                    left: 0.0,
                })
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color {
                        a: c_eased,
                        ..Color::from_rgb8(14, 11, 16)
                    })),
                    border: Border {
                        radius: if cfg!(target_os = "linux") {
                            16.0.into()
                        } else {
                            0.0.into()
                        },
                        width: 0.0,
                        color: Color::TRANSPARENT,
                    },
                    ..Default::default()
                }),
        )
        .on_press(Message::Noop);

        let cinema_base: Element<'a, Message> = if c_t >= 0.999 {
            cinema_overlay.into()
        } else {
            let main_shell = column![workspace_upper(), player_bar_view(app, p)]
                .width(Length::Fill)
                .height(Length::Fill);
            stack![main_shell, cinema_overlay]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        };

        if let Some(overlay) = build_toast() {
            let bottom_above_bar = container(overlay)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 84.0,
                    left: 0.0,
                });
            return stack![cinema_base, bottom_above_bar]
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }
        cinema_base
    } else {
        let dock = player_bar_view(app, p);
        column![workspace_upper(), dock]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

fn auth_gate_view<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let header = column![
        row![
            image(app.logo_banner_handle.clone())
                .width(56)
                .height(60)
                .content_fit(ContentFit::Contain),
            text("Tuner")
                .size(30)
                .font(Font {
                    weight: Weight::ExtraBold,
                    ..p.font
                })
                .color(p.text_primary),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
        text("Sign in to YouTube Music")
            .size(20)
            .font(Font {
                weight: Weight::Bold,
                ..p.font
            })
            .color(p.text_primary),
        text("Sign in with your Google / YouTube Music account to access Home, personalized Library, and streaming.").font(p.font)
            .size(13)
            .color(p.text_secondary),
    ]
    .spacing(10);

    let mut form = column![header, rule::horizontal(1)].spacing(16);

    match &app.auth_state {
        AuthState::Checking => {
            form = form.push(
                container(
                    text("Verifying YouTube Music session against your account library…").font(p.font)
                        .size(13)
                        .color(p.accent),
                )
                .padding([10, 14])
                .width(Length::Fill)
                .style(surface_panel(p, 10.0)),
            );
        }
        AuthState::LoggedOut { error: Some(err) } => {
            form = form.push(
                container(
                    text(err).font(p.font).size(13).color(Color::from_rgb8(255, 190, 198)),
                )
                .padding([10, 14])
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgba8(130, 22, 36, 0.35))),
                    border: Border {
                        color: p.danger,
                        width: 1.0,
                        radius: 10.0.into(),
                    },
                    ..Default::default()
                }),
            );
        }
        AuthState::LoggedOut { error: None } | AuthState::Authenticated => {}
    }

    let primary_busy = app.web_login_running || app.auth_submitting;
    let primary_label = if app.web_login_running {
        "Waiting for YouTube Music sign-in…"
    } else if app.auth_submitting {
        "Verifying session…"
    } else {
        "Sign in with YouTube Music"
    };

    let alt_label = if app.advanced_auth_open {
        "Hide other options"
    } else {
        "Other sign-in options"
    };

    let primary_row = row![
        button(
            row![
                icons::icon(icons::PLAY, 14.0, p.accent_fg),
                text(primary_label)
                    .size(14)
                    .font(Font {
                        weight: Weight::Semibold,
                        ..p.font
                    })
                    .color(p.accent_fg),
            ]
            .spacing(9)
            .align_y(Alignment::Center),
        )
        .on_press_maybe((!primary_busy).then_some(Message::StartYtmWebLogin { fresh: false }))
        .padding([12, 22])
        .style(accent_button(p, 999.0)),
        button(
            text(alt_label).font(p.font)
                .size(13)
                .color(p.text_secondary),
        )
        .on_press(Message::ToggleAdvancedAuth)
        .padding([11, 16])
        .style(hero_glass_button(p, app.advanced_auth_open, 999.0)),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    form = form.push(primary_row);

    if !app.downloads.tracks.is_empty() {
        form = form.push(
            button(
                row![
                    icons::icon(icons::DOWNLOAD, 14.0, p.text_primary),
                    text(format!("Play my {} downloads without signing in", app.downloads.tracks.len()))
                        .font(p.font)
                        .size(13),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .on_press(crate::app::FeatureMsg::ListenOffline.into())
            .padding([10, 16])
            .style(hero_glass_button(p, false, 999.0)),
        );
    }

    if app.advanced_auth_open {
        let device_block: Element<'a, Message> =
            if let Some((user_code, verify_url)) = &app.device_oauth_code {
                row![
                    column![
                        text("Approve login on Google")
                            .size(12)
                            .font(Font {
                                weight: Weight::Semibold,
                                ..p.font
                            })
                            .color(p.text_primary),
                        text("Open google.com/device and enter this code, then wait here:").font(p.font)
                            .size(12)
                            .color(p.text_secondary),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    container(
                        text(user_code)
                            .size(16)
                            .font(Font {
                                weight: Weight::Bold,
                                ..Font::MONOSPACE
                            })
                            .color(p.accent),
                    )
                    .padding([6, 12])
                    .style(pill_badge(p, true)),
                    button(
                        text("Open google.com/device").font(p.font)
                            .size(12)
                            .color(p.text_primary),
                    )
                    .on_press(Message::OpenUrl(verify_url.clone()))
                    .padding([8, 12])
                    .style(hero_glass_button(p, false, 999.0)),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .into()
            } else {
                row![
                    column![
                        text("Google Device Code")
                            .size(12)
                            .font(Font {
                                weight: Weight::Semibold,
                                ..p.font
                            })
                            .color(p.text_primary),
                        text("Sign in using an 8-character code in your external browser.").font(p.font)
                            .size(12)
                            .color(p.text_secondary),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(text("Get Device Code").font(p.font).size(12).color(p.text_primary))
                        .on_press_maybe((!primary_busy).then_some(Message::StartDeviceOAuth))
                        .padding([8, 14])
                        .style(hero_glass_button(p, false, 999.0)),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .into()
            };

        let cookie_row = row![
            text_input(
                "Or paste Cookie header / Netscape cookies.txt / file path…",
                &app.cookie_draft,
            ).font(p.font)
            .on_input(Message::CookieInputChanged)
            .on_submit(Message::SubmitYtmLogin)
            .padding([9, 12])
            .size(12)
            .secure(true)
            .width(Length::Fill)
            .style(search_input(p, 8.0)),
            button(
                row![
                    icons::icon(icons::FOLDER, 12.0, p.text_primary),
                    text("cookies.txt").font(p.font).size(12).color(p.text_primary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .on_press(Message::LoadCookiesFile)
            .padding([9, 12])
            .style(hero_glass_button(p, false, 8.0)),
            button(text("Verify").font(p.font).size(12).color(p.accent_fg))
                .on_press_maybe((!primary_busy).then_some(Message::SubmitYtmLogin))
                .padding([9, 14])
                .style(accent_button(p, 8.0)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let advanced_box = container(
            column![device_block, rule::horizontal(1), cookie_row].spacing(12),
        )
        .padding(14)
        .width(Length::Fill)
        .style(surface_panel(p, 10.0));

        form = form.push(advanced_box);
    }

    let panel = container(form)
        .max_width(840)
        .width(Length::Fill)
        .padding(24)
        .style(list_panel(p, 16.0));
    gate_frame(panel.into(), p)
}

/// Centers a panel in an otherwise empty window.
fn gate_frame<'a>(panel: Element<'a, Message>, p: TunerPalette) -> Element<'a, Message> {
    #[cfg(not(target_os = "linux"))]
    let _ = p;
    #[cfg(target_os = "linux")]
    {
        let top_bar = mouse_area(
            container(
                row![space::horizontal(), linux_window_controls(p)]
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding(Padding {
                top: 8.0,
                right: 12.0,
                bottom: 0.0,
                left: 12.0,
            }),
        )
        .on_press(Message::DragWindow);

        let body = container(panel)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .padding(24);

        return column![top_bar, body]
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    }

    #[cfg(not(target_os = "linux"))]
    container(panel)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .padding(24)
        .into()
}

fn rail_view<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let compact = app.settings.sidebar_compact;
    let rail_width = if compact { 58.0 } else { 208.0 };

    let brand_btn = if compact {
        button(
            container(
                image(app.logo_rail_handle.clone())
                    .width(36)
                    .height(34)
                    .content_fit(ContentFit::Contain),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill),
        )
        .on_press(Message::Navigate(Route::Home))
        .width(44)
        .height(40)
        .padding(3)
        .style(ghost_button(p, false))
    } else {
        button(
            row![
                image(app.logo_rail_handle.clone())
                    .width(32)
                    .height(30)
                    .content_fit(ContentFit::Contain),
                text("Tuner")
                    .size(18)
                    .font(Font {
                        weight: Weight::Bold,
                        ..p.font
                    })
                    .color(p.text_primary),
                space::horizontal(),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .on_press(Message::Navigate(Route::Home))
        .width(Length::Fill)
        .padding([6, 10])
        .style(ghost_button(p, false))
    };

    let nav_items = [
        (Route::Home, "Home", icons::HOME),
        (Route::Search, "Search", icons::SEARCH),
        (Route::Library, "Library", icons::LIBRARY),
        (Route::Playlists, "Playlists", icons::PLAYLIST),
        (Route::Settings, "Settings", icons::SETTINGS),
    ];

    let mut nav_col = column![brand_btn, space::vertical().height(6)]
        .spacing(6)
        .align_x(Alignment::Center);

    for (route, label, svg_bytes) in nav_items {
        let active = app.route == route;
        let btn_content: Element<'a, Message> = if compact {
            container(icons::icon(
                svg_bytes,
                21.0,
                if active { p.text_primary } else { p.text_secondary },
            ))
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        } else {
            row![
                icons::icon(
                    svg_bytes,
                    19.0,
                    if active { p.text_primary } else { p.text_secondary },
                ),
                text(label).font(p.font).size(13),
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
        };

        let mut btn = button(btn_content)
            .on_press(Message::Navigate(route))
            .height(36)
            .style(rail_button(p, active));
        if compact {
            btn = btn.width(44).padding(6);
        } else {
            btn = btn.width(Length::Fill).padding([7, 10]);
        }
        nav_col = nav_col.push(btn);
    }

    let divider = container(space::horizontal().width(if compact { 26 } else { 180 }))
        .height(1)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color::from_rgba8(255, 255, 255, 0.10))),
            ..Default::default()
        });

    let mut tiles = column![].spacing(8).align_x(Alignment::Center);

    let mut ytm_playlists: Vec<&'a PlaylistSummary> = app
        .ytm_account_lib
        .as_ref()
        .map(|lib| lib.saved_playlists.iter().collect())
        .unwrap_or_default();
    if ytm_playlists.is_empty() {
        ytm_playlists = app
            .home_data
            .shelves
            .iter()
            .flat_map(|s| s.items.iter())
            .filter_map(|item| match item {
                ShelfItem::Playlist(pl) => Some(pl),
                _ => None,
            })
            .take(6)
            .collect();
    }

    for pl in ytm_playlists.into_iter().take(6) {
        let pid = pl.id.clone();
        let row_tile: Element<'a, Message> = if compact {
            button(cover_box(app, p, pl.thumbnail_url.as_deref(), &pl.title, 40.0, 8.0))
                .on_press(Message::OpenPlaylist {
                    id: pid,
                    is_local: false,
                })
                .padding(0)
                .style(ghost_button(p, false))
                .into()
        } else {
            button(
                row![
                    cover_box(app, p, pl.thumbnail_url.as_deref(), &pl.title, 34.0, 6.0),
                    text(&pl.title).font(p.font).size(12).color(p.text_primary),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .on_press(Message::OpenPlaylist {
                id: pid,
                is_local: false,
            })
            .width(Length::Fill)
            .padding([4, 6])
            .style(ghost_button(p, false))
            .into()
        };
        tiles = tiles.push(row_tile);
    }

    for pl in app.library.playlists.iter().take(6) {
        let thumb = pl.tracks.first().and_then(|t| t.thumbnail_url.clone());
        let pid = pl.id.clone();
        let row_tile: Element<'a, Message> = if compact {
            button(cover_box(app, p, thumb.as_deref(), &pl.name, 40.0, 8.0))
                .on_press(Message::OpenPlaylist {
                    id: pid,
                    is_local: true,
                })
                .padding(0)
                .style(ghost_button(p, false))
                .into()
        } else {
            button(
                row![
                    cover_box(app, p, thumb.as_deref(), &pl.name, 34.0, 6.0),
                    text(&pl.name).font(p.font).size(12).color(p.text_secondary),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .on_press(Message::OpenPlaylist {
                id: pid,
                is_local: true,
            })
            .width(Length::Fill)
            .padding([4, 6])
            .style(ghost_button(p, false))
            .into()
        };
        tiles = tiles.push(row_tile);
    }

    for album in app.library.saved_albums.iter().take(4) {
        let aid = album.id.clone();
        let row_tile: Element<'a, Message> = if compact {
            button(cover_box(app, p, album.thumbnail_url.as_deref(), &album.title, 40.0, 8.0))
                .on_press(Message::OpenAlbum(aid))
                .padding(0)
                .style(ghost_button(p, false))
                .into()
        } else {
            button(
                row![
                    cover_box(app, p, album.thumbnail_url.as_deref(), &album.title, 34.0, 6.0),
                    text(&album.title).font(p.font).size(12).color(p.text_secondary),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .on_press(Message::OpenAlbum(aid))
            .width(Length::Fill)
            .padding([4, 6])
            .style(ghost_button(p, false))
            .into()
        };
        tiles = tiles.push(row_tile);
    }

    let toggle_label = if compact { icons::CHEVRON_RIGHT } else { icons::CHEVRON_LEFT };
    let rail_footer = button(icons::icon(toggle_label, 14.0, p.text_muted))
        .on_press(Message::ToggleSidebar)
        .width(if compact { Length::Fixed(36.0) } else { Length::Fill })
        .height(28)
        .padding(4)
        .style(ghost_button(p, false));

    column![
        nav_col,
        space::vertical().height(6),
        divider,
        space::vertical().height(8),
        scrollable(tiles)
            .height(Length::Fill)
            .direction(scrollable::Direction::Vertical(slim_scrollbar()))
            .style(dark_scrollable(p)),
        rail_footer,
    ]
    .width(rail_width)
    .height(Length::Fill)
    .padding(Padding {
        top: 6.0,
        right: 4.0,
        bottom: 6.0,
        left: 4.0,
    })
    .align_x(Alignment::Center)
    .into()
}

fn main_sheet_view<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let can_back = !app.history_stack.is_empty();
    let can_fwd = !app.forward_stack.is_empty();

    let mut top_nav = row![
        button(icons::icon(
            icons::CHEVRON_LEFT,
            16.0,
            if can_back { p.text_primary } else { p.text_muted },
        ))
        .on_press_maybe(can_back.then_some(Message::NavigateBack))
        .padding([4, 8])
        .style(ghost_button(p, false)),
        button(icons::icon(
            icons::CHEVRON_RIGHT,
            16.0,
            if can_fwd { p.text_primary } else { p.text_muted },
        ))
        .on_press_maybe(can_fwd.then_some(Message::NavigateForward))
        .padding([4, 8])
        .style(ghost_button(p, false)),
    ]
    .spacing(4)
    .align_y(Alignment::Center);

    if app.route != Route::Search {
        top_nav = top_nav.push(space::horizontal());
        top_nav = top_nav.push(
            button(
                row![
                    icons::icon(icons::SEARCH, 13.0, p.text_secondary),
                    text("Search  Ctrl+K").font(p.font).size(12).color(p.text_muted),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .on_press(Message::Navigate(Route::Search))
            .padding([5, 12])
            .style(hero_glass_button(p, false, 999.0)),
        );
    }

    #[cfg(target_os = "linux")]
    {
        top_nav = top_nav.push(space::horizontal());
        top_nav = top_nav.push(linux_window_controls(p));
    }

    let header_row = container(top_nav)
        .width(Length::Fill)
        .height(34)
        .padding(Padding {
            top: 2.0,
            right: 8.0,
            bottom: 4.0,
            left: 4.0,
        });

    #[cfg(target_os = "linux")]
    let header_strip: Element<'a, Message> = mouse_area(header_row)
        .on_press(Message::DragWindow)
        .into();

    #[cfg(not(target_os = "linux"))]
    let header_strip: Element<'a, Message> = header_row.into();

    let page: Element<'a, Message> = match &app.route {
        Route::Home => home_view(app, p),
        Route::Search => search_view(app, p),
        Route::Library => library_view(app, p),
        Route::Playlists => playlists_view(app, p),
        Route::Album(_) => album_detail_view(app, p),
        Route::Artist(_) => artist_detail_view(app, p),
        Route::Playlist { .. } => playlist_detail_view(app, p),
        Route::Genre { .. } => genre_detail_view(app, p),
        Route::Settings => settings_view(app, p),
    };

    let vt = app.view_transition.clamp(0.0, 1.0);
    let vt_eased = 1.0 - (1.0 - vt).powi(3);
    let slide_top = (1.0 - vt_eased) * 18.0;

    let sheet_inner = container(page)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: 18.0 + slide_top,
            right: 22.0,
            bottom: 10.0,
            left: 22.0,
        });

    let sheet = container(sheet_inner)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(sheet_container(p));

    column![header_strip, sheet]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn slim_scrollbar() -> scrollable::Scrollbar {
    scrollable::Scrollbar::new()
        .width(5)
        .scroller_width(5)
        .spacing(3)
}

fn horizontal_cards<'a>(
    cards: iced::widget::Row<'a, Message>,
    p: TunerPalette,
) -> Element<'a, Message> {
    scrollable(container(cards).padding(Padding {
        top: 2.0,
        right: 4.0,
        bottom: 12.0,
        left: 2.0,
    }))
    .direction(scrollable::Direction::Horizontal(slim_scrollbar()))
    .height(254.0)
    .style(dark_scrollable(p))
    .into()
}

fn home_view<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let hero = row![
        text("Home")
            .size(32)
            .font(Font {
                weight: Weight::Bold,
                ..p.font
            })
            .color(p.text_primary),
        space::horizontal(),
        button(
            row![
                icons::icon(icons::PLAY, 15.0, p.accent_fg),
                text("Play Radio")
                    .size(13)
                    .font(Font {
                        weight: Weight::Semibold,
                        ..p.font
                    })
                    .color(p.accent_fg),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(Message::PlayWave)
        .padding([9, 18])
        .style(solid_pill_button(p.brand_mint, p.accent_fg, 999.0)),
        button(icons::icon(icons::REFRESH, 16.0, p.text_primary))
            .on_press(Message::RefreshHome)
            .padding([9, 12])
            .style(hero_glass_button(p, false, 999.0)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    if app.home_loading && app.home_data.shelves.is_empty() && app.home_data.new_albums.is_empty() {
        return column![
            hero,
            container(
                column![
                    text("Tuning in to YouTube Music…").font(p.font)
                        .size(16)
                        .color(p.text_primary),
                    text("Loading home shelves, charts, releases, and moods.").font(p.font)
                        .size(13)
                        .color(p.text_muted),
                ]
                .spacing(6)
                .align_x(Alignment::Center),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill),
        ]
        .height(Length::Fill)
        .into();
    }

    let mut content = column![hero].spacing(22);

    if !app.home_data.new_albums.is_empty() {
        content = content.push(section_heading("Top Albums & Releases", p));
        let mut cards = row![].spacing(12);
        for album in app.home_data.new_albums.iter().take(16) {
            cards = cards.push(album_card(app, p, album));
        }
        content = content.push(horizontal_cards(cards, p));
    }

    if !app.library.history.is_empty() {
        let recent = || app.library.history.iter().take(8).map(|h| &h.track);
        content = content.push(section_heading("Recently Played", p));
        let mut cards = row![].spacing(12);
        for (idx, tr) in recent().enumerate() {
            cards = cards.push(track_card(app, p, tr, move || recent().cloned().collect(), idx));
        }
        content = content.push(horizontal_cards(cards, p));
    }

    for shelf in &app.home_data.shelves {
        content = content.push(section_heading(&shelf.title, p));
        if let Some(sub) = &shelf.subtitle {
            if !sub.is_empty() {
                content = content.push(text(sub).font(p.font).size(12).color(p.text_muted));
            }
        }
        let shelf_tracks = || {
            let tracks = shelf.items.iter().filter_map(|it| match it {
                ShelfItem::Track(t) => Some(t.clone()),
                _ => None,
            });
            tracks.collect()
        };
        let mut cards = row![].spacing(12);
        let mut track_idx = 0usize;
        for item in shelf.items.iter().take(16) {
            match item {
                ShelfItem::Track(t) => {
                    cards = cards.push(track_card(app, p, t, shelf_tracks, track_idx));
                    track_idx += 1;
                }
                ShelfItem::Album(a) => cards = cards.push(album_card(app, p, a)),
                ShelfItem::Artist(ar) => cards = cards.push(artist_card(app, p, ar)),
                ShelfItem::Playlist(pl) => cards = cards.push(playlist_card(app, p, pl)),
            }
        }
        content = content.push(horizontal_cards(cards, p));
    }

    if !app.home_data.chart_tracks.is_empty() {
        content = content.push(section_heading(
            &format!("Top Charts ({})", app.settings.chart_country),
            p,
        ));
        let tracks = || app.home_data.chart_tracks.iter().take(12).cloned().collect();
        let mut list = column![].spacing(4);
        for (i, t) in app.home_data.chart_tracks.iter().take(12).enumerate() {
            list = list.push(track_row(app, p, t, Some(i + 1), tracks, i));
        }
        content = content.push(container(list).padding(10).style(list_panel(p, 14.0)));
    }

    if !app.home_data.chart_artists.is_empty() {
        content = content.push(section_heading("Trending Artists", p));
        let mut cards = row![].spacing(12);
        for artist in app.home_data.chart_artists.iter().take(14) {
            cards = cards.push(artist_card(app, p, artist));
        }
        content = content.push(horizontal_cards(cards, p));
    }

    if !app.home_data.moods_genres.is_empty() {
        content = content.push(section_heading("Moods & Genres", p));
        let mut grid_rows = column![].spacing(8);
        for chunk in app.home_data.moods_genres.chunks(4) {
            let mut r = row![].spacing(10);
            for g in chunk {
                let stripe = Color::from_rgb8(g.color_rgb[0], g.color_rgb[1], g.color_rgb[2]);
                let gid = g.id.clone();
                let gname = g.name.clone();
                r = r.push(
                    button(
                        row![
                            container(space::horizontal().width(4))
                                .height(20)
                                .style(move |_| container::Style {
                                    background: Some(Background::Color(stripe)),
                                    border: Border {
                                        radius: 2.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }),
                            text(&g.name).font(p.font).size(13).color(p.text_primary),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::OpenGenre {
                        id: gid,
                        name: gname,
                    })
                    .width(Length::FillPortion(1))
                    .padding([11, 12])
                    .style(card_button(p, 10.0)),
                );
            }
            grid_rows = grid_rows.push(r);
        }
        content = content.push(container(grid_rows).padding(10).style(list_panel(p, 14.0)));
    }

    scrollable(content.padding(Padding {
        top: 0.0,
        right: 10.0,
        bottom: 24.0,
        left: 0.0,
    }))
    .height(Length::Fill)
    .direction(scrollable::Direction::Vertical(slim_scrollbar()))
    .style(dark_scrollable(p))
    .into()
}

fn search_view<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let search_bar = row![
        text_input("Search songs, albums, artists, playlists…", &app.search_query).font(p.font)
            .id(app.search_input_id.clone())
            .on_input(Message::SearchInputChanged)
            .on_submit(Message::SubmitSearch)
            .padding([10, 16])
            .size(14)
            .width(Length::Fill)
            .style(search_input(p, 999.0)),
        button(
            row![
                icons::icon(icons::SEARCH, 15.0, p.accent_fg),
                text("Search").font(p.font).size(13).color(p.accent_fg),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(Message::SubmitSearch)
        .padding([10, 18])
        .style(accent_button(p, 999.0)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut header = column![search_bar].spacing(10);

    if !app.search_suggestions.is_empty() {
        let mut sug_row = row![].spacing(8);
        for sug in app.search_suggestions.iter().take(6) {
            let s_clone = sug.clone();
            sug_row = sug_row.push(
                button(text(sug).font(p.font).size(12))
                    .on_press(Message::SearchInputChanged(s_clone))
                    .padding([5, 12])
                    .style(chip_button(p, false)),
            );
        }
        header = header.push(sug_row);
    }

    let mut tabs = row![].spacing(8);
    for cat in SearchCategory::ALL {
        let active = app.search_category == cat;
        tabs = tabs.push(
            button(text(cat.label()).font(p.font).size(12))
                .on_press(Message::SelectSearchCategory(cat))
                .padding([6, 14])
                .style(chip_button(p, active)),
        );
    }
    header = header.push(tabs);

    let mut content = column![header].spacing(18);

    if app.search_loading {
        content = content.push(
            container(text("Searching YouTube Music…").font(p.font).size(15).color(p.text_secondary))
                .padding(24),
        );
    } else if let Some(res) = &app.search_results {
        if let Some(corr) = &res.corrected_query {
            content = content.push(
                text(format!("Showing results for \"{corr}\"")).font(p.font)
                    .size(13)
                    .color(p.brand_mint),
            );
        }

        if !res.tracks.is_empty() {
            content = content.push(section_heading("Songs & Videos", p));
            let mut list = column![].spacing(4);
            for t in &res.tracks {
                list = list.push(search_track_row(app, p, t));
            }
            content = content.push(container(list).padding(10).style(list_panel(p, 14.0)));
        }

        if !res.albums.is_empty() {
            content = content.push(section_heading("Albums", p));
            let mut r = row![].spacing(12);
            for a in &res.albums {
                r = r.push(album_card(app, p, a));
            }
            content = content.push(horizontal_cards(r, p));
        }

        if !res.artists.is_empty() {
            content = content.push(section_heading("Artists", p));
            let mut r = row![].spacing(12);
            for ar in &res.artists {
                r = r.push(artist_card(app, p, ar));
            }
            content = content.push(horizontal_cards(r, p));
        }

        if !res.playlists.is_empty() {
            content = content.push(section_heading("Playlists", p));
            let mut r = row![].spacing(12);
            for pl in &res.playlists {
                r = r.push(playlist_card(app, p, pl));
            }
            content = content.push(horizontal_cards(r, p));
        }

        if res.tracks.is_empty()
            && res.albums.is_empty()
            && res.artists.is_empty()
            && res.playlists.is_empty()
        {
            content = content.push(
                text("No matching results found.").font(p.font)
                    .size(14)
                    .color(p.text_muted),
            );
        }
    } else {
        content = content.push(
            container(
                column![
                    text("Search Music")
                        .size(22)
                        .font(Font {
                            weight: Weight::Bold,
                            ..p.font
                        })
                        .color(p.text_primary),
                    text("Find tracks, albums, artists, and playlists instantly.").font(p.font)
                        .size(13)
                        .color(p.text_secondary),
                ]
                .spacing(6),
            )
            .padding(24)
            .style(list_panel(p, 14.0)),
        );
    }

    scrollable(content.padding(Padding {
        top: 0.0,
        right: 10.0,
        bottom: 24.0,
        left: 0.0,
    }))
    .height(Length::Fill)
    .direction(scrollable::Direction::Vertical(slim_scrollbar()))
    .style(dark_scrollable(p))
    .into()
}

fn library_view<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let tab_defs = [
        (LibraryTab::Liked, format!("Liked ({})", app.library.liked_tracks.len())),
        (LibraryTab::Albums, format!("Albums ({})", app.library.saved_albums.len())),
        (LibraryTab::Artists, format!("Artists ({})", app.library.saved_artists.len())),
        (LibraryTab::History, format!("History ({})", app.library.history.len())),
        (LibraryTab::Downloads, format!("Downloads ({})", app.downloads.tracks.len())),
        (LibraryTab::Stats, "Listening Stats".to_string()),
        (LibraryTab::Account, "YTM Account".to_string()),
    ];

    let mut tabs = row![].spacing(8);
    for (tab, label) in tab_defs {
        tabs = tabs.push(
            button(text(label).font(p.font).size(12))
                .on_press(Message::SelectLibraryTab(tab))
                .padding([7, 14])
                .style(chip_button(p, app.library_tab == tab)),
        );
    }

    let mut content = column![
        text("Library")
            .size(30)
            .font(Font {
                weight: Weight::Bold,
                ..p.font
            })
            .color(p.text_primary),
        tabs,
    ]
    .spacing(16);

    match app.library_tab {
        LibraryTab::Liked => {
            if app.library.liked_tracks.is_empty() {
                content = content.push(
                    text("No liked tracks yet. Click the heart icon on any track to save it here.").font(p.font)
                        .size(14)
                        .color(p.text_muted),
                );
            } else {
                content = content.push(
                    row![
                        button(
                            row![
                                icons::icon(icons::PLAY, 14.0, p.accent_fg),
                                text("Play Liked").font(p.font).size(13).color(p.accent_fg),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .on_press(Message::PlayListAt {
                            tracks: app.library.liked_tracks.clone(),
                            index: 0,
                        })
                        .padding([9, 18])
                        .style(accent_button(p, 999.0)),
                        button(icons::icon(icons::SHUFFLE, 15.0, p.text_primary))
                            .on_press(Message::ShuffleList(app.library.liked_tracks.clone()))
                            .padding([9, 13])
                            .style(hero_glass_button(p, false, 999.0)),
                    ]
                    .spacing(10),
                );
                let mut list = column![].spacing(4);
                for (i, t) in app.library.liked_tracks.iter().enumerate() {
                    list = list.push(track_row(
                        app,
                        p,
                        t,
                        Some(i + 1),
                        || app.library.liked_tracks.clone(),
                        i,
                    ));
                }
                content = content.push(container(list).padding(10).style(list_panel(p, 14.0)));
            }
        }
        LibraryTab::Downloads => content = content.push(extras::downloads_tab(app, p)),
        LibraryTab::Albums => {
            if app.library.saved_albums.is_empty() {
                content = content.push(
                    text("No saved albums yet. Open an album and click Save to keep it here.").font(p.font)
                        .size(14)
                        .color(p.text_muted),
                );
            } else {
                let mut grid = column![].spacing(12);
                for chunk in app.library.saved_albums.chunks(4) {
                    let mut r = row![].spacing(12);
                    for a in chunk {
                        r = r.push(album_card(app, p, a));
                    }
                    grid = grid.push(r);
                }
                content = content.push(grid);
            }
        }
        LibraryTab::Artists => {
            if app.library.saved_artists.is_empty() {
                content = content.push(
                    text("No followed artists yet.").font(p.font)
                        .size(14)
                        .color(p.text_muted),
                );
            } else {
                let mut grid = column![].spacing(12);
                for chunk in app.library.saved_artists.chunks(4) {
                    let mut r = row![].spacing(12);
                    for a in chunk {
                        r = r.push(artist_card(app, p, a));
                    }
                    grid = grid.push(r);
                }
                content = content.push(grid);
            }
        }
        LibraryTab::History => {
            if app.library.history.is_empty() {
                content = content.push(
                    text("Your listening history will appear here.").font(p.font)
                        .size(14)
                        .color(p.text_muted),
                );
            } else {
                let tracks = || app.library.history.iter().map(|h| h.track.clone()).collect();
                let mut list = column![].spacing(4);
                for (i, entry) in app.library.history.iter().take(60).enumerate() {
                    list = list.push(track_row(
                        app,
                        p,
                        &entry.track,
                        Some(i + 1),
                        tracks,
                        i,
                    ));
                }
                content = content.push(container(list).padding(10).style(list_panel(p, 14.0)));
            }
        }
        LibraryTab::Stats => {
            let total_secs = app.library.total_listen_secs;
            let total_plays: u64 = app.library.stats.values().map(|s| s.play_count).sum();
            let hours = total_secs / 3600;
            let mins = (total_secs % 3600) / 60;
            let stats_row = row![
                stat_card("Total Plays", total_plays.to_string(), p),
                stat_card("Time Listened", format!("{hours}h {mins}m"), p),
                stat_card("Liked Tracks", app.library.liked_tracks.len().to_string(), p),
                stat_card("Local Playlists", app.library.playlists.len().to_string(), p),
            ]
            .spacing(12);
            content = content.push(stats_row);

            let top = app.library.top_played(15);
            if !top.is_empty() {
                content = content.push(section_heading("Most Played Tracks", p));
                let tracks = || {
                    let top = app.library.top_played(15);
                    top.iter().map(|t| t.track.clone()).collect()
                };
                let mut list = column![].spacing(6);
                for (i, item) in top.iter().enumerate() {
                    list = list.push(
                        row![
                            track_row(app, p, &item.track, Some(i + 1), tracks, i),
                            container(
                                text(format!("{} plays", item.play_count)).font(p.font)
                                    .size(11)
                                    .color(p.accent),
                            )
                            .padding([4, 10])
                            .style(pill_badge(p, true)),
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    );
                }
                content = content.push(container(list).padding(10).style(list_panel(p, 14.0)));
            }
        }
        LibraryTab::Account => {
            if !app.has_credentials() {
                content = content.push(
                    container(
                        column![
                            text("Connect Your YouTube Music Account").font(p.font)
                                .size(16)
                                .color(p.text_primary),
                            text("Paste a music.youtube.com Cookie header in Settings to sync your YTM Liked Songs, Saved Albums, Followed Artists, Playlists, and History.").font(p.font)
                                .size(13)
                                .color(p.text_secondary),
                            button(text("Open Settings").font(p.font).size(13).color(p.accent_fg))
                                .on_press(Message::Navigate(Route::Settings))
                                .padding([8, 16])
                                .style(accent_button(p, 999.0)),
                        ]
                        .spacing(10),
                    )
                    .padding(18)
                    .style(list_panel(p, 14.0)),
                );
            } else if app.ytm_account_loading {
                content = content.push(
                    text("Syncing YouTube Music account library…").font(p.font)
                        .size(14)
                        .color(p.text_secondary),
                );
            } else if let Some(acct) = &app.ytm_account_lib {
                content = content.push(
                    button(text("Refresh Account Library").font(p.font).size(13))
                        .on_press(Message::SyncYtmAccountLibrary)
                        .padding([7, 14])
                        .style(hero_glass_button(p, false, 999.0)),
                );
                if !acct.liked_tracks.is_empty() {
                    content = content.push(section_heading("YTM Liked Songs", p));
                    let mut list = column![].spacing(4);
                    for (i, t) in acct.liked_tracks.iter().take(20).enumerate() {
                        list = list.push(track_row(
                            app,
                            p,
                            t,
                            Some(i + 1),
                            || acct.liked_tracks.clone(),
                            i,
                        ));
                    }
                    content = content.push(container(list).padding(10).style(list_panel(p, 14.0)));
                }
                if !acct.saved_albums.is_empty() {
                    content = content.push(section_heading("YTM Saved Albums", p));
                    let mut r = row![].spacing(12);
                    for a in &acct.saved_albums {
                        r = r.push(album_card(app, p, a));
                    }
                    content = content.push(horizontal_cards(r, p));
                }
                if !acct.saved_artists.is_empty() {
                    content = content.push(section_heading("YTM Followed Artists", p));
                    let mut r = row![].spacing(12);
                    for ar in &acct.saved_artists {
                        r = r.push(artist_card(app, p, ar));
                    }
                    content = content.push(horizontal_cards(r, p));
                }
                if !acct.saved_playlists.is_empty() {
                    content = content.push(section_heading("YTM Saved Playlists", p));
                    let mut r = row![].spacing(12);
                    for pl in &acct.saved_playlists {
                        r = r.push(playlist_card(app, p, pl));
                    }
                    content = content.push(horizontal_cards(r, p));
                }
                if !acct.history.is_empty() {
                    content = content.push(section_heading("YTM Recent History", p));
                    let mut list = column![].spacing(4);
                    for (i, t) in acct.history.iter().take(15).enumerate() {
                        list = list.push(track_row(
                            app,
                            p,
                            t,
                            Some(i + 1),
                            || acct.history.clone(),
                            i,
                        ));
                    }
                    content = content.push(container(list).padding(10).style(list_panel(p, 14.0)));
                }
            }
        }
    }

    scrollable(content.padding(Padding {
        top: 0.0,
        right: 10.0,
        bottom: 24.0,
        left: 0.0,
    }))
    .height(Length::Fill)
    .direction(scrollable::Direction::Vertical(slim_scrollbar()))
    .style(dark_scrollable(p))
    .into()
}

fn playlists_view<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let create_row = row![
        text_input("New playlist name…", &app.new_playlist_name).font(p.font)
            .on_input(Message::NewPlaylistNameChanged)
            .on_submit(Message::CreateLocalPlaylist(None))
            .padding([9, 14])
            .size(14)
            .width(Length::FillPortion(2))
            .style(search_input(p, 999.0)),
        button(
            row![
                icons::icon(icons::PLUS, 15.0, p.accent_fg),
                text("Create Playlist").font(p.font).size(13).color(p.accent_fg),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press(Message::CreateLocalPlaylist(None))
        .padding([9, 18])
        .style(accent_button(p, 999.0)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut content = column![
        text("Playlists")
            .size(30)
            .font(Font {
                weight: Weight::Bold,
                ..p.font
            })
            .color(p.text_primary),
        create_row,
    ]
    .spacing(16);

    if let Some(acc) = &app.ytm_account_lib {
        if !acc.saved_playlists.is_empty() {
            content = content.push(section_heading("YouTube Music Playlists", p));
            let mut r = row![].spacing(12);
            for pl in &acc.saved_playlists {
                r = r.push(playlist_card(app, p, pl));
            }
            content = content.push(horizontal_cards(r, p));
        }
    }

    content = content.push(section_heading("Local Playlists", p));
    if app.library.playlists.is_empty() {
        content = content.push(
            text("No local playlists yet. Create one above, or save any YouTube Music playlist or playback queue.").font(p.font)
                .size(14)
                .color(p.text_muted),
        );
    } else {
        for pl in &app.library.playlists {
            let pid = pl.id.clone();
            let pid_del = pl.id.clone();
            let tracks = pl.tracks.clone();
            let thumb = pl.tracks.first().and_then(|t| t.thumbnail_url.clone());

            content = content.push(
                container(
                    row![
                        cover_box(app, p, thumb.as_deref(), &pl.name, 56.0, 8.0),
                        column![
                            text(&pl.name).size(16).font(Font {
                                weight: Weight::Semibold,
                                ..p.font
                            }),
                            text(format!("{} tracks", pl.tracks.len())).font(p.font)
                                .size(12)
                                .color(p.text_secondary),
                        ]
                        .spacing(4)
                        .width(Length::Fill),
                        button(icons::icon(icons::PLAY, 16.0, p.accent_fg))
                            .on_press_maybe((!tracks.is_empty()).then(|| Message::PlayListAt {
                                tracks,
                                index: 0,
                            }))
                            .padding(10)
                            .style(accent_button(p, 999.0)),
                        button(text("Open").font(p.font).size(13))
                            .on_press(Message::OpenPlaylist {
                                id: pid,
                                is_local: true,
                            })
                            .padding([8, 14])
                            .style(hero_glass_button(p, false, 999.0)),
                        button(icons::icon(icons::TRASH, 15.0, p.danger))
                            .on_press(Message::DeleteLocalPlaylist(pid_del))
                            .padding(8)
                            .style(ghost_button(p, false)),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .padding(12)
                .style(list_panel(p, 12.0)),
            );
        }
    }

    scrollable(content.padding(Padding {
        top: 0.0,
        right: 10.0,
        bottom: 24.0,
        left: 0.0,
    }))
    .height(Length::Fill)
    .direction(scrollable::Direction::Vertical(slim_scrollbar()))
    .style(dark_scrollable(p))
    .into()
}

fn format_collection_duration(tracks: &[Track]) -> String {
    let total_secs: u64 = tracks
        .iter()
        .filter_map(|t| t.duration_secs.map(u64::from))
        .sum();
    if total_secs == 0 {
        return String::new();
    }
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours} hr {mins} min")
    } else {
        format!("{mins} min {secs} sec")
    }
}

fn matches_collection_filter(track: &Track, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    track.title.to_lowercase().contains(&q) || track.artist_line().to_lowercase().contains(&q)
}

fn album_detail_view<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    if app.detail_loading {
        return container(text("Loading album…").font(p.font).size(15).color(p.text_secondary))
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into();
    }
    let Some(album) = &app.current_album else {
        return container(text("Album unavailable").font(p.font).size(15).color(p.text_muted)).into();
    };

    let artist_line = if album.artists.is_empty() {
        "Various Artists".to_string()
    } else {
        album
            .artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };

    let dur_str = format_collection_duration(&album.tracks);
    let mut meta_parts = vec![artist_line.clone()];
    if let Some(y) = album.year {
        meta_parts.push(y.to_string());
    }
    meta_parts.push(format!("{} tracks", album.tracks.len()));
    if !dur_str.is_empty() {
        meta_parts.push(dur_str);
    }

    let summary = AlbumSummary {
        id: album.id.clone(),
        title: album.title.clone(),
        artists: album.artists.clone(),
        year: album.year,
        album_type: album.album_type.clone(),
        thumbnail_url: album.thumbnail_url.clone(),
    };
    let saved = app.library.is_album_saved(&album.id);

    let artist_btn: Element<'a, Message> = if let Some(aid) = album.artists.first().and_then(|a| a.id.clone()) {
        button(
            text(meta_parts.join("  ·  ")).font(p.font)
                .size(13)
                .color(p.text_secondary),
        )
        .on_press(Message::OpenArtist(aid))
        .padding(0)
        .style(ghost_button(p, false))
        .into()
    } else {
        text(meta_parts.join("  ·  ")).font(p.font)
            .size(13)
            .color(p.text_secondary)
            .into()
    };

    let hero = row![
        cover_box(app, p, album.thumbnail_url.as_deref(), &album.title, 144.0, 12.0),
        column![
            text(album.album_type.to_uppercase()).font(p.font)
                .size(11)
                .color(p.text_muted),
            text(&album.title)
                .size(34)
                .font(Font {
                    weight: Weight::ExtraBold,
                    ..p.font
                })
                .color(Color::WHITE),
            artist_btn,
        ]
        .spacing(6),
    ]
    .spacing(22)
    .align_y(Alignment::End);

    let toolbar = row![
        button(
            row![
                icons::icon(icons::PLAY, 14.0, p.accent_fg),
                text("Play all")
                    .size(13)
                    .font(Font {
                        weight: Weight::Semibold,
                        ..p.font
                    })
                    .color(p.accent_fg),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .on_press_maybe((!album.tracks.is_empty()).then(|| Message::PlayListAt {
            tracks: album.tracks.clone(),
            index: 0,
        }))
        .padding([9, 18])
        .style(accent_button(p, 999.0)),
        button(icons::icon(icons::SHUFFLE, 15.0, p.text_primary))
            .on_press_maybe(
                (!album.tracks.is_empty()).then(|| Message::ShuffleList(album.tracks.clone()))
            )
            .padding([9, 13])
            .style(hero_glass_button(p, false, 999.0)),
        extras::download_all_button(&album.tracks, p),
        space::horizontal(),
        text_input("Search in album", &app.collection_filter).font(p.font)
            .on_input(Message::CollectionFilterChanged)
            .padding([8, 14])
            .size(13)
            .width(210)
            .style(search_input(p, 999.0)),
        button(
            row![
                icons::icon(icons::PLUS, 14.0, p.text_primary),
                text("Add to queue").font(p.font).size(13),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press_maybe(
            (!album.tracks.is_empty()).then(|| Message::AddListToQueue(album.tracks.clone()))
        )
        .padding([8, 14])
        .style(hero_glass_button(p, false, 999.0)),
        button(icons::icon(
            if saved { icons::CHECK } else { icons::PLUS },
            14.0,
            if saved { p.accent } else { p.text_primary },
        ))
        .on_press(Message::ToggleSaveAlbum(summary))
        .padding([9, 12])
        .style(hero_glass_button(p, saved, 999.0)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut content = column![hero, toolbar].spacing(18);
    if let Some(desc) = &album.description {
        if !desc.trim().is_empty() {
            content = content.push(text(desc).font(p.font).size(13).color(p.text_secondary));
        }
    }

    let mut tracks_col = column![].spacing(4);
    for (i, t) in album.tracks.iter().enumerate() {
        if matches_collection_filter(t, &app.collection_filter) {
            tracks_col = tracks_col.push(track_row(app, p, t, Some(i + 1), || album.tracks.clone(), i));
        }
    }
    content = content.push(container(tracks_col).padding(10).style(list_panel(p, 14.0)));

    scrollable(content.padding(Padding {
        top: 0.0,
        right: 10.0,
        bottom: 24.0,
        left: 0.0,
    }))
    .height(Length::Fill)
    .direction(scrollable::Direction::Vertical(slim_scrollbar()))
    .style(dark_scrollable(p))
    .into()
}

fn artist_detail_view<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    if app.detail_loading {
        return container(text("Loading artist…").font(p.font).size(15).color(p.text_secondary))
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into();
    }
    let Some(artist) = &app.current_artist else {
        return container(text("Artist unavailable").font(p.font).size(15).color(p.text_muted)).into();
    };

    let summary = ArtistSummary {
        id: artist.id.clone(),
        name: artist.name.clone(),
        subtitle: artist.subscriber_text.clone(),
        thumbnail_url: artist.thumbnail_url.clone(),
    };
    let saved = app.library.is_artist_saved(&artist.id);

    let mut actions = row![
        button(
            row![
                icons::icon(icons::PLAY, 14.0, p.accent_fg),
                text("Play Top").font(p.font).size(13).color(p.accent_fg),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .on_press_maybe((!artist.top_tracks.is_empty()).then(|| Message::PlayListAt {
            tracks: artist.top_tracks.clone(),
            index: 0,
        }))
        .padding([9, 18])
        .style(accent_button(p, 999.0)),
    ]
    .spacing(10);

    if let Some(radio_id) = &artist.radio_id {
        actions = actions.push(
            button(
                row![
                    icons::icon(icons::RADIO, 14.0, p.text_primary),
                    text("Artist Radio").font(p.font).size(13),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .on_press(Message::StartArtistRadio(radio_id.clone()))
            .padding([9, 14])
            .style(hero_glass_button(p, false, 999.0)),
        );
    }

    actions = actions.push(
        button(text(if saved { "Following ✓" } else { "Follow" }).font(p.font).size(13))
            .on_press(Message::ToggleSaveArtist(summary))
            .padding([9, 14])
            .style(hero_glass_button(p, saved, 999.0)),
    );

    let header = row![
        cover_box(app, p, artist.thumbnail_url.as_deref(), &artist.name, 136.0, 68.0),
        column![
            text("ARTIST").font(p.font).size(11).color(p.text_muted),
            text(&artist.name)
                .size(34)
                .font(Font {
                    weight: Weight::ExtraBold,
                    ..p.font
                })
                .color(Color::WHITE),
            text(artist.subscriber_text.as_deref().unwrap_or("")).font(p.font)
                .size(13)
                .color(p.text_secondary),
            actions,
        ]
        .spacing(8),
    ]
    .spacing(22)
    .align_y(Alignment::Center);

    let mut content = column![header].spacing(20);

    if !artist.top_tracks.is_empty() {
        content = content.push(section_heading("Top Songs", p));
        let mut list = column![].spacing(4);
        for (i, t) in artist.top_tracks.iter().enumerate() {
            list = list.push(track_row(
                app,
                p,
                t,
                Some(i + 1),
                || artist.top_tracks.clone(),
                i,
            ));
        }
        content = content.push(container(list).padding(10).style(list_panel(p, 14.0)));
    }

    if !artist.albums.is_empty() {
        content = content.push(section_heading("Albums & Singles", p));
        let mut r = row![].spacing(12);
        for a in &artist.albums {
            r = r.push(album_card(app, p, a));
        }
        content = content.push(horizontal_cards(r, p));
    }

    if !artist.playlists.is_empty() {
        content = content.push(section_heading("Featured On", p));
        let mut r = row![].spacing(12);
        for pl in &artist.playlists {
            r = r.push(playlist_card(app, p, pl));
        }
        content = content.push(horizontal_cards(r, p));
    }

    if !artist.similar_artists.is_empty() {
        content = content.push(section_heading("Fans Also Like", p));
        let mut r = row![].spacing(12);
        for sa in &artist.similar_artists {
            r = r.push(artist_card(app, p, sa));
        }
        content = content.push(horizontal_cards(r, p));
    }

    if let Some(desc) = &artist.description {
        if !desc.trim().is_empty() {
            content = content.push(section_heading("About", p));
            content = content.push(text(desc).font(p.font).size(13).color(p.text_secondary));
        }
    }

    scrollable(content.padding(Padding {
        top: 0.0,
        right: 10.0,
        bottom: 24.0,
        left: 0.0,
    }))
    .height(Length::Fill)
    .direction(scrollable::Direction::Vertical(slim_scrollbar()))
    .style(dark_scrollable(p))
    .into()
}

fn playlist_detail_view<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    if app.detail_loading {
        return container(text("Loading playlist…").font(p.font).size(15).color(p.text_secondary))
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into();
    }
    let Some(pl) = &app.current_playlist else {
        return container(text("Playlist unavailable").font(p.font).size(15).color(p.text_muted)).into();
    };

    let dur_str = format_collection_duration(&pl.tracks);
    let count_str = match pl.track_count {
        Some(total) if !pl.is_local && total > pl.tracks.len() as u64 => {
            format!("{} of {} tracks", pl.tracks.len(), total)
        }
        _ => format!("{} tracks", pl.tracks.len()),
    };
    let mut meta = vec![
        pl.author.clone().unwrap_or_else(|| "Playlist".to_string()),
        count_str,
    ];
    if !dur_str.is_empty() {
        meta.push(dur_str);
    }

    let hero = row![
        cover_box(app, p, pl.thumbnail_url.as_deref(), &pl.title, 144.0, 12.0),
        column![
            text(if pl.is_local { "LOCAL PLAYLIST" } else { "PLAYLIST" }).font(p.font)
                .size(11)
                .color(p.text_muted),
            text(&pl.title)
                .size(32)
                .font(Font {
                    weight: Weight::ExtraBold,
                    ..p.font
                })
                .color(Color::WHITE),
            text(meta.join("  ·  ")).font(p.font)
                .size(13)
                .color(p.text_secondary),
        ]
        .spacing(6),
    ]
    .spacing(22)
    .align_y(Alignment::End);

    let mut toolbar = row![
        button(
            row![
                icons::icon(icons::PLAY, 14.0, p.accent_fg),
                text("Play all").font(p.font).size(13).color(p.accent_fg),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .on_press_maybe((!pl.tracks.is_empty()).then(|| Message::PlayListAt {
            tracks: pl.tracks.clone(),
            index: 0,
        }))
        .padding([9, 18])
        .style(accent_button(p, 999.0)),
        button(icons::icon(icons::SHUFFLE, 15.0, p.text_primary))
            .on_press_maybe((!pl.tracks.is_empty()).then(|| Message::ShuffleList(pl.tracks.clone())))
            .padding([9, 13])
            .style(hero_glass_button(p, false, 999.0)),
        extras::download_all_button(&pl.tracks, p),
        space::horizontal(),
        text_input("Search in playlist", &app.collection_filter).font(p.font)
            .on_input(Message::CollectionFilterChanged)
            .padding([8, 14])
            .size(13)
            .width(210)
            .style(search_input(p, 999.0)),
        button(
            row![
                icons::icon(icons::PLUS, 14.0, p.text_primary),
                text("Add to queue").font(p.font).size(13),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .on_press_maybe((!pl.tracks.is_empty()).then(|| Message::AddListToQueue(pl.tracks.clone())))
        .padding([8, 14])
        .style(hero_glass_button(p, false, 999.0)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    if !pl.is_local {
        toolbar = toolbar.push(
            button(text("Save Copy").font(p.font).size(13))
                .on_press(Message::CloneYtmPlaylistToLocal(pl.clone()))
                .padding([8, 14])
                .style(hero_glass_button(p, false, 999.0)),
        );
    }

    let mut content = column![hero, toolbar].spacing(18);
    let mut list = column![].spacing(4);
    for (i, t) in pl.tracks.iter().enumerate() {
        if !matches_collection_filter(t, &app.collection_filter) {
            continue;
        }
        if pl.is_local {
            let pid = pl.id.clone();
            let mut extra = row![].spacing(2).align_y(Alignment::Center);
            if i > 0 {
                extra = extra.push(
                    button(icons::icon(icons::ARROW_UP, 14.0, p.text_secondary))
                        .on_press(Message::MoveLocalPlaylistTrack {
                            playlist_id: pid.clone(),
                            from: i,
                            to: i - 1,
                        })
                        .padding(6)
                        .style(ghost_button(p, false)),
                );
            }
            if i + 1 < pl.tracks.len() {
                extra = extra.push(
                    button(icons::icon(icons::ARROW_DOWN, 14.0, p.text_secondary))
                        .on_press(Message::MoveLocalPlaylistTrack {
                            playlist_id: pid.clone(),
                            from: i,
                            to: i + 1,
                        })
                        .padding(6)
                        .style(ghost_button(p, false)),
                );
            }
            extra = extra.push(
                button(icons::icon(icons::TRASH, 14.0, p.danger))
                    .on_press(Message::RemoveFromLocalPlaylist {
                        playlist_id: pid,
                        index: i,
                    })
                    .padding(6)
                    .style(ghost_button(p, false)),
            );
            list = list.push(
                row![
                    track_row(app, p, t, Some(i + 1), || pl.tracks.clone(), i),
                    extra,
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        } else {
            list = list.push(track_row(app, p, t, Some(i + 1), || pl.tracks.clone(), i));
        }
    }
    content = content.push(container(list).padding(10).style(list_panel(p, 14.0)));

    scrollable(content.padding(Padding {
        top: 0.0,
        right: 10.0,
        bottom: 24.0,
        left: 0.0,
    }))
    .height(Length::Fill)
    .direction(scrollable::Direction::Vertical(slim_scrollbar()))
    .style(dark_scrollable(p))
    .into()
}

fn genre_detail_view<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    if app.detail_loading {
        return container(text("Loading genre…").font(p.font).size(15).color(p.text_secondary))
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into();
    }
    let Some(genre) = &app.current_genre else {
        return container(text("Genre unavailable").font(p.font).size(15).color(p.text_muted)).into();
    };

    let mut content = column![text(&genre.name)
        .size(30)
        .font(Font {
            weight: Weight::Bold,
            ..p.font
        })
        .color(p.text_primary)]
    .spacing(18);

    for (sec_name, pls) in &genre.sections {
        content = content.push(section_heading(sec_name, p));
        let mut r = row![].spacing(12);
        for pl in pls {
            r = r.push(playlist_card(app, p, pl));
        }
        content = content.push(horizontal_cards(r, p));
    }

    scrollable(content.padding(Padding {
        top: 0.0,
        right: 10.0,
        bottom: 24.0,
        left: 0.0,
    }))
    .height(Length::Fill)
    .direction(scrollable::Direction::Vertical(slim_scrollbar()))
    .style(dark_scrollable(p))
    .into()
}

fn settings_view<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let mut devices = vec!["System Default".to_string()];
    devices.extend(app.output_devices.iter().cloned());
    let selected_device = app
        .settings
        .output_device
        .clone()
        .unwrap_or_else(|| "System Default".to_string());

    let countries = vec![
        "US".to_string(),
        "GB".to_string(),
        "DE".to_string(),
        "FR".to_string(),
        "JP".to_string(),
        "KR".to_string(),
        "CA".to_string(),
        "AU".to_string(),
        "BR".to_string(),
        "IN".to_string(),
        "ES".to_string(),
        "IT".to_string(),
        "NL".to_string(),
        "SE".to_string(),
        "PL".to_string(),
    ];

    let (audio_mb, covers_mb, lyrics_mb) = app.cache_usage_mb;

    let audio_section = container(
        column![
            section_heading("Audio & Playback", p),
            setting_row(
                "Stream Quality",
                "Preferred codec and bitrate extracted from YouTube Music",
                pick_list(
                    &AudioQuality::ALL[..],
                    Some(app.settings.audio_quality),
                    Message::SetAudioQuality,
                ).font(p.font)
                .padding([8, 12])
                .style(dark_pick_list(p))
                .menu_style(dark_pick_list_menu(p))
                .into(),
                p,
            ),
            setting_row(
                "Output Audio Device",
                "Switch audio backend output device live",
                row![
                    pick_list(devices, Some(selected_device), Message::SetOutputDevice).font(p.font)
                        .padding([8, 12])
                        .style(dark_pick_list(p))
                        .menu_style(dark_pick_list_menu(p)),
                    button(icons::icon(icons::REFRESH, 14.0, p.text_primary))
                        .on_press(Message::RefreshOutputDevices)
                        .padding(8)
                        .style(ghost_button(p, false)),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
                p,
            ),
            setting_row(
                "Loudness Normalization",
                "Apply YouTube ReplayGain / loudness_db normalization (-14 LUFS target)",
                animated_toggler(
                    app.settings.normalize_loudness,
                    app.toggle_anims[ToggleKey::NormalizeLoudness as usize],
                    p,
                    Message::ToggleNormalization,
                ),
                p,
            ),
            setting_row(
                "Crossfade Duration",
                &format!("{}s smooth transition between tracks", app.settings.crossfade_secs),
                row![
                    slider(0..=10, app.settings.crossfade_secs, Message::SetCrossfadeSecs)
                        .width(160)
                        .style(track_slider(p.accent, 6.0)),
                    text(format!("{}s", app.settings.crossfade_secs)).font(p.font)
                        .size(13)
                        .color(p.text_secondary),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .into(),
                p,
            ),
            setting_row(
                "Autoplay Radio",
                "Keep playing YouTube Music recommendations based on your whole queue when it ends",
                animated_toggler(
                    app.settings.autoplay_radio,
                    app.toggle_anims[ToggleKey::AutoplayRadio as usize],
                    p,
                    Message::ToggleAutoplayRadio,
                ),
                p,
            ),
            setting_row(
                "10-Band Equalizer",
                &if app.settings.eq_enabled {
                    format!("Active ({})", app.settings.eq_preset.label())
                } else {
                    "Off — adjust 31 Hz to 16 kHz bands & presets".to_string()
                },
                row![
                    animated_toggler(
                        app.settings.eq_enabled,
                        app.toggle_anims[ToggleKey::EqEnabled as usize],
                        p,
                        Message::ToggleEqEnabled,
                    ),
                    button(text("Open Equalizer").font(p.font).size(12))
                        .on_press(Message::ToggleRightPanel(RightPanel::Equalizer))
                        .padding([6, 12])
                        .style(hero_glass_button(p, false, 8.0)),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .into(),
                p,
            ),
        ]
        .spacing(12),
    )
    .padding(16)
    .style(list_panel(p, 14.0));

    let lyrics_section = container(
        column![
            section_heading("Lyrics (LRCLIB + YouTube Music)", p),
            setting_row(
                "Enable LRCLIB Synced Lyrics",
                "Fetch line-synced & word-synced lyrics from lrclib.net",
                animated_toggler(
                    app.settings.lrclib_enabled,
                    app.toggle_anims[ToggleKey::LrcLib as usize],
                    p,
                    Message::ToggleLrclib,
                ),
                p,
            ),
            setting_row(
                "YouTube Music Fallback",
                "Fall back to YouTube Music lyrics if LRCLIB has no match",
                animated_toggler(
                    app.settings.ytm_lyrics_fallback,
                    app.toggle_anims[ToggleKey::YtmLyricsFallback as usize],
                    p,
                    Message::ToggleYtmLyricsFallback,
                ),
                p,
            ),
            setting_row(
                "Auto-Scroll Synced Lyrics",
                "Smoothly keep the active lyric line in view",
                animated_toggler(
                    app.settings.lyrics_auto_scroll,
                    app.toggle_anims[ToggleKey::LyricsAutoScroll as usize],
                    p,
                    Message::ToggleLyricsAutoScroll,
                ),
                p,
            ),
            extras::lyrics_extras_rows(app, p),
            setting_row(
                "Lyrics Font Size",
                &format!("{} px", app.settings.lyrics_font_size),
                slider(
                    18..=40,
                    app.settings.lyrics_font_size,
                    Message::SetLyricsFontSize,
                )
                .width(160)
                .style(track_slider(p.accent, 6.0))
                .into(),
                p,
            ),
        ]
        .spacing(12),
    )
    .padding(16)
    .style(list_panel(p, 14.0));

    let appearance_section = container(
        column![
            section_heading("Appearance & Discovery", p),
            setting_row(
                "UI Mode",
                "Basic dark surfaces or Gradient reactive colors matching Fullscreen Lyrics",
                pick_list(
                    &UiMode::ALL[..],
                    Some(app.settings.ui_mode),
                    Message::SetUiMode,
                )
                .font(p.font)
                .padding([8, 12])
                .style(dark_pick_list(p))
                .menu_style(dark_pick_list_menu(p))
                .into(),
                p,
            ),
            setting_row(
                "Gradient From Album Cover",
                "Color the gradient after the cover of the song that's playing instead of your accent color",
                animated_toggler(
                    app.settings.gradient_from_cover,
                    app.toggle_anims[ToggleKey::GradientFromCover as usize],
                    p,
                    Message::ToggleGradientFromCover,
                ),
                p,
            ),
            setting_row(
                "App Font",
                "Uses your system default font by default, or pick a custom font family",
                pick_list(
                    app.available_fonts.clone(),
                    Some(app.settings.ui_font.clone()),
                    Message::SetUiFont,
                )
                .font(p.font)
                .padding([8, 12])
                .style(dark_pick_list(p))
                .menu_style(dark_pick_list_menu(p))
                .into(),
                p,
            ),
            setting_row(
                "Accent Color",
                "Choose the accent color theme across buttons, highlights, and controls",
                pick_list(
                    &AccentMode::ALL[..],
                    Some(app.settings.accent_mode),
                    Message::SetAccentMode,
                ).font(p.font)
                .padding([8, 12])
                .style(dark_pick_list(p))
                .menu_style(dark_pick_list_menu(p))
                .into(),
                p,
            ),
            setting_row(
                "Pop-Up Mini Player",
                "Open a compact, always-on-top mini player window",
                column![
                    animated_toggler(
                        app.popup_window_id.is_some(),
                        app.toggle_anims[ToggleKey::PopupPlayer as usize],
                        p,
                        |_| Message::TogglePopupPlayer,
                    ),
                ]
                .into(),
                p,
            ),
            if app.popup_window_id.is_some() && is_wayland_session() {
                Element::from(
                    text("Wayland cannot force Always On Top — pin this window in your desktop environment's settings.")
                        .font(p.font)
                        .size(11)
                        .color(Color::from_rgb8(248, 204, 96)),
                )
            } else {
                space::horizontal().width(0).height(0).into()
            },
            setting_row(
                "Fullscreen Ambient Backdrop",
                "Render cover-reactive atmospheric glow in Fullscreen Lyrics mode",
                animated_toggler(
                    app.settings.ambient_backdrop,
                    app.toggle_anims[ToggleKey::AmbientBackdrop as usize],
                    p,
                    Message::ToggleAmbientBackdrop,
                ),
                p,
            ),
            setting_row(
                "Audio Spectrum Visualizer",
                "Show 24-band real-time frequency meter in Fullscreen mode",
                animated_toggler(
                    app.settings.visualizer_enabled,
                    app.toggle_anims[ToggleKey::Visualizer as usize],
                    p,
                    Message::ToggleVisualizer,
                ),
                p,
            ),
            setting_row(
                "Discord Activity",
                "Show your currently playing track on Discord",
                animated_toggler(
                    app.settings.discord_rpc_enabled,
                    app.toggle_anims[ToggleKey::DiscordRpc as usize],
                    p,
                    Message::ToggleDiscordRpc,
                ),
                p,
            ),
            setting_row(
                "Charts Region",
                "Country code used for YouTube Music Top Charts",
                pick_list(
                    countries,
                    Some(app.settings.chart_country.clone()),
                    Message::SetChartCountry,
                ).font(p.font)
                .padding([8, 12])
                .style(dark_pick_list(p))
                .menu_style(dark_pick_list_menu(p))
                .into(),
                p,
            ),
        ]
        .spacing(12),
    )
    .padding(16)
    .style(list_panel(p, 14.0));

    let session_kind = if !app.settings.ytm_cookie.trim().is_empty() {
        "Connected with your YouTube Music browser session."
    } else if app.settings.ytm_oauth.is_some() {
        "Connected via Google Device OAuth2."
    } else {
        "Not signed in."
    };

    let account_storage_section = container(
        column![
            section_heading("Account, Cache & Library Backup", p),
            setting_row(
                "YouTube Music Account",
                session_kind,
                row![
                    button(text("Switch Account").font(p.font).size(12).color(p.accent_fg))
                        .on_press_maybe(
                            (!app.web_login_running && !app.auth_submitting)
                                .then_some(Message::StartYtmWebLogin { fresh: true })
                        )
                        .padding([7, 13])
                        .style(accent_button(p, 999.0)),
                    button(text("Import cookies.txt").font(p.font).size(12).color(p.text_primary))
                        .on_press(Message::LoadCookiesFile)
                        .padding([7, 12])
                        .style(hero_glass_button(p, false, 999.0)),
                    button(
                        text("Sign Out").font(p.font)
                            .size(12)
                            .color(Color::from_rgb8(255, 190, 198)),
                    )
                    .on_press(Message::SignOutYtm)
                    .padding([7, 12])
                    .style(hero_glass_button(p, false, 999.0)),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
                p,
            ),
            setting_row(
                "Audio Disk Cache Limit",
                &format!(
                    "Audio: {:.1} MB · Covers: {:.1} MB · Lyrics: {:.1} MB (limit {} MB)",
                    audio_mb, covers_mb, lyrics_mb, app.settings.max_audio_cache_mb
                ),
                row![
                    slider(
                        0..=2048,
                        app.settings.max_audio_cache_mb,
                        Message::SetMaxCacheMb,
                    )
                    .width(140)
                    .style(track_slider(p.accent, 6.0)),
                    button(text("Clear Caches").font(p.font).size(12))
                        .on_press(Message::ClearCaches)
                        .padding([7, 12])
                        .style(hero_glass_button(p, false, 8.0)),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .into(),
                p,
            ),
            setting_row(
                "Local Library Backup",
                "Export or restore liked songs, playlists, history, and stats",
                row![
                    button(text("Export JSON").font(p.font).size(12))
                        .on_press(Message::ExportLibraryJson)
                        .padding([7, 12])
                        .style(hero_glass_button(p, false, 8.0)),
                    button(text("Import JSON").font(p.font).size(12))
                        .on_press(Message::ImportLibraryJson)
                        .padding([7, 12])
                        .style(hero_glass_button(p, false, 8.0)),
                ]
                .spacing(8)
                .into(),
                p,
            ),
            setting_row(
                "Check for Updates on Startup",
                "Automatically prompt when a new Tuner version is released",
                animated_toggler(
                    app.settings.auto_check_updates,
                    app.toggle_anims[ToggleKey::AutoUpdateCheck as usize],
                    p,
                    Message::ToggleAutoUpdateCheck,
                ),
                p,
            ),
            setting_row(
                "Version & Updates",
                &match &app.available_update {
                    Some(upd) => format!(
                        "Current build: v{} · New version v{} available",
                        crate::model::BUILD_VERSION,
                        upd.version
                    ),
                    None => format!("Current build: v{}", crate::model::BUILD_VERSION),
                },
                {
                    let mut actions = row![].spacing(8).align_y(Alignment::Center);
                    if let Some(upd) = &app.available_update {
                        actions = actions.push(
                            button(
                                text(format!("Download v{}", upd.version))
                                    .font(p.font)
                                    .size(12)
                                    .color(p.accent_fg),
                            )
                            .on_press(Message::StartUpdateDownload)
                            .padding([7, 12])
                            .style(accent_button(p, 8.0)),
                        );
                    }
                    let check_label = if app.update_checking {
                        "Checking…"
                    } else {
                        "Check for Updates"
                    };
                    actions = actions.push(
                        button(text(check_label).font(p.font).size(12))
                            .on_press(Message::CheckForUpdates)
                            .padding([7, 12])
                            .style(hero_glass_button(p, false, 8.0)),
                    );
                    actions.into()
                },
                p,
            ),
            text("Shortcuts: Space Play/Pause · ←/→ Seek ±5s · ↑/↓ Volume · M Mute · L Lyrics · Q Queue · Ctrl+K Search").font(p.font)
                .size(12)
                .color(p.text_muted),
        ]
        .spacing(14),
    )
    .padding(16)
    .style(list_panel(p, 14.0));

    let content = column![
        text("Settings")
            .size(30)
            .font(Font {
                weight: Weight::Bold,
                ..p.font
            })
            .color(p.text_primary),
        audio_section,
        extras::everyday_section(app, p),
        lyrics_section,
        appearance_section,
        extras::lastfm_section(app, p),
        account_storage_section,
    ]
    .spacing(16)
    .padding(Padding {
        top: 0.0,
        right: 10.0,
        bottom: 24.0,
        left: 0.0,
    });

    scrollable(content)
        .id(app.settings_scroll_id.clone())
        .on_scroll(|vp| Message::SettingsScrolled(vp.absolute_offset().y))
        .height(Length::Fill)
        .direction(scrollable::Direction::Vertical(slim_scrollbar()))
        .style(dark_scrollable(p))
        .into()
}

fn lyrics_drawer<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let header = row![
        icons::icon(icons::LYRICS, 16.0, p.accent),
        text("Lyrics").size(15).font(Font {
            weight: Weight::Semibold,
            ..p.font
        }),
        space::horizontal(),
        button(text("Fullscreen").font(p.font).size(11))
            .on_press(Message::ToggleCinemaMode)
            .padding([4, 9])
            .style(hero_glass_button(p, false, 999.0)),
        button(text("-0.2s").font(p.font).size(11))
            .on_press(Message::NudgeLyricsOffset(-200))
            .padding([4, 7])
            .style(ghost_button(p, false)),
        text(format!("{:+.1}s", app.settings.lyrics_offset_ms as f32 / 1000.0)).font(p.font)
            .size(11)
            .color(p.text_muted),
        button(text("+0.2s").font(p.font).size(11))
            .on_press(Message::NudgeLyricsOffset(200))
            .padding([4, 7])
            .style(ghost_button(p, false)),
        button(icons::icon(icons::CLOSE, 14.0, p.text_secondary))
            .on_press(Message::ToggleRightPanel(RightPanel::Lyrics))
            .padding(5)
            .style(ghost_button(p, false)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let body = lyrics_body(app, p, 17, false);

    container(
        column![
            header,
            rule::horizontal(1),
            body,
        ]
        .spacing(10),
    )
    .width(340)
    .height(Length::Fill)
    .padding(14)
    .style(drawer_container(p))
    .into()
}

fn equalizer_drawer<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let header = row![
        icons::icon(icons::EQUALIZER, 16.0, p.accent),
        text("Equalizer").size(15).font(Font {
            weight: Weight::Semibold,
            ..p.font
        }),
        space::horizontal(),
        animated_toggler(
            app.settings.eq_enabled,
            app.toggle_anims[ToggleKey::EqEnabled as usize],
            p,
            Message::ToggleEqEnabled,
        ),
        button(icons::icon(icons::CLOSE, 14.0, p.text_secondary))
            .on_press(Message::ToggleRightPanel(RightPanel::Equalizer))
            .padding(5)
            .style(ghost_button(p, false)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let preset_row = row![
        pick_list(
            &EqPreset::ALL[..],
            Some(app.settings.eq_preset),
            Message::SetEqPreset,
        )
        .font(p.font)
        .padding([6, 10])
        .width(Length::Fill)
        .style(dark_pick_list(p))
        .menu_style(dark_pick_list_menu(p)),
        button(text("Reset").font(p.font).size(11))
            .on_press(Message::ResetEq)
            .padding([6, 10])
            .style(hero_glass_button(p, false, 8.0)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let curve_canvas = container(
        canvas(EqualizerCurveCanvas {
            gains: app.settings.eq_gains,
            bands: app.smooth_spectrum,
            enabled: app.settings.eq_enabled,
            primary: p.accent,
            secondary: p.accent_secondary,
            energy: p.reactive_energy,
            gradient_mode: p.is_gradient(),
        })
        .width(Length::Fill)
        .height(112),
    )
    .style(surface_panel(p, 10.0));

    let slider_fill = if app.settings.eq_enabled {
        p.accent
    } else {
        Color::from_rgba8(255, 255, 255, 0.30)
    };

    let mut sliders_row = row![].spacing(4).align_y(Alignment::Center);
    for idx in 0..EQ_BANDS {
        let db = app.settings.eq_gains[idx];
        let band_col = column![
            text(format!("{db:+.0}"))
                .font(p.font)
                .size(10)
                .color(if db.abs() > 0.1 && app.settings.eq_enabled {
                    p.accent
                } else {
                    p.text_muted
                }),
            vertical_slider(-12.0_f32..=12.0_f32, db, move |v| Message::SetEqBand {
                band: idx,
                db: v,
            })
            .step(0.5_f32)
            .height(Length::Fill)
            .style(track_slider(slider_fill, 5.0)),
            text(EQ_LABELS[idx])
                .font(p.font)
                .size(10)
                .color(p.text_secondary),
        ]
        .spacing(6)
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .height(Length::Fill);

        sliders_row = sliders_row.push(band_col);
    }

    let sliders_panel = container(sliders_row)
        .padding([12, 8])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(surface_panel(p, 12.0));

    container(
        column![
            header,
            rule::horizontal(1),
            preset_row,
            curve_canvas,
            sliders_panel,
        ]
        .spacing(10),
    )
    .width(340)
    .height(Length::Fill)
    .padding(14)
    .style(drawer_container(p))
    .into()
}

fn queue_drawer<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let header = row![
        icons::icon(icons::QUEUE, 16.0, p.accent),
        text(format!("Queue ({})", app.queue.len()))
            .size(15)
            .font(Font {
                weight: Weight::Semibold,
                ..p.font
            }),
        space::horizontal(),
        button(text("Save").font(p.font).size(12))
            .on_press_maybe((!app.queue.is_empty()).then_some(Message::SaveQueueAsPlaylist))
            .padding([4, 8])
            .style(ghost_button(p, false)),
        button(text("Clear").font(p.font).size(12))
            .on_press_maybe((app.queue.len() > 1).then_some(Message::ClearQueue))
            .padding([4, 8])
            .style(ghost_button(p, false)),
        button(icons::icon(icons::CLOSE, 14.0, p.text_secondary))
            .on_press(Message::ToggleRightPanel(RightPanel::Queue))
            .padding(5)
            .style(ghost_button(p, false)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let sleep_row = row![
        text(extras::sleep_label(app)).font(p.font).size(12).color(p.text_secondary),
        space::horizontal(),
        extras::sleep_picker(app, p),
    ]
    .align_y(Alignment::Center);

    let mut list = column![].spacing(4);
    if app.queue.is_empty() {
        list = list.push(
            text("Queue is empty. Play any track or start Wave.").font(p.font)
                .size(13)
                .color(p.text_muted),
        );
    } else {
        for (i, t) in app.queue.iter().enumerate() {
            let is_curr = app.queue_index == Some(i);
            let mut controls = row![].spacing(2).align_y(Alignment::Center);
            if i > 0 {
                controls = controls.push(
                    button(icons::icon(icons::ARROW_UP, 13.0, p.text_secondary))
                        .on_press(Message::MoveQueueItem { from: i, to: i - 1 })
                        .padding(4)
                        .style(ghost_button(p, false)),
                );
            }
            if i + 1 < app.queue.len() {
                controls = controls.push(
                    button(icons::icon(icons::ARROW_DOWN, 13.0, p.text_secondary))
                        .on_press(Message::MoveQueueItem { from: i, to: i + 1 })
                        .padding(4)
                        .style(ghost_button(p, false)),
                );
            }
            controls = controls.push(
                button(icons::icon(icons::CLOSE, 13.0, p.text_muted))
                    .on_press(Message::RemoveQueueItem(i))
                    .padding(4)
                    .style(ghost_button(p, false)),
            );

            let row_btn = button(
                row![
                    cover_box(app, p, t.thumbnail_url.as_deref(), &t.title, 40.0, 6.0),
                    column![
                        text(&t.title).font(p.font)
                            .size(13)
                            .color(if is_curr { p.accent } else { p.text_primary }),
                        text(t.artist_line()).font(p.font).size(11).color(p.text_secondary),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .on_press_with(move || Message::PlayListAt {
                tracks: app.queue.clone(),
                index: i,
            })
            .width(Length::Fill)
            .padding([6, 8])
            .style(track_row_button(p, is_curr));

            list = list.push(
                row![row_btn, controls]
                    .spacing(4)
                    .align_y(Alignment::Center),
            );
        }
    }

    container(
        column![
            header,
            sleep_row,
            rule::horizontal(1),
            scrollable(list)
                .height(Length::Fill)
                .direction(scrollable::Direction::Vertical(slim_scrollbar()))
                .style(dark_scrollable(p)),
        ]
        .spacing(10),
    )
    .width(340)
    .height(Length::Fill)
    .padding(14)
    .style(drawer_container(p))
    .into()
}

fn cinema_view<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let collapse_notch = container(
        button(icons::icon(icons::CHEVRON_DOWN, 16.0, Color::WHITE))
            .on_press(Message::ToggleCinemaMode)
            .padding([6, 10])
            .style(ghost_button(p, false)),
    )
    .style(notch_container(p));

    let source_label = app
        .lyrics
        .as_ref()
        .map(|l| l.source.label())
        .unwrap_or("Tuner Lyrics");
    let offset_text = format!(
        "{:.1}s",
        app.settings.lyrics_offset_ms as f32 / 1000.0
    );

    let center_notch = container(
        row![
            icons::icon(icons::LYRICS, 13.0, Color::from_rgba8(255, 255, 255, 0.80)),
            text(source_label)
                .size(12)
                .font(Font {
                    weight: Weight::Medium,
                    ..p.font
                })
                .color(Color::WHITE),
            container(space::horizontal().width(1))
                .height(14)
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::from_rgba8(255, 255, 255, 0.16))),
                    ..Default::default()
                }),
            button(text("−").font(p.font).size(13).color(Color::WHITE))
                .on_press(Message::NudgeLyricsOffset(-200))
                .padding([2, 6])
                .style(ghost_button(p, false)),
            text(offset_text).font(p.font).size(12).color(p.text_secondary),
            button(text("+").font(p.font).size(13).color(Color::WHITE))
                .on_press(Message::NudgeLyricsOffset(200))
                .padding([2, 6])
                .style(ghost_button(p, false)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([4, 14])
    .style(notch_container(p));

    #[cfg(target_os = "linux")]
    let top_chrome: Element<'a, Message> = mouse_area(
        row![
            collapse_notch,
            space::horizontal(),
            center_notch,
            space::horizontal(),
            linux_window_controls(p),
        ]
        .align_y(Alignment::Center),
    )
    .on_press(Message::DragWindow)
    .into();

    #[cfg(not(target_os = "linux"))]
    let top_chrome = row![
        collapse_notch,
        space::horizontal(),
        center_notch,
        space::horizontal(),
        container(space::horizontal().width(36)),
    ]
    .align_y(Alignment::Center);

    let left_column: Element<'a, Message> = if let Some(track) = &app.current_track {
        let liked = app.is_liked(&track.id);
        let artist_btn: Element<'a, Message> = match track.artists.first().and_then(|a| a.id.clone()) {
            Some(aid) => button(
                text(track.artist_line()).font(p.font)
                    .size(14)
                    .color(Color::from_rgba8(255, 255, 255, 0.72)),
            )
            .on_press(Message::OpenArtist(aid))
            .padding(0)
            .style(ghost_button(p, false))
            .into(),
            None => text(track.artist_line()).font(p.font)
                .size(14)
                .color(Color::from_rgba8(255, 255, 255, 0.72))
                .into(),
        };

        let info_row = row![
            column![
                text(&track.title)
                    .size(21)
                    .font(Font {
                        weight: Weight::Bold,
                        ..p.font
                    })
                    .color(Color::WHITE),
                artist_btn,
            ]
            .spacing(3)
            .width(Length::Fill),
            button(icons::icon(icons::RADIO, 15.0, p.text_secondary))
                .on_press(Message::StartRadio(track.id.clone()))
                .width(38)
                .height(38)
                .padding(10)
                .style(hero_glass_button(p, false, 10.0)),
            button(icons::icon(
                if liked { icons::CHECK } else { icons::HEART_OUTLINE },
                16.0,
                Color::WHITE,
            ))
            .on_press(Message::ToggleLike(track.clone()))
            .width(38)
            .height(38)
            .padding(10)
            .style(hero_glass_button(p, liked, 10.0)),
        ]
        .spacing(12)
        .align_y(Alignment::Center);

        let current_frac = if let Some(preview) = app.seeking_preview {
            preview
        } else if app.duration_ms > 0 {
            (app.smooth_position_ms as f32 / app.duration_ms as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let display_ms = if let Some(preview) = app.seeking_preview {
            (f64::from(preview) * app.duration_ms as f64) as u64
        } else {
            app.smooth_position_ms as u64
        };
        let dur_label = if app.duration_ms > 0 {
            format_millis(app.duration_ms)
        } else {
            "--:--".to_string()
        };

        let timeline = column![
            slider(0.0..=1.0, current_frac, Message::SeekChanged)
                .step(0.001_f32)
                .on_release(Message::SeekReleased)
                .style(track_slider(Color::WHITE, 5.5)),
            row![
                text(format_millis(display_ms)).font(p.font)
                    .size(11)
                    .color(Color::from_rgba8(255, 255, 255, 0.70)),
                space::horizontal(),
                text(dur_label).font(p.font)
                    .size(11)
                    .color(Color::from_rgba8(255, 255, 255, 0.70)),
            ],
        ]
        .spacing(4);

        let play_icon = match app.status {
            PlaybackStatus::Playing => icons::PAUSE,
            _ => icons::PLAY,
        };
        let repeat_icon = match app.repeat_mode {
            RepeatMode::One => icons::REPEAT_ONE,
            _ => icons::REPEAT,
        };

        let transport = row![
            button(icons::icon(
                icons::SHUFFLE,
                16.0,
                if app.shuffle_enabled {
                    Color::WHITE
                } else {
                    Color::from_rgba8(255, 255, 255, 0.65)
                }
            ))
            .on_press(Message::ToggleShuffle)
            .padding(8)
            .style(ghost_button(p, app.shuffle_enabled)),
            button(icons::icon(icons::PREV, 22.0, Color::WHITE))
                .on_press(Message::PrevTrack)
                .padding(8)
                .style(ghost_button(p, false)),
            button(icons::icon(play_icon, 28.0, Color::WHITE))
                .on_press(Message::TogglePlayPause)
                .padding(10)
                .style(ghost_button(p, false)),
            button(icons::icon(icons::NEXT, 22.0, Color::WHITE))
                .on_press(Message::NextTrack)
                .padding(8)
                .style(ghost_button(p, false)),
            button(icons::icon(
                repeat_icon,
                16.0,
                if app.repeat_mode != RepeatMode::Off {
                    Color::WHITE
                } else {
                    Color::from_rgba8(255, 255, 255, 0.65)
                }
            ))
            .on_press(Message::CycleRepeat)
            .padding(8)
            .style(ghost_button(p, app.repeat_mode != RepeatMode::Off)),
        ]
        .spacing(16)
        .align_y(Alignment::Center);

        let vol_row = row![
            button(icons::icon(
                if app.muted || app.settings.volume <= 0.01 {
                    icons::MUTE
                } else {
                    icons::VOLUME
                },
                16.0,
                Color::from_rgba8(255, 255, 255, 0.80),
            ))
            .on_press(Message::ToggleMute)
            .padding(4)
            .style(ghost_button(p, false)),
            slider(
                0.0..=1.0,
                if app.muted { 0.0 } else { app.settings.volume },
                Message::VolumeChanged,
            )
            .step(0.01_f32)
            .width(165)
            .style(track_slider(Color::WHITE, 4.5)),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let mut stack_col = column![
            cover_box(app, p, track.thumbnail_url.as_deref(), &track.title, 328.0, 14.0),
            info_row,
            timeline,
            transport,
            vol_row,
        ]
        .spacing(16)
        .align_x(Alignment::Center)
        .width(340);

        if app.settings.visualizer_enabled {
            stack_col = stack_col.push(
                canvas(SpectrumVisualizer {
                    bands: app.smooth_spectrum,
                    primary: Color::WHITE,
                    secondary: p.accent,
                })
                .width(328)
                .height(34),
            );
        }

        container(stack_col)
            .width(Length::FillPortion(4))
            .height(Length::Fill)
            .center_x(Length::FillPortion(4))
            .center_y(Length::Fill)
            .into()
    } else {
        container(text("No track playing").font(p.font).size(18).color(p.text_muted))
            .width(Length::FillPortion(4))
            .height(Length::Fill)
            .center_x(Length::FillPortion(4))
            .center_y(Length::Fill)
            .into()
    };

    let right_lyrics = container(lyrics_body(app, p, app.settings.lyrics_font_size, true))
        .width(Length::FillPortion(5))
        .height(Length::Fill)
        .padding(Padding {
            top: 24.0,
            right: 28.0,
            bottom: 12.0,
            left: 12.0,
        });

    let stage = column![
        top_chrome,
        row![left_column, right_lyrics]
            .spacing(36)
            .height(Length::Fill)
            .align_y(Alignment::Center),
    ]
    .padding(Padding {
        top: 10.0,
        right: 24.0,
        bottom: 18.0,
        left: 24.0,
    })
    .spacing(8)
    .height(Length::Fill);

    if app.settings.ambient_backdrop {
        let backdrop = canvas(AmbientBackdrop {
            primary: p.glow,
            secondary: p.glow_secondary,
            energy: app.smooth_energy,
            enabled: true,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        stack![backdrop, stage]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        stage.into()
    }
}

pub fn lyrics_line_id(line: usize) -> iced::widget::Id {
    format!("lyrics_line_{line}").into()
}

fn lyrics_body<'a>(
    app: &'a TunerApp,
    p: TunerPalette,
    base_size: u16,
    stage_mode: bool,
) -> Element<'a, Message> {
    if app.current_track.is_none() {
        return container(
            text("Play a track to see synchronized LRCLIB lyrics.").font(p.font)
                .size(15)
                .color(p.text_muted),
        )
        .center_y(Length::Fill)
        .into();
    }

    if app.lyrics_loading {
        return container(
            text("Fetching synced lyrics from LRCLIB…").font(p.font)
                .size(15)
                .color(p.text_secondary),
        )
        .center_y(Length::Fill)
        .into();
    }

    let Some(lyrics) = &app.lyrics else {
        return container(
            text("No lyrics found on LRCLIB or YouTube Music for this track.").font(p.font)
                .size(15)
                .color(p.text_muted),
        )
        .center_y(Length::Fill)
        .into();
    };

    if lyrics.instrumental {
        return container(
            column![
                icons::icon(icons::DISC, 38.0, Color::WHITE),
                text("Instrumental")
                    .size(20)
                    .font(Font {
                        weight: Weight::Bold,
                        ..p.font
                    })
                    .color(Color::WHITE),
            ]
            .spacing(10)
            .align_x(Alignment::Center),
        )
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into();
    }

    let eff_ms = (app.smooth_position_ms as i64 + app.settings.lyrics_offset_ms).max(0) as u64;
    let active_idx = lyrics.active_line_index(eff_ms);
    let is_synced = lyrics.is_synced();

    let mut col = column![].spacing(if stage_mode { 18 } else { 10 });
    if !stage_mode {
        col = col.push(
            container(text(lyrics.source.label()).font(p.font).size(11).color(p.accent))
                .padding([4, 10])
                .style(pill_badge(p, true)),
        );
    }

    for (idx, line) in lyrics.lines.iter().enumerate() {
        let is_active = active_idx == Some(idx);
        let is_past = active_idx.is_some_and(|a| idx < a);

        if line.text.trim().is_empty() {
            col = col.push(space::vertical().height(if stage_mode { 10 } else { 6 }));
            continue;
        }

        let elem: Element<'a, Message> = if is_active && !line.words.is_empty() {
            let spans: Vec<iced::widget::text::Span<'a, (), Font>> = line
                .words
                .iter()
                .map(|w| {
                    let sung = eff_ms >= w.start_ms;
                    let current_word = eff_ms >= w.start_ms && eff_ms <= w.end_ms;
                    let word_col = if stage_mode || p.is_gradient() {
                        if current_word || sung {
                            Color::WHITE
                        } else {
                            Color::from_rgba8(255, 255, 255, 0.42)
                        }
                    } else if current_word {
                        p.accent
                    } else if sung {
                        Color::WHITE
                    } else {
                        Color::from_rgba8(255, 255, 255, 0.42)
                    };
                    span::<(), Font>(&w.text)
                        .color(word_col)
                        .font(Font {
                            weight: Weight::Bold,
                            ..p.font
                        })
                })
                .collect();
            rich_text::<(), Message, iced::Theme, iced::Renderer>(spans)
                .size(f32::from(if stage_mode { base_size + 2 } else { base_size + 1 }))
                .into()
        } else {
            let line_col = if is_active {
                Color::WHITE
            } else if is_past {
                Color::from_rgba8(255, 255, 255, 0.28)
            } else if is_synced {
                Color::from_rgba8(255, 255, 255, 0.36)
            } else {
                p.text_secondary
            };
            text(&line.text)
                .size(f32::from(if is_active { base_size + 2 } else { base_size }))
                .font(Font {
                    weight: if is_active || stage_mode {
                        Weight::Bold
                    } else {
                        Weight::Normal
                    },
                    ..p.font
                })
                .color(line_col)
                .into()
        };

        let elem = extras::with_line_extras(app, idx, elem, base_size, is_active, p);

        if is_synced {
            let start = line.start_ms;
            col = col.push(container(
                button(elem)
                    .on_press(Message::SeekToMs(start))
                    .width(Length::Fill)
                    .padding([if stage_mode { 6 } else { 4 }, 8])
                    .style(move |_, status| button::Style {
                        background: if !stage_mode && is_active {
                            Some(Background::Color(if p.is_gradient() {
                                Color::from_rgba8(255, 255, 255, 0.14)
                            } else {
                                Color { a: 0.22, ..p.accent }
                            }))
                        } else if matches!(status, button::Status::Hovered) {
                            Some(Background::Color(Color::from_rgba8(255, 255, 255, 0.06)))
                        } else {
                            None
                        },
                        text_color: Color::WHITE,
                        border: Border {
                            radius: 8.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
            ).id(lyrics_line_id(idx)));
        } else {
            col = col.push(container(elem).padding([2, 6]));
        }
    }

    scrollable(col.padding(Padding {
        top: if stage_mode { 40.0 } else { 6.0 },
        right: 14.0,
        bottom: 64.0,
        left: 4.0,
    }))
    .id(app.lyrics_scroll_id.clone())
    .height(Length::Fill)
    .direction(scrollable::Direction::Vertical(slim_scrollbar()))
    .style(dark_scrollable(p))
    .into()
}

fn player_bar_view<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let left_info: Element<'a, Message> = if let Some(track) = &app.current_track {
        let liked = app.is_liked(&track.id);
        let artist_btn: Element<'a, Message> = match track.artists.first().and_then(|a| a.id.clone()) {
            Some(aid) => button(text(track.artist_line()).font(p.font).size(12).color(p.text_secondary))
                .on_press(Message::OpenArtist(aid))
                .padding(0)
                .style(ghost_button(p, false))
                .into(),
            None => text(track.artist_line()).font(p.font)
                .size(12)
                .color(p.text_secondary)
                .into(),
        };

        let mut meta_row = row![].spacing(6).align_y(Alignment::Center);
        if track.is_explicit {
            meta_row = meta_row.push(
                container(
                    text("E")
                        .size(9)
                        .font(Font {
                            weight: Weight::Bold,
                            ..p.font
                        })
                        .color(p.text_secondary),
                )
                .padding([1, 4])
                .style(explicit_badge(p)),
            );
        }
        meta_row = meta_row.push(artist_btn);

        row![
            button(cover_box(app, p, track.thumbnail_url.as_deref(), &track.title, 46.0, 8.0))
                .on_press(Message::ToggleCinemaMode)
                .padding(0)
                .style(ghost_button(p, false)),
            column![
                button(
                    text(&track.title)
                        .size(14)
                        .font(Font {
                            weight: Weight::Semibold,
                            ..p.font
                        })
                        .color(p.text_primary),
                )
                .on_press(Message::ToggleCinemaMode)
                .padding(0)
                .style(ghost_button(p, false)),
                meta_row,
            ]
            .spacing(2)
            .width(Length::Fill),
            button(icons::icon(
                if liked { icons::HEART_FILLED } else { icons::HEART_OUTLINE },
                16.0,
                if liked { p.accent } else { p.text_secondary },
            ))
            .on_press(Message::ToggleLike(track.clone()))
            .padding(6)
            .style(ghost_button(p, liked)),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .width(Length::FillPortion(3))
        .into()
    } else {
        row![
            cover_box(app, p, None, "tuner-idle", 46.0, 8.0),
            column![
                text("Nothing playing")
                    .size(13)
                    .font(Font {
                        weight: Weight::Semibold,
                        ..p.font
                    })
                    .color(p.text_secondary),
                text("Pick a track to play").font(p.font)
                    .size(11)
                    .color(p.text_muted),
            ]
            .spacing(2),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .width(Length::FillPortion(3))
        .into()
    };

    let play_icon = match app.status {
        PlaybackStatus::Playing => icons::PAUSE,
        _ => icons::PLAY,
    };

    let repeat_icon = match app.repeat_mode {
        RepeatMode::One => icons::REPEAT_ONE,
        _ => icons::REPEAT,
    };

    let play_bg = p.brand_mint;
    let play_fg = p.accent_fg;

    let transport = row![
        button(icons::icon(
            icons::SHUFFLE,
            14.0,
            if app.shuffle_enabled {
                p.accent
            } else {
                p.text_secondary
            }
        ))
        .on_press(Message::ToggleShuffle)
        .padding(6)
        .style(ghost_button(p, app.shuffle_enabled)),
        button(icons::icon(icons::PREV, 16.0, p.text_primary))
            .on_press(Message::PrevTrack)
            .padding(6)
            .style(ghost_button(p, false)),
        button(icons::icon(play_icon, 16.0, play_fg))
            .on_press(Message::TogglePlayPause)
            .padding(9)
            .style(solid_pill_button(play_bg, play_fg, 999.0)),
        button(icons::icon(icons::NEXT, 16.0, p.text_primary))
            .on_press(Message::NextTrack)
            .padding(6)
            .style(ghost_button(p, false)),
        button(icons::icon(
            repeat_icon,
            14.0,
            if app.repeat_mode != RepeatMode::Off {
                p.accent
            } else {
                p.text_secondary
            }
        ))
        .on_press(Message::CycleRepeat)
        .padding(6)
        .style(ghost_button(p, app.repeat_mode != RepeatMode::Off)),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let current_frac = if let Some(preview) = app.seeking_preview {
        preview
    } else if app.duration_ms > 0 {
        (app.smooth_position_ms as f32 / app.duration_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let display_ms = if let Some(preview) = app.seeking_preview {
        (f64::from(preview) * app.duration_ms as f64) as u64
    } else {
        app.smooth_position_ms as u64
    };
    let duration_label = if app.duration_ms > 0 {
        format_millis(app.duration_ms)
    } else if app.current_track.is_some() {
        "--:--".to_string()
    } else {
        "0:00".to_string()
    };

    let seek_row = row![
        text(format_millis(display_ms)).font(p.font)
            .size(11)
            .color(p.text_muted),
        slider(0.0..=1.0, current_frac, Message::SeekChanged)
            .step(0.001_f32)
            .on_release(Message::SeekReleased)
            .width(Length::Fill)
            .style(track_slider(p.accent, 5.0)),
        text(duration_label).font(p.font)
            .size(11)
            .color(p.text_muted),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let center_col = column![transport, seek_row]
        .spacing(2)
        .align_x(Alignment::Center)
        .width(Length::FillPortion(5));

    let mut right_controls = row![].spacing(6).align_y(Alignment::Center);
    if let Some(codec) = &app.current_codec_label {
        right_controls = right_controls.push(
            container(text(codec).font(p.font).size(10).color(p.text_secondary))
                .padding([3, 7])
                .style(pill_badge(p, false)),
        );
    } else if app.status == PlaybackStatus::Loading {
        right_controls = right_controls.push(
            container(text("BUFFER").font(p.font).size(10).color(p.text_secondary))
                .padding([3, 7])
                .style(pill_badge(p, false)),
        );
    }

    right_controls = right_controls
        .push(
            button(icons::icon(
                icons::EQUALIZER,
                16.0,
                if app.right_panel == Some(RightPanel::Equalizer) || app.settings.eq_enabled {
                    p.accent
                } else {
                    p.text_secondary
                },
            ))
            .on_press(Message::ToggleRightPanel(RightPanel::Equalizer))
            .padding(6)
            .style(ghost_button(
                p,
                app.right_panel == Some(RightPanel::Equalizer),
            )),
        )
        .push(
            button(icons::icon(
                icons::LYRICS,
                16.0,
                if app.right_panel == Some(RightPanel::Lyrics) {
                    p.accent
                } else {
                    p.text_secondary
                },
            ))
            .on_press(Message::ToggleRightPanel(RightPanel::Lyrics))
            .padding(6)
            .style(ghost_button(p, app.right_panel == Some(RightPanel::Lyrics))),
        )
        .push(
            button(icons::icon(
                icons::QUEUE,
                16.0,
                if app.right_panel == Some(RightPanel::Queue) {
                    p.accent
                } else {
                    p.text_secondary
                },
            ))
            .on_press(Message::ToggleRightPanel(RightPanel::Queue))
            .padding(6)
            .style(ghost_button(p, app.right_panel == Some(RightPanel::Queue))),
        )
        .push(
            button(icons::icon(
                if app.muted || app.settings.volume <= 0.01 {
                    icons::MUTE
                } else {
                    icons::VOLUME
                },
                16.0,
                p.text_secondary,
            ))
            .on_press(Message::ToggleMute)
            .padding(6)
            .style(ghost_button(p, app.muted)),
        )
        .push(
            slider(
                0.0..=1.0,
                if app.muted { 0.0 } else { app.settings.volume },
                Message::VolumeChanged,
            )
            .step(0.01_f32)
            .width(86)
            .style(track_slider(p.accent, 4.5)),
        )
        .push(
            button(icons::icon(
                icons::PIP,
                15.0,
                if app.popup_window_id.is_some() {
                    p.accent
                } else {
                    p.text_secondary
                },
            ))
            .on_press(Message::TogglePopupPlayer)
            .padding(6)
            .style(ghost_button(p, app.popup_window_id.is_some())),
        )
        .push(
            button(icons::icon(
                icons::EXPAND,
                15.0,
                if app.cinema_mode {
                    p.accent
                } else {
                    p.text_secondary
                },
            ))
            .on_press(Message::ToggleCinemaMode)
            .padding(6)
            .style(ghost_button(p, app.cinema_mode)),
        );

    let right_wrap = container(right_controls)
        .width(Length::FillPortion(3))
        .align_right(Length::FillPortion(3));

    container(
        row![left_info, center_col, right_wrap]
            .spacing(16)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding(Padding {
        top: 6.0,
        right: 14.0,
        bottom: 8.0,
        left: 10.0,
    })
    .style(player_bar_container(p))
    .into()
}

pub fn popup_player_view<'a>(app: &'a TunerApp, p: TunerPalette) -> Element<'a, Message> {
    let top_drag = mouse_area(
        row![
            space::horizontal(),
            button(icons::icon(icons::CLOSE, 13.0, p.text_secondary))
                .on_press(Message::ClosePopupPlayer)
                .padding(3)
                .style(ghost_button(p, false)),
        ]
        .align_y(Alignment::Center)
        .padding([2, 4]),
    )
    .on_press(Message::DragPopupWindow);

    let (title_str, artist_str, thumb_url, liked) = if let Some(track) = &app.current_track {
        (
            track.title.clone(),
            track.artist_line(),
            track.thumbnail_url.as_deref(),
            app.is_liked(&track.id),
        )
    } else {
        (
            "Nothing playing".to_string(),
            "Pick a track in Tuner".to_string(),
            None,
            false,
        )
    };

    let cover = cover_box(app, p, thumb_url, &title_str, 58.0, 10.0);

    let is_playing = app.status == PlaybackStatus::Playing;
    let play_icon = if is_playing { icons::PAUSE } else { icons::PLAY };

    let transport = row![
        button(icons::icon(
            if liked {
                icons::HEART_FILLED
            } else {
                icons::HEART_OUTLINE
            },
            14.0,
            if liked { p.accent } else { p.text_secondary },
        ))
        .on_press_maybe(app.current_track.as_ref().map(|t| Message::ToggleLike(t.clone())))
        .padding(5)
        .style(ghost_button(p, false)),
        button(icons::icon(icons::PREV, 16.0, p.text_primary))
            .on_press(Message::PrevTrack)
            .padding(5)
            .style(ghost_button(p, false)),
        button(icons::icon(play_icon, 16.0, p.accent_fg))
            .on_press(Message::TogglePlayPause)
            .padding(7)
            .style(solid_pill_button(p.accent, p.accent_fg, 999.0)),
        button(icons::icon(icons::NEXT, 16.0, p.text_primary))
            .on_press(Message::NextTrack)
            .padding(5)
            .style(ghost_button(p, false)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let current_frac = if let Some(preview) = app.seeking_preview {
        preview
    } else if app.duration_ms > 0 {
        (app.smooth_position_ms as f32 / app.duration_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let display_ms = if let Some(preview) = app.seeking_preview {
        (f64::from(preview) * app.duration_ms as f64) as u64
    } else {
        app.smooth_position_ms as u64
    };
    let duration_label = if app.duration_ms > 0 {
        format_millis(app.duration_ms)
    } else if app.current_track.is_some() {
        "--:--".to_string()
    } else {
        "0:00".to_string()
    };

    let seek_row = row![
        text(format_millis(display_ms))
            .font(p.font)
            .size(10)
            .color(p.text_muted),
        slider(0.0..=1.0, current_frac, Message::SeekChanged)
            .step(0.001_f32)
            .on_release(Message::SeekReleased)
            .width(Length::Fill)
            .style(track_slider(p.accent, 4.5)),
        text(duration_label)
            .font(p.font)
            .size(10)
            .color(p.text_muted),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let main_row = row![
        cover,
        column![
            text(title_str)
                .size(14)
                .font(Font {
                    weight: Weight::Semibold,
                    ..p.font
                })
                .color(p.text_primary),
            text(artist_str)
                .font(p.font)
                .size(12)
                .color(p.text_secondary),
        ]
        .spacing(2)
        .width(Length::Fill),
        transport,
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    column![top_drag, main_row, seek_row]
        .spacing(8)
        .padding([8, 14])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn is_wayland_session() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::env::var("XDG_SESSION_TYPE")
            .is_ok_and(|v| v.eq_ignore_ascii_case("wayland"))
            || std::env::var_os("WAYLAND_DISPLAY").is_some()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

pub fn add_to_playlist_modal<'a>(
    app: &'a TunerApp,
    p: TunerPalette,
    track: &'a Track,
) -> Element<'a, Message> {
    let mut items = column![extras::account_playlist_buttons(app, p, track)].spacing(6);
    for pl in &app.library.playlists {
        items = items.push(
            button(
                row![
                    icons::icon(icons::PLAYLIST, 15.0, p.accent),
                    text(&pl.name).font(p.font).size(14),
                    space::horizontal(),
                    text(format!("{} tracks", pl.tracks.len())).font(p.font)
                        .size(12)
                        .color(p.text_muted),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .on_press(Message::AddTrackToLocalPlaylist {
                playlist_id: pl.id.clone(),
                track: track.clone(),
            })
            .width(Length::Fill)
            .padding([10, 12])
            .style(track_row_button(p, false)),
        );
    }

    let modal_box = container(
        column![
            row![
                text("Add to Playlist").size(18).font(Font {
                    weight: Weight::Bold,
                    ..p.font
                }),
                space::horizontal(),
                button(icons::icon(icons::CLOSE, 15.0, p.text_secondary))
                    .on_press(Message::CloseAddToPlaylist)
                    .padding(6)
                    .style(ghost_button(p, false)),
            ]
            .align_y(Alignment::Center),
            text(format!("{} — {}", track.title, track.artist_line())).font(p.font)
                .size(12)
                .color(p.text_secondary),
            row![
                text_input("Or create new playlist…", &app.new_playlist_name).font(p.font)
                    .on_input(Message::NewPlaylistNameChanged)
                    .on_submit(Message::CreateLocalPlaylist(Some(track.clone())))
                    .padding([8, 12])
                    .size(13)
                    .width(Length::Fill)
                    .style(search_input(p, 8.0)),
                button(text("Create & Add").font(p.font).size(12).color(p.accent_fg))
                    .on_press(Message::CreateLocalPlaylist(Some(track.clone())))
                    .padding([8, 12])
                    .style(accent_button(p, 8.0)),
            ]
            .spacing(8),
            scrollable(items)
                .height(Length::Fixed(220.0))
                .direction(scrollable::Direction::Vertical(slim_scrollbar()))
                .style(dark_scrollable(p)),
        ]
        .spacing(12),
    )
    .width(420)
    .padding(20)
    .style(elevated_panel(p, 16.0));

    container(modal_box)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba8(0, 0, 0, 0.68))),
            ..Default::default()
        })
        .into()
}

pub fn update_modal<'a>(
    app: &'a TunerApp,
    p: TunerPalette,
    upd: &'a crate::model::UpdateInfo,
) -> Element<'a, Message> {
    let mut body = column![
        row![
            text(format!("Update Available — v{}", upd.version))
                .size(18)
                .font(Font {
                    weight: Weight::Bold,
                    ..p.font
                })
                .color(p.text_primary),
            space::horizontal(),
            button(icons::icon(icons::CLOSE, 15.0, p.text_secondary))
                .on_press_maybe((!app.update_installing).then_some(Message::DismissUpdatePrompt))
                .padding(6)
                .style(ghost_button(p, false)),
        ]
        .align_y(Alignment::Center),
        text(format!(
            "Current build: v{}  →  New version: v{}",
            crate::model::BUILD_VERSION,
            upd.version
        ))
        .font(p.font)
        .size(13)
        .color(p.text_secondary),
    ]
    .spacing(12);

    if app.update_installing || app.update_finished {
        let pct = (app.update_progress * 100.0).round() as u32;
        let status_label = if app.update_status_text.is_empty() {
            "Updating…".to_string()
        } else {
            app.update_status_text.clone()
        };
        body = body.push(
            column![
                progress_bar(0.0..=1.0, app.update_progress)
                    .girth(8)
                    .style(accent_progress_bar(p)),
                row![
                    text(status_label)
                        .font(p.font)
                        .size(12)
                        .color(p.text_secondary)
                        .width(Length::Fill),
                    text(format!("{pct}%"))
                        .font(p.font)
                        .size(12)
                        .color(p.accent),
                ]
                .align_y(Alignment::Center),
            ]
            .spacing(6),
        );
    }

    if let Some(err) = &app.update_error {
        body = body.push(
            container(
                text(err.clone())
                    .font(p.font)
                    .size(12)
                    .color(Color::from_rgb8(255, 180, 188)),
            )
            .padding(10)
            .width(Length::Fill)
            .style(surface_panel(p, 8.0)),
        );
    }

    let actions: Element<'a, Message> = if app.update_finished {
        row![
            space::horizontal(),
            button(text("Later").font(p.font).size(12))
                .on_press(Message::DismissUpdatePrompt)
                .padding([8, 14])
                .style(hero_glass_button(p, false, 8.0)),
            button(text(if crate::updater::is_packaged() { "Install Now" } else { "Restart Tuner" }).font(p.font).size(12).color(p.accent_fg))
                .on_press(Message::RestartApp)
                .padding([8, 16])
                .style(accent_button(p, 8.0)),
        ]
        .spacing(8)
        .into()
    } else if app.update_installing {
        row![
            text(if crate::updater::is_packaged() {
                "Downloading update…"
            } else {
                "Downloading and compiling update…"
            })
                .font(p.font)
                .size(12)
                .color(p.text_muted),
        ]
        .into()
    } else {
        row![
            button(text("Remind me in 3 days").font(p.font).size(12))
                .on_press(Message::RemindUpdateLater)
                .padding([8, 12])
                .style(hero_glass_button(p, false, 8.0)),
            space::horizontal(),
            button(text("Release Notes").font(p.font).size(12))
                .on_press(Message::OpenUpdateUrl(upd.url.clone()))
                .padding([8, 12])
                .style(hero_glass_button(p, false, 8.0)),
            button(text("Download").font(p.font).size(12).color(p.accent_fg))
                .on_press(Message::StartUpdateDownload)
                .padding([8, 16])
                .style(accent_button(p, 8.0)),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    };

    body = body.push(actions);

    let modal_box = container(body)
        .width(460)
        .padding(22)
        .style(prompt_panel(p, 16.0));

    mouse_area(
        container(modal_box)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba8(0, 0, 0, 0.70))),
                ..Default::default()
            }),
    )
    .on_press(Message::Noop)
    .into()
}

fn section_heading<'a>(title: &str, p: TunerPalette) -> Element<'a, Message> {
    text(title.to_string())
        .size(20)
        .font(Font {
            weight: Weight::Bold,
            ..p.font
        })
        .color(p.text_primary)
        .into()
}

fn cover_box<'a>(
    app: &'a TunerApp,
    p: TunerPalette,
    url: Option<&str>,
    _fallback_seed: &str,
    size: f32,
    radius: f32,
) -> Element<'a, Message> {
    if let Some(handle) = url.and_then(|u| app.covers.get(u)) {
        container(
            image(handle.clone())
                .width(size)
                .height(size)
                .content_fit(ContentFit::Cover)
                .border_radius(radius),
        )
        .width(size)
        .height(size)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.bg_elevated)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: radius.into(),
            },
            ..Default::default()
        })
        .into()
    } else {
        container(icons::icon(icons::DISC, (size * 0.42).max(14.0), p.text_muted))
            .width(size)
            .height(size)
            .center_x(size)
            .center_y(size)
            .style(move |_| container::Style {
                background: Some(Background::Color(p.bg_elevated)),
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: radius.into(),
                },
                ..Default::default()
            })
            .into()
    }
}

/// `list_context` builds the queue to play from. It runs only when the row is
/// clicked: cloning the whole list for every row on every frame is quadratic.
fn track_row<'a>(
    app: &'a TunerApp,
    p: TunerPalette,
    track: &Track,
    index_label: Option<usize>,
    list_context: impl Fn() -> Vec<Track> + 'a,
    idx_in_list: usize,
) -> Element<'a, Message> {
    track_row_inner(app, p, track, index_label, move || Message::PlayListAt {
        tracks: list_context(),
        index: idx_in_list,
    })
}

fn search_track_row<'a>(
    app: &'a TunerApp,
    p: TunerPalette,
    track: &'a Track,
) -> Element<'a, Message> {
    track_row_inner(app, p, track, None, move || {
        Message::PlayTrackWithRadio(track.clone())
    })
}

fn track_row_inner<'a>(
    app: &'a TunerApp,
    p: TunerPalette,
    track: &Track,
    index_label: Option<usize>,
    on_play: impl Fn() -> Message + 'a,
) -> Element<'a, Message> {
    let is_curr = app.current_track.as_ref().map(|t| t.id.as_str()) == Some(track.id.as_str());
    let liked = app.is_liked(&track.id);

    let mut left = row![].spacing(12).align_y(Alignment::Center);
    if let Some(num) = index_label {
        left = left.push(
            container(
                text(format!("{num}")).font(p.font)
                    .size(13)
                    .color(if is_curr { p.accent } else { p.text_muted }),
            )
            .width(24)
            .align_right(24),
        );
    }

    let mut title_line = row![].spacing(6).align_y(Alignment::Center);
    if track.is_explicit {
        title_line = title_line.push(
            container(
                text("E")
                    .size(9)
                    .font(Font {
                        weight: Weight::Bold,
                        ..p.font
                    })
                    .color(p.text_secondary),
            )
            .padding([1, 4])
            .style(explicit_badge(p)),
        );
    }
    title_line = title_line.push(
        text(track.title.clone())
            .size(14)
            .font(Font {
                weight: if is_curr { Weight::Bold } else { Weight::Medium },
                ..p.font
            })
            .color(if is_curr { p.accent } else { p.text_primary }),
    );

    if index_label.is_none() || matches!(app.route, Route::Playlist { .. } | Route::Home | Route::Search | Route::Library) {
        left = left.push(cover_box(
            app,
            p,
            track.thumbnail_url.as_deref(),
            &track.title,
            42.0,
            8.0,
        ));
        let sub = track
            .album
            .as_ref()
            .map(|a| format!("{} · {}", track.artist_line(), a.name))
            .unwrap_or_else(|| track.artist_line());
        left = left.push(
            column![title_line, text(sub).font(p.font).size(12).color(p.text_muted)]
                .spacing(2)
                .width(Length::Fill),
        );
    } else {
        left = left.push(
            column![
                title_line,
                text(track.artist_line()).font(p.font).size(11).color(p.text_muted),
            ]
            .spacing(2)
            .width(Length::Fill),
        );
    }

    left = left.push(
        text(
            track
                .duration_secs
                .map(format_seconds)
                .unwrap_or_else(|| "--:--".to_string()),
        ).font(p.font)
        .size(12)
        .color(p.text_muted),
    );

    let main_btn = button(left)
        .on_press_with(on_play)
        .width(Length::Fill)
        .padding([8, 10])
        .style(track_row_button(p, is_curr));

    let actions = row![
        button(icons::icon(
            if liked {
                icons::HEART_FILLED
            } else {
                icons::HEART_OUTLINE
            },
            15.0,
            if liked { p.accent } else { p.text_secondary }
        ))
        .on_press(Message::ToggleLike(track.clone()))
        .padding(6)
        .style(ghost_button(p, liked)),
        button(icons::icon(icons::RADIO, 14.0, p.text_secondary))
            .on_press(Message::StartRadio(track.id.clone()))
            .padding(6)
            .style(ghost_button(p, false)),
        button(icons::icon(icons::NEXT, 14.0, p.text_secondary))
            .on_press(Message::PlayNext(track.clone()))
            .padding(6)
            .style(ghost_button(p, false)),
        button(icons::icon(icons::QUEUE_ADD, 15.0, p.text_secondary))
            .on_press(Message::AddToQueue(track.clone()))
            .padding(6)
            .style(ghost_button(p, false)),
        button(icons::icon(icons::PLUS, 15.0, p.text_secondary))
            .on_press(Message::OpenAddToPlaylist(track.clone()))
            .padding(6)
            .style(ghost_button(p, false)),
        extras::download_track_button(app, p, track),
    ]
    .spacing(2)
    .align_y(Alignment::Center);

    row![main_btn, actions]
        .spacing(4)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
}

fn track_card<'a>(
    app: &'a TunerApp,
    p: TunerPalette,
    track: &Track,
    list_context: impl Fn() -> Vec<Track> + 'a,
    idx: usize,
) -> Element<'a, Message> {
    button(
        column![
            cover_box(
                app,
                p,
                track.thumbnail_url.as_deref(),
                &track.title,
                150.0,
                10.0
            ),
            text(track.title.clone())
                .size(13)
                .font(Font {
                    weight: Weight::Semibold,
                    ..p.font
                })
                .color(p.text_primary),
            text(track.artist_line()).font(p.font).size(11).color(p.text_muted),
        ]
        .spacing(6)
        .width(150),
    )
    .on_press_with(move || Message::PlayListAt {
        tracks: list_context(),
        index: idx,
    })
    .padding(8)
    .style(card_button(p, 12.0))
    .into()
}

fn album_card<'a>(
    app: &'a TunerApp,
    p: TunerPalette,
    album: &'a AlbumSummary,
) -> Element<'a, Message> {
    let subtitle = match album.year {
        Some(y) => format!("{} · {y}", album.artist_line()),
        None => album.artist_line(),
    };
    button(
        column![
            cover_box(
                app,
                p,
                album.thumbnail_url.as_deref(),
                &album.title,
                150.0,
                10.0
            ),
            text(&album.title)
                .size(13)
                .font(Font {
                    weight: Weight::Semibold,
                    ..p.font
                })
                .color(p.text_primary),
            text(subtitle).font(p.font).size(11).color(p.text_muted),
        ]
        .spacing(6)
        .width(150),
    )
    .on_press(Message::OpenAlbum(album.id.clone()))
    .padding(8)
    .style(card_button(p, 12.0))
    .into()
}

fn artist_card<'a>(
    app: &'a TunerApp,
    p: TunerPalette,
    artist: &'a ArtistSummary,
) -> Element<'a, Message> {
    button(
        column![
            cover_box(
                app,
                p,
                artist.thumbnail_url.as_deref(),
                &artist.name,
                138.0,
                69.0
            ),
            text(&artist.name)
                .size(13)
                .font(Font {
                    weight: Weight::Semibold,
                    ..p.font
                })
                .color(p.text_primary),
            text(artist.subtitle.as_deref().unwrap_or("Artist")).font(p.font)
                .size(11)
                .color(p.text_muted),
        ]
        .spacing(6)
        .align_x(Alignment::Center)
        .width(142),
    )
    .on_press(Message::OpenArtist(artist.id.clone()))
    .padding(8)
    .style(card_button(p, 14.0))
    .into()
}

fn playlist_card<'a>(
    app: &'a TunerApp,
    p: TunerPalette,
    pl: &'a PlaylistSummary,
) -> Element<'a, Message> {
    let sub = pl
        .author
        .as_deref()
        .or(pl.track_count.map(|_| "Playlist"))
        .unwrap_or("Playlist");
    button(
        column![
            cover_box(app, p, pl.thumbnail_url.as_deref(), &pl.title, 150.0, 10.0),
            text(&pl.title)
                .size(13)
                .font(Font {
                    weight: Weight::Semibold,
                    ..p.font
                })
                .color(p.text_primary),
            text(sub).font(p.font).size(11).color(p.text_muted),
        ]
        .spacing(6)
        .width(150),
    )
    .on_press(Message::OpenPlaylist {
        id: pl.id.clone(),
        is_local: false,
    })
    .padding(8)
    .style(card_button(p, 12.0))
    .into()
}

fn stat_card<'a>(label: &str, value: String, p: TunerPalette) -> Element<'a, Message> {
    container(
        column![
            text(label.to_string()).font(p.font).size(12).color(p.text_secondary),
            text(value)
                .size(22)
                .font(Font {
                    weight: Weight::Bold,
                    ..p.font
                })
                .color(p.accent),
        ]
        .spacing(4),
    )
    .width(Length::FillPortion(1))
    .padding(14)
    .style(surface_panel(p, 12.0))
    .into()
}

fn setting_row<'a>(
    title: &str,
    desc: &str,
    control: Element<'a, Message>,
    p: TunerPalette,
) -> Element<'a, Message> {
    row![
        column![
            text(title.to_string()).font(p.font).size(14).color(p.text_primary),
            text(desc.to_string()).font(p.font).size(12).color(p.text_muted),
        ]
        .spacing(2)
        .width(Length::Fill),
        control,
    ]
    .spacing(16)
    .align_y(Alignment::Center)
    .into()
}

fn animated_toggler<'a>(
    is_on: bool,
    progress: f32,
    p: TunerPalette,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    button(
        canvas(AnimatedToggle {
            progress,
            accent: p.accent,
            accent_fg: p.accent_fg,
        })
        .width(44)
        .height(24),
    )
    .padding(0)
    .on_press(on_toggle(!is_on))
    .style(|_, _| button::Style {
        background: None,
        border: Border::default(),
        ..Default::default()
    })
    .into()
}

#[cfg(target_os = "linux")]
pub fn linux_resize_overlay<'a>() -> Element<'a, Message> {
    use iced::mouse::Interaction;
    use iced::window::Direction;

    let edge = 5.0;
    let corner = 10.0;

    let handle = |dir: Direction, cursor: Interaction, w: Length, h: Length| -> Element<'a, Message> {
        mouse_area(space::horizontal().width(w).height(h))
            .interaction(cursor)
            .on_press(Message::ResizeWindow(dir))
            .into()
    };

    let top_row = row![
        handle(Direction::NorthWest, Interaction::ResizingDiagonallyDown, Length::Fixed(corner), Length::Fixed(edge)),
        handle(Direction::North, Interaction::ResizingVertically, Length::Fill, Length::Fixed(edge)),
        handle(Direction::NorthEast, Interaction::ResizingDiagonallyUp, Length::Fixed(corner), Length::Fixed(edge)),
    ];

    let mid_row = row![
        handle(Direction::West, Interaction::ResizingHorizontally, Length::Fixed(edge), Length::Fill),
        space::horizontal().width(Length::Fill).height(Length::Fill),
        handle(Direction::East, Interaction::ResizingHorizontally, Length::Fixed(edge), Length::Fill),
    ]
    .height(Length::Fill);

    let bot_row = row![
        handle(Direction::SouthWest, Interaction::ResizingDiagonallyUp, Length::Fixed(corner), Length::Fixed(edge)),
        handle(Direction::South, Interaction::ResizingVertically, Length::Fill, Length::Fixed(edge)),
        handle(Direction::SouthEast, Interaction::ResizingDiagonallyDown, Length::Fixed(corner), Length::Fixed(edge)),
    ];

    column![top_row, mid_row, bot_row]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[cfg(target_os = "linux")]
fn linux_window_controls<'a>(p: TunerPalette) -> Element<'a, Message> {
    row![
        button(icons::icon(icons::MINIMIZE, 14.0, p.text_secondary))
            .on_press(Message::MinimizeWindow)
            .padding([6, 8])
            .style(ghost_button(p, false)),
        button(icons::icon(icons::MAXIMIZE, 13.0, p.text_secondary))
            .on_press(Message::ToggleMaximizeWindow)
            .padding([6, 8])
            .style(ghost_button(p, false)),
        button(icons::icon(icons::CLOSE, 14.0, p.text_secondary))
            .on_press(Message::CloseWindow)
            .padding([6, 8])
            .style(ghost_button(p, false)),
    ]
    .spacing(2)
    .align_y(Alignment::Center)
    .into()
}
