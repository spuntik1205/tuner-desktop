use crate::audio::SPECTRUM_BANDS;
use crate::model::EQ_BANDS;
use iced::mouse;
use iced::widget::canvas::{self, gradient, Frame, Geometry, Path, Stroke};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

#[derive(Debug, Clone)]
pub struct AmbientBackdrop {
    pub primary: Color,
    pub secondary: Color,
    pub energy: f32,
    pub enabled: bool,
}

impl<Message> canvas::Program<Message> for AmbientBackdrop {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        if !self.enabled {
            return Vec::new();
        }

        let mut frame = Frame::new(renderer, bounds.size());
        #[cfg(target_os = "linux")]
        let bg = {
            let r = 16.0f32.min(bounds.width * 0.5).min(bounds.height * 0.5);
            let w = bounds.width;
            let h = bounds.height;
            Path::new(|b| {
                b.move_to(Point::new(r, 0.0));
                b.line_to(Point::new(w - r, 0.0));
                b.quadratic_curve_to(Point::new(w, 0.0), Point::new(w, r));
                b.line_to(Point::new(w, h - r));
                b.quadratic_curve_to(Point::new(w, h), Point::new(w - r, h));
                b.line_to(Point::new(r, h));
                b.quadratic_curve_to(Point::new(0.0, h), Point::new(0.0, h - r));
                b.line_to(Point::new(0.0, r));
                b.quadratic_curve_to(Point::new(0.0, 0.0), Point::new(r, 0.0));
                b.close();
            })
        };
        #[cfg(not(target_os = "linux"))]
        let bg = Path::rectangle(Point::ORIGIN, bounds.size());

        frame.fill(&bg, Color::from_rgb8(12, 10, 14));

        let pulse = (self.energy * 0.14).clamp(0.0, 0.18);
        let wash_a = gradient::Linear::new(
            Point::new(0.0, 0.0),
            Point::new(bounds.width * 0.85, bounds.height * 0.85),
        )
        .add_stop(
            0.0,
            Color {
                a: 0.34 + pulse,
                ..self.primary
            },
        )
        .add_stop(
            0.5,
            Color {
                a: 0.20 + pulse * 0.5,
                ..self.secondary
            },
        )
        .add_stop(
            1.0,
            Color {
                a: 0.12,
                ..self.primary
            },
        );
        frame.fill(&bg, wash_a);

        let wash_b = gradient::Linear::new(
            Point::new(bounds.width, 0.0),
            Point::new(bounds.width * 0.25, bounds.height),
        )
        .add_stop(
            0.0,
            Color {
                a: 0.24,
                ..self.secondary
            },
        )
        .add_stop(0.6, Color::TRANSPARENT);
        frame.fill(&bg, wash_b);

        vec![frame.into_geometry()]
    }
}

/// Top gradient wash anchored to the top 300px of a full-height sheet so `stack!` never clips content.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct SheetHeaderWash {
    pub primary: Color,
    pub secondary: Color,
    pub intensity: f32,
}

impl<Message> canvas::Program<Message> for SheetHeaderWash {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let wash_h = bounds.height.min(300.0);
        let rect = Path::rectangle(Point::ORIGIN, Size::new(bounds.width, wash_h));
        let top_alpha = (0.30 * self.intensity).clamp(0.08, 0.48);

        let grad = gradient::Linear::new(
            Point::new(bounds.width * 0.18, 0.0),
            Point::new(bounds.width * 0.24, wash_h),
        )
        .add_stop(
            0.0,
            Color {
                a: top_alpha,
                ..self.primary
            },
        )
        .add_stop(
            0.46,
            Color {
                a: top_alpha * 0.42,
                ..self.secondary
            },
        )
        .add_stop(1.0, Color::TRANSPARENT);

        frame.fill(&rect, grad);
        vec![frame.into_geometry()]
    }
}

#[derive(Debug, Clone)]
pub struct SpectrumVisualizer {
    pub bands: [f32; SPECTRUM_BANDS],
    pub primary: Color,
    pub secondary: Color,
}

impl<Message> canvas::Program<Message> for SpectrumVisualizer {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let count = self.bands.len();
        if count == 0 || bounds.width < 10.0 || bounds.height < 6.0 {
            return vec![frame.into_geometry()];
        }

