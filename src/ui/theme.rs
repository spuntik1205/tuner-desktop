use crate::model::{AccentMode, UiMode, SYSTEM_DEFAULT_FONT};
use iced::border;
use iced::font::{Family, Font};
use iced::widget::overlay::menu;
use iced::widget::{
    button, container, pick_list, progress_bar, scrollable, slider, svg, text_input,
};
use iced::{gradient, Background, Border, Color, Degrees, Shadow, Theme, Vector};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Copy)]
pub struct TunerPalette {
    #[allow(dead_code)]
    pub bg_base: Color,
    #[allow(dead_code)]
    pub bg_sidebar: Color,
    #[allow(dead_code)]
    pub bg_surface: Color,
    pub bg_elevated: Color,
    pub bg_card_hover: Color,
    #[allow(dead_code)]
    pub border_subtle: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_secondary: Color,
    pub accent_fg: Color,
    #[allow(dead_code)]
    pub accent_soft: Color,
    /// Tints of the gradient surfaces: the accent, or the album cover's colours.
    pub glow: Color,
    pub glow_secondary: Color,
    pub brand_mint: Color,
    pub danger: Color,
    #[allow(dead_code)]
    pub success: Color,
    pub font: Font,
    pub ui_mode: UiMode,
    pub reactive_energy: f32,
}

impl TunerPalette {
    pub fn from_mode(mode: AccentMode, dynamic_colors: Option<(Color, Color)>) -> Self {
        let _ = dynamic_colors;
        let brand_mint = Color::from_rgb8(255, 59, 78); // Crimson Red accent (#ff3b4e)
        let brand_mint_sec = Color::from_rgb8(255, 118, 132);
        let pistachio = Color::from_rgb8(220, 244, 202);
        let pistachio_sec = Color::from_rgb8(164, 217, 135);

        let (accent, accent_secondary) = match mode {
            AccentMode::Mint => (pistachio, pistachio_sec),
            AccentMode::Crimson => (brand_mint, brand_mint_sec),
            AccentMode::Indigo => (
                Color::from_rgb8(118, 134, 255),
                Color::from_rgb8(82, 198, 240),
            ),
            AccentMode::Emerald => (
                Color::from_rgb8(62, 224, 152),
                Color::from_rgb8(76, 192, 226),
            ),
            AccentMode::Amber => (
                Color::from_rgb8(248, 182, 76),
                Color::from_rgb8(236, 102, 102),
            ),
            AccentMode::Rose => (
                Color::from_rgb8(246, 104, 174),
                Color::from_rgb8(170, 112, 248),
            ),
        };

        let accent_fg = contrast_on(accent);

        Self {
            bg_base: Color::BLACK,
            bg_sidebar: Color::BLACK,
            bg_surface: Color::from_rgb8(10, 10, 10),
            bg_elevated: Color::from_rgb8(20, 20, 22),
            bg_card_hover: Color::from_rgb8(31, 31, 35),
            border_subtle: Color::from_rgba8(255, 255, 255, 0.08),
            text_primary: Color::WHITE,
            text_secondary: Color::from_rgba8(255, 255, 255, 0.70),
            text_muted: Color::from_rgba8(255, 255, 255, 0.45),
            accent,
            accent_secondary,
            accent_fg,
            accent_soft: Color { a: 0.16, ..accent },
            glow: accent,
            glow_secondary: accent_secondary,
            brand_mint,
            danger: Color::from_rgb8(239, 83, 96),
            success: Color::from_rgb8(62, 224, 152),
            font: Font::DEFAULT,
            ui_mode: UiMode::Basic,
            reactive_energy: 0.0,
        }
    }

    pub fn with_font(mut self, font: Font) -> Self {
        self.font = font;
        self
    }

    pub fn with_glow(mut self, (primary, secondary): (Color, Color)) -> Self {
        self.glow = primary;
        self.glow_secondary = secondary;
        self
    }

    pub fn with_ui_mode(mut self, ui_mode: UiMode, reactive_energy: f32) -> Self {
        self.ui_mode = ui_mode;
        self.reactive_energy = reactive_energy.clamp(0.0, 1.0);
        self
    }