        let gap = 4.0f32;
        let total_gaps = gap * (count.saturating_sub(1)) as f32;
        let bar_w = ((bounds.width - total_gaps) / count as f32).max(2.0);

        for (i, &amp) in self.bands.iter().enumerate() {
            let t = i as f32 / (count.saturating_sub(1).max(1) as f32);
            let bar_h = (amp.clamp(0.03, 1.0) * bounds.height).max(3.0);
            let x = i as f32 * (bar_w + gap);
            let y = bounds.height - bar_h;
            let bar = Path::rounded_rectangle(
                Point::new(x, y),
                Size::new(bar_w, bar_h),
                (bar_w * 0.45).into(),
            );
            let col = Color::from_rgba(
                self.primary.r * (1.0 - t) + self.secondary.r * t,
                self.primary.g * (1.0 - t) + self.secondary.g * t,
                self.primary.b * (1.0 - t) + self.secondary.b * t,
                0.85,
            );
            frame.fill(&bar, col);
        }

        vec![frame.into_geometry()]
    }
}

#[derive(Debug, Clone)]
pub struct AnimatedToggle {
    pub progress: f32,
    pub accent: Color,
    pub accent_fg: Color,
}

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    Color::from_rgba(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

impl<Message> canvas::Program<Message> for AnimatedToggle {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let t = self.progress.clamp(0.0, 1.0);
        let eased = t * t * (3.0 - 2.0 * t);
        let hovered = cursor.is_over(bounds);

        let track_off = if hovered {
            Color::from_rgba8(255, 255, 255, 0.22)
        } else {
            Color::from_rgba8(255, 255, 255, 0.14)
        };
        let track_on = if hovered {
            lerp_color(self.accent, Color::WHITE, 0.12)
        } else {
            self.accent
        };
        let track_color = lerp_color(track_off, track_on, eased);

        let radius = bounds.height * 0.5;
        let track = Path::rounded_rectangle(Point::ORIGIN, bounds.size(), radius.into());
        frame.fill(&track, track_color);

        let thumb_off = Color::from_rgba8(255, 255, 255, 0.88);
        let thumb_color = lerp_color(thumb_off, self.accent_fg, eased);

        let pad = 3.5;
        let base_r = (bounds.height - pad * 2.0) * 0.5;
        let pulse = 4.0 * t * (1.0 - t);
        let thumb_r = base_r + pulse * 1.1;
        let min_x = pad + base_r;
        let max_x = bounds.width - pad - base_r;
        let cx = min_x + (max_x - min_x) * eased;
        let cy = bounds.height * 0.5;

        let thumb = Path::circle(Point::new(cx, cy), thumb_r);
        frame.fill(&thumb, thumb_color);

        vec![frame.into_geometry()]
    }
}

#[derive(Debug, Clone)]
pub struct EqualizerCurveCanvas {
    pub gains: [f32; EQ_BANDS],
    pub bands: [f32; SPECTRUM_BANDS],
    pub enabled: bool,
    pub primary: Color,
    pub secondary: Color,
    pub energy: f32,
    pub gradient_mode: bool,
}