    pub fn is_gradient(self) -> bool {
        self.ui_mode == UiMode::Gradient
    }
}

fn intern_font_name(name: &str) -> &'static str {
    static INTERNED: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let map = INTERNED.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().expect("font interner mutex poisoned");
    if let Some(&s) = guard.get(name) {
        return s;
    }
    let leaked: &'static str = Box::leak(name.to_string().into_boxed_str());
    guard.insert(name.to_string(), leaked);
    leaked
}

/// Resolves a user-selected font label into an `iced::Font`.
/// `"System Default"` and `"Sans-Serif"` map to `Font::DEFAULT` (`Family::SansSerif`),
/// preserving the OS/desktop's configured sans-serif font.
pub fn resolve_ui_font(choice: &str) -> Font {
    let trimmed = choice.trim();
    if trimmed.is_empty() || trimmed == SYSTEM_DEFAULT_FONT || trimmed == "Sans-Serif" {
        Font::DEFAULT
    } else if trimmed == "Serif" {
        Font {
            family: Family::Serif,
            ..Font::DEFAULT
        }
    } else if trimmed == "Monospace" {
        Font::MONOSPACE
    } else {
        Font::with_name(intern_font_name(trimmed))
    }
}

/// Returns selectable UI font options, starting with `"System Default"` and generic
/// families, followed by installed system fonts (via `fc-list` on Linux or common
/// cross-platform presets elsewhere).
pub fn available_fonts(current_selection: &str) -> Vec<String> {
    let mut list = vec![
        SYSTEM_DEFAULT_FONT.to_string(),
        "Sans-Serif".to_string(),
        "Serif".to_string(),
        "Monospace".to_string(),
    ];
    let mut discovered = BTreeSet::new();

    #[cfg(target_os = "linux")]
    {
        if let Ok(output) = std::process::Command::new("fc-list")
            .args([":", "family"])
            .output()
        {
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                for line in stdout.lines() {
                    for part in line.split(',') {
                        let name = part.trim();
                        if !name.is_empty() {
                            discovered.insert(name.to_string());
                        }
                    }
                }
            }
        }
    }

    if discovered.is_empty() {
        for preset in [
            "Arial",
            "Consolas",
            "Inter",
            "JetBrains Mono",
            "Noto Sans",
            "Roboto",
            "Segoe UI",
            "SF Pro Text",
        ] {
            discovered.insert(preset.to_string());
        }
    }

    let current = current_selection.trim();
    if !current.is_empty() && !list.iter().any(|x| x == current) {
        discovered.insert(current.to_string());
    }

    for name in discovered {
        if !list.iter().any(|x| x == &name) {
            list.push(name);
        }
    }
    list
}

/// The two dominant colours of an album cover, brightened enough to work as gradient
/// tints. Covers without real colour give a neutral grey.
pub fn cover_colors(bytes: &[u8]) -> Option<(Color, Color)> {
    const BINS: usize = 24;
    let img = image::load_from_memory(bytes).ok()?.thumbnail_exact(32, 32).to_rgb8();

    // Hue histogram, weighted by how colourful each pixel is.
    let mut bins = [(0.0f32, [0.0f32; 3]); BINS];
    for px in img.pixels() {
        let [r, g, b] = px.0.map(|c| f32::from(c) / 255.0);
        let max = r.max(g).max(b);
        let chroma = max - r.min(g).min(b);
        if chroma < 0.08 {
            continue;
        }
        let sextant = if max == r {
            ((g - b) / chroma).rem_euclid(6.0)
        } else if max == g {
            (b - r) / chroma + 2.0
        } else {
            (r - g) / chroma + 4.0
        };
        let bin = &mut bins[(sextant / 6.0 * BINS as f32) as usize % BINS];
        bin.0 += chroma;
        for (sum, c) in bin.1.iter_mut().zip([r, g, b]) {
            *sum += c * chroma;
        }
    }

    let total: f32 = bins.iter().map(|b| b.0).sum();
    if total < 0.02 * (img.width() * img.height()) as f32 {
        return Some((Color::from_rgb(0.62, 0.62, 0.68), Color::from_rgb(0.36, 0.36, 0.42)));
    }
    let strongest = |allowed: &dyn Fn(usize) -> bool| {
        (0..BINS).filter(|i| allowed(*i)).max_by(|a, b| bins[*a].0.total_cmp(&bins[*b].0))
    };
    let tint = |i: usize| {
        let (weight, sum) = bins[i];
        let peak = sum[0].max(sum[1]).max(sum[2]) / weight;
        let [r, g, b] = sum.map(|c| c / weight / peak * peak.max(0.85));
        Color::from_rgb(r, g, b)
    };
    let first = strongest(&|_| true)?;
    let primary = tint(first);
    let secondary = strongest(&|i| {
        let apart = i.abs_diff(first);
        apart.min(BINS - apart) >= 3
    })
    .filter(|i| bins[*i].0 >= bins[first].0 * 0.12)
    .map(tint)
    .unwrap_or_else(|| Color::from_rgb(primary.r * 0.6, primary.g * 0.6, primary.b * 0.6));
    Some((primary, secondary))
}

pub fn contrast_on(bg: Color) -> Color {
    let lum = 0.2126 * bg.r + 0.7152 * bg.g + 0.0722 * bg.b;
    if lum > 0.50 {
        Color::from_rgb8(16, 20, 13)
    } else {
        Color::WHITE
    }
}

pub fn sheet_container(p: TunerPalette) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let pulse = p.reactive_energy * 0.14;
        let bg = if p.is_gradient() {
            Color::from_rgba(
                0.05 + p.glow.r * (0.04 + pulse * 0.25),
                0.05 + p.glow.g * (0.04 + pulse * 0.25),
                0.07 + p.glow.b * (0.04 + pulse * 0.25),
                0.56,
            )
        } else {
            Color::from_rgb8(16, 16, 20)
        };
        container::Style {
            text_color: Some(p.text_primary),
            background: Some(Background::Color(bg)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 18.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn list_panel(p: TunerPalette, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let pulse = p.reactive_energy * 0.12;
        let bg = if p.is_gradient() {
            Color::from_rgba(
                0.08 + p.glow.r * (0.05 + pulse * 0.3),
                0.08 + p.glow.g * (0.05 + pulse * 0.3),
                0.10 + p.glow.b * (0.05 + pulse * 0.3),
                0.52,
            )
        } else {
            Color::from_rgb8(24, 24, 30)
        };
        container::Style {
            text_color: Some(p.text_primary),
            background: Some(Background::Color(bg)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: radius.into(),
            },
            ..Default::default()
        }
    }
}

/// Background for surfaces floating above the app (toasts, the update prompt): a
/// reactive gradient in gradient mode, `flat` otherwise. It stays opaque because
/// arbitrary content sits behind it.
fn floating_background(
    p: TunerPalette,
    from: Color,
    to: Color,
    strength: f32,
    flat: Color,
) -> Background {
    if !p.is_gradient() {
        return Background::Color(flat);
    }
    let tint = |c: Color, amount: f32| {
        let amount = amount * strength;
        Color::from_rgb(
            0.06 + (c.r - 0.06) * amount,
            0.06 + (c.g - 0.06) * amount,
            0.08 + (c.b - 0.08) * amount,
        )
    };
    let pulse = p.reactive_energy * 0.10;
    gradient::Linear::new(Degrees(135.0))
        .add_stop(0.0, tint(from, 0.34 + pulse))
        .add_stop(0.55, tint(from, 0.13 + pulse * 0.5))
        .add_stop(1.0, tint(to, 0.20 + pulse))
        .into()
}

pub fn toast_container(p: TunerPalette, error: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(p.text_primary),
        background: Some(if error {
            // Stronger than the accent tint, so errors stand out even when the
            // accent itself is red.
            let red = Color::from_rgb8(255, 40, 70);
            floating_background(p, red, red, 1.9, Color::from_rgb8(96, 20, 32))
        } else {
            let flat = Color::from_rgb8(28, 28, 36);
            floating_background(p, p.glow, p.glow_secondary, 1.0, flat)
        }),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    }
}