impl<Message> canvas::Program<Message> for EqualizerCurveCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width.max(1.0);
        let h = bounds.height.max(1.0);

        let bg_rect = Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 10.0.into());
        if self.gradient_mode {
            let pulse = (self.energy * 0.14).clamp(0.0, 0.18);
            let bg_grad = gradient::Linear::new(Point::ORIGIN, Point::new(w, h))
                .add_stop(
                    0.0,
                    Color {
                        a: 0.22 + pulse,
                        ..self.primary
                    },
                )
                .add_stop(
                    1.0,
                    Color {
                        a: 0.14 + pulse * 0.6,
                        ..self.secondary
                    },
                );
            frame.fill(&bg_rect, Color::from_rgba8(12, 12, 18, 0.55));
            frame.fill(&bg_rect, bg_grad);
        } else {
            frame.fill(&bg_rect, Color::from_rgba8(14, 14, 18, 0.85));
        }

        // Subtle horizontal dB gridlines (+6, 0, -6)
        for frac in [0.25_f32, 0.5, 0.75] {
            let y = h * frac;
            let line = Path::line(Point::new(8.0, y), Point::new(w - 8.0, y));
            let col = if (frac - 0.5).abs() < 0.01 {
                Color::from_rgba8(255, 255, 255, 0.18)
            } else {
                Color::from_rgba8(255, 255, 255, 0.07)
            };
            frame.stroke(
                &line,
                Stroke::default().with_width(1.0).with_color(col),
            );
        }

        // Reactive background spectrum bars
        let pad_x = 12.0;
        let inner_w = (w - pad_x * 2.0).max(10.0);
        let bar_gap = 3.0;
        let count = self.bands.len().max(1);
        let bar_w = ((inner_w - bar_gap * (count.saturating_sub(1) as f32)) / count as f32).max(2.0);
        let bar_alpha = if self.gradient_mode {
            0.34 + self.energy * 0.22
        } else {
            0.18
        };
        for (i, &amp) in self.bands.iter().enumerate() {
            let t = i as f32 / (count.saturating_sub(1).max(1) as f32);
            let bar_h = (amp.clamp(0.02, 1.0) * (h - 16.0)).max(2.0);
            let x = pad_x + i as f32 * (bar_w + bar_gap);
            let y = h - 6.0 - bar_h;
            let bar = Path::rounded_rectangle(
                Point::new(x, y),
                Size::new(bar_w, bar_h),
                (bar_w * 0.4).into(),
            );
            let col = lerp_color(self.primary, self.secondary, t);
            frame.fill(
                &bar,
                Color {
                    a: if self.enabled { bar_alpha } else { bar_alpha * 0.45 },
                    ..col
                },
            );
        }

        // Compute band node points
        let mut pts = Vec::with_capacity(EQ_BANDS);
        for i in 0..EQ_BANDS {
            let x = pad_x + (i as f32 / (EQ_BANDS - 1) as f32) * inner_w;
            let db = if self.enabled {
                self.gains[i].clamp(-12.0, 12.0)
            } else {
                0.0
            };
            let norm = (db + 12.0) / 24.0;
            let y = (h - 14.0) - norm * (h - 28.0);
            pts.push(Point::new(x, y));
        }

        // Filled curve area to 0 dB center line
        let mid_y = h * 0.5;
        let area = Path::new(|b| {
            b.move_to(Point::new(pts[0].x, mid_y));
            b.line_to(pts[0]);
            for pair in pts.windows(2) {
                let cx = (pair[0].x + pair[1].x) * 0.5;
                b.bezier_curve_to(
                    Point::new(cx, pair[0].y),
                    Point::new(cx, pair[1].y),
                    pair[1],
                );
            }
            b.line_to(Point::new(pts[pts.len() - 1].x, mid_y));
            b.close();
        });
        let area_grad = gradient::Linear::new(Point::ORIGIN, Point::new(w, h))
            .add_stop(
                0.0,
                Color {
                    a: if self.enabled { 0.30 } else { 0.10 },
                    ..self.primary
                },
            )
            .add_stop(
                1.0,
                Color {
                    a: if self.enabled { 0.24 } else { 0.08 },
                    ..self.secondary
                },
            );
        frame.fill(&area, area_grad);

        let curve = Path::new(|b| {
            b.move_to(pts[0]);
            for pair in pts.windows(2) {
                let cx = (pair[0].x + pair[1].x) * 0.5;
                b.bezier_curve_to(
                    Point::new(cx, pair[0].y),
                    Point::new(cx, pair[1].y),
                    pair[1],
                );
            }
        });
        let stroke_col = if self.enabled {
            lerp_color(self.primary, self.secondary, 0.35)
        } else {
            Color::from_rgba8(255, 255, 255, 0.35)
        };
        frame.stroke(
            &curve,
            Stroke::default()
                .with_width(if self.enabled { 2.5 } else { 1.5 })
                .with_color(stroke_col),
        );

        for (i, pt) in pts.iter().enumerate() {
            let t = i as f32 / (EQ_BANDS - 1) as f32;
            let dot_col = if self.enabled {
                lerp_color(self.primary, self.secondary, t)
            } else {
                Color::from_rgba8(255, 255, 255, 0.35)
            };
            frame.fill(&Path::circle(*pt, 3.8), dot_col);
        }

        vec![frame.into_geometry()]
    }
}