/// `elevated_panel` with the floating gradient applied in gradient mode.
pub fn prompt_panel(p: TunerPalette, radius: f32) -> impl Fn(&Theme) -> container::Style {
    let base = elevated_panel(p, radius);
    move |theme| {
        let mut style = base(theme);
        if p.is_gradient() {
            style.background = Some(floating_background(
                p,
                p.glow,
                p.glow_secondary,
                1.0,
                p.bg_elevated,
            ));
        }
        style
    }
}

pub fn drawer_container(p: TunerPalette) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let pulse = p.reactive_energy * 0.16;
        let bg = if p.is_gradient() {
            Color::from_rgba(
                0.06 + p.glow.r * (0.05 + pulse * 0.3),
                0.06 + p.glow.g * (0.05 + pulse * 0.3),
                0.08 + p.glow.b * (0.05 + pulse * 0.3),
                0.62,
            )
        } else {
            Color::from_rgb8(18, 18, 22)
        };
        container::Style {
            text_color: Some(p.text_primary),
            background: Some(Background::Color(bg)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 18.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn surface_panel(p: TunerPalette, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let bg = if p.is_gradient() {
            Color::from_rgba(
                0.09 + p.glow.r * 0.04,
                0.09 + p.glow.g * 0.04,
                0.12 + p.glow.b * 0.04,
                0.56,
            )
        } else {
            Color::from_rgb8(28, 28, 35)
        };
        container::Style {
            text_color: Some(p.text_primary),
            background: Some(Background::Color(bg)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: radius.into(),
            },
            ..Default::default()
        }
    }
}

pub fn elevated_panel(p: TunerPalette, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(p.text_primary),
        background: Some(Background::Color(Color::from_rgb8(28, 28, 35))),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: radius.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba8(0, 0, 0, 0.58),
            offset: Vector::new(0.0, 10.0),
            blur_radius: 28.0,
        },
        ..Default::default()
    }
}

pub fn player_bar_container(p: TunerPalette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(p.text_primary),
        background: None,
        ..Default::default()
    }
}

pub fn notch_container(p: TunerPalette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(p.text_primary),
        background: Some(Background::Color(Color::from_rgba8(18, 18, 22, 0.72))),
        border: Border {
            color: Color::from_rgba8(255, 255, 255, 0.10),
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    }
}

pub fn pill_badge(p: TunerPalette, accent: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(if accent { p.accent } else { p.text_secondary }),
        background: Some(Background::Color(if accent {
            Color { a: 0.16, ..p.accent }
        } else {
            Color::from_rgba8(255, 255, 255, 0.08)
        })),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

pub fn explicit_badge(p: TunerPalette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(p.text_secondary),
        background: Some(Background::Color(Color::from_rgba8(255, 255, 255, 0.14))),
        border: Border {
            radius: 4.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn rail_button(p: TunerPalette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = if active {
            if p.is_gradient() {
                Some(Background::Color(Color {
                    a: 0.22 + p.reactive_energy * 0.14,
                    ..p.accent
                }))
            } else {
                Some(Background::Color(Color::from_rgba8(255, 255, 255, 0.12)))
            }
        } else if matches!(status, button::Status::Hovered) {
            Some(Background::Color(Color::from_rgba8(255, 255, 255, 0.08)))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: if active {
                p.text_primary
            } else {
                p.text_secondary
            },
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 9.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn card_button(p: TunerPalette, radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                p.bg_card_hover
            } else {
                Color::TRANSPARENT
            })),
            text_color: p.text_primary,
            border: Border {
                color: if hovered {
                    Color::from_rgba8(255, 255, 255, 0.08)
                } else {
                    Color::TRANSPARENT
                },
                width: 1.0,
                radius: radius.into(),
            },
            ..Default::default()
        }
    }
}

pub fn track_row_button(
    p: TunerPalette,
    is_playing: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if is_playing {
            Some(Background::Color(Color::from_rgba8(255, 255, 255, 0.09)))
        } else if hovered {
            Some(Background::Color(Color::from_rgba8(255, 255, 255, 0.06)))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: p.text_primary,
            border: Border {
                radius: 10.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn solid_pill_button(
    fill: Color,
    fg: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => Color {
                r: (fill.r + 0.06).min(1.0),
                g: (fill.g + 0.06).min(1.0),
                b: (fill.b + 0.06).min(1.0),
                a: fill.a,
            },
            button::Status::Pressed => Color {
                r: (fill.r * 0.9).max(0.0),
                g: (fill.g * 0.9).max(0.0),
                b: (fill.b * 0.9).max(0.0),
                a: fill.a,
            },
            _ => fill,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                radius: radius.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn accent_button(p: TunerPalette, radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    solid_pill_button(p.accent, p.accent_fg, radius)
}

pub fn hero_glass_button(
    p: TunerPalette,
    active: bool,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if active {
                Color::from_rgba8(255, 255, 255, 0.16)
            } else if hovered {
                Color::from_rgba8(255, 255, 255, 0.14)
            } else {
                Color::from_rgba8(255, 255, 255, 0.08)
            })),
            text_color: if active { p.accent } else { p.text_primary },
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: radius.into(),
            },
            ..Default::default()
        }
    }
}

pub fn ghost_button(p: TunerPalette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let bg = if active {
            Some(Background::Color(Color::from_rgba8(255, 255, 255, 0.10)))
        } else if hovered {
            Some(Background::Color(Color::from_rgba8(255, 255, 255, 0.07)))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: if active { p.text_primary } else { p.text_secondary },
            border: Border {
                radius: 9.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn chip_button(p: TunerPalette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if active {
                Color::WHITE
            } else if hovered {
                Color::from_rgba8(255, 255, 255, 0.12)
            } else {
                Color::from_rgba8(255, 255, 255, 0.07)
            })),
            text_color: if active {
                Color::from_rgb8(16, 20, 13)
            } else {
                p.text_primary
            },
            border: Border {
                radius: 999.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn search_input(p: TunerPalette, radius: f32) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: Background::Color(Color::from_rgba8(255, 255, 255, 0.07)),
            border: Border {
                color: if focused {
                    Color::from_rgba8(255, 255, 255, 0.24)
                } else {
                    Color::from_rgba8(255, 255, 255, 0.08)
                },
                width: 1.0,
                radius: radius.into(),
            },
            icon: p.text_muted,
            placeholder: p.text_muted,
            value: p.text_primary,
            selection: Color { a: 0.30, ..p.accent },
        }
    }
}

pub fn track_slider(
    fill: Color,
    handle_radius: f32,
) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |_, status| {
        let hovered = matches!(
            status,
            slider::Status::Hovered | slider::Status::Dragged
        );
        slider::Style {
            rail: slider::Rail {
                backgrounds: (
                    Background::Color(fill),
                    Background::Color(Color::from_rgba8(255, 255, 255, 0.18)),
                ),
                width: if hovered { 5.0 } else { 3.5 },
                border: Border {
                    radius: 999.0.into(),
                    ..Default::default()
                },
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle {
                    radius: if hovered { handle_radius } else { 0.0 },
                },
                background: Background::Color(Color::WHITE),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
        }
    }
}

#[allow(dead_code)]
pub fn buffer_progress_bar(p: TunerPalette) -> impl Fn(&Theme) -> progress_bar::Style {
    move |_| progress_bar::Style {
        background: Background::Color(Color::from_rgba8(255, 255, 255, 0.05)),
        bar: Background::Color(Color::from_rgba8(255, 255, 255, 0.22)),
        border: border::rounded(999.0),
    }
    .tap_bg(p)
}

pub fn accent_progress_bar(p: TunerPalette) -> impl Fn(&Theme) -> progress_bar::Style {
    move |_| progress_bar::Style {
        background: Background::Color(Color::from_rgba8(255, 255, 255, 0.12)),
        bar: Background::Color(p.accent),
        border: border::rounded(999.0),
    }
}

trait ProgressStyleExt {
    fn tap_bg(self, p: TunerPalette) -> Self;
}

impl ProgressStyleExt for progress_bar::Style {
    fn tap_bg(self, _p: TunerPalette) -> Self {
        self
    }
}

pub fn dark_scrollable(p: TunerPalette) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |theme, status| {
        let mut s = scrollable::default(theme, status);
        s.container.text_color = Some(p.text_primary);

        let (v_dragged, v_hovered) = match status {
            scrollable::Status::Dragged {
                is_vertical_scrollbar_dragged,
                ..
            } => (is_vertical_scrollbar_dragged, false),
            scrollable::Status::Hovered {
                is_vertical_scrollbar_hovered,
                ..
            } => (false, is_vertical_scrollbar_hovered),
            _ => (false, false),
        };
        let (h_dragged, h_hovered) = match status {
            scrollable::Status::Dragged {
                is_horizontal_scrollbar_dragged,
                ..
            } => (is_horizontal_scrollbar_dragged, false),
            scrollable::Status::Hovered {
                is_horizontal_scrollbar_hovered,
                ..
            } => (false, is_horizontal_scrollbar_hovered),
            _ => (false, false),
        };

        let thumb_color = |dragged: bool, hovered: bool| {
            if dragged {
                Color { a: 0.85, ..p.accent }
            } else if hovered {
                Color::from_rgba8(255, 255, 255, 0.36)
            } else {
                Color::from_rgba8(255, 255, 255, 0.14)
            }
        };

        s.vertical_rail.background = None;
        s.vertical_rail.border = Border {
            radius: 999.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        };
        s.vertical_rail.scroller.background = Background::Color(thumb_color(v_dragged, v_hovered));
        s.vertical_rail.scroller.border = Border {
            radius: 999.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        };

        s.horizontal_rail.background = None;
        s.horizontal_rail.border = Border {
            radius: 999.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        };
        s.horizontal_rail.scroller.background = Background::Color(thumb_color(h_dragged, h_hovered));
        s.horizontal_rail.scroller.border = Border {
            radius: 999.0.into(),
            width: 0.0,
            color: Color::TRANSPARENT,
        };
        s
    }
}

pub fn dark_pick_list(p: TunerPalette) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style {
    move |_, status| {
        let hovered = matches!(status, pick_list::Status::Hovered | pick_list::Status::Opened { .. });
        pick_list::Style {
            text_color: p.text_primary,
            placeholder_color: p.text_muted,
            handle_color: p.text_secondary,
            background: Background::Color(if hovered {
                Color::from_rgb8(40, 40, 50)
            } else {
                Color::from_rgb8(30, 30, 38)
            }),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 10.0.into(),
            },
        }
    }
}

pub fn dark_pick_list_menu(p: TunerPalette) -> impl Fn(&Theme) -> menu::Style {
    move |_| menu::Style {
        background: Background::Color(Color::from_rgb8(28, 28, 35)),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 12.0.into(),
        },
        text_color: p.text_primary,
        selected_text_color: Color::WHITE,
        selected_background: Background::Color(Color { a: 0.28, ..p.accent }),
        shadow: Shadow {
            color: Color::from_rgba8(0, 0, 0, 0.58),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
    }
}

pub fn svg_tint(color: Color) -> impl Fn(&Theme, svg::Status) -> svg::Style {
    move |_, _| svg::Style { color: Some(color) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(pixel: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        let img = image::RgbImage::from_fn(64, 64, |x, y| image::Rgb(pixel(x, y)));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn cover_colors_follow_the_dominant_hues() {
        // Mostly dark blue, a smaller orange area and a white border.
        let (primary, secondary) = cover_colors(&png(|x, y| match (x, y) {
            (0..4, _) => [255, 255, 255],
            (_, 0..44) => [10, 30, 110],
            _ => [230, 120, 20],
        }))
        .unwrap();
        assert!(primary.b > 0.8 && primary.b > primary.r * 2.0, "{primary:?}");
        assert!(secondary.r > 0.8 && secondary.r > secondary.b * 2.0, "{secondary:?}");
    }

    #[test]
    fn covers_without_colour_give_a_neutral_grey() {
        for shade in [0, 128, 255] {
            let (c, _) = cover_colors(&png(|_, _| [shade; 3])).unwrap();
            assert!((c.r - c.b).abs() < 0.1, "{c:?}");
        }
        assert!(cover_colors(b"not an image").is_none());
    }
}
