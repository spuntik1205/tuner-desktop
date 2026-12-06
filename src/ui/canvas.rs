use crate::audio::SPECTRUM_BANDS;
use iced::mouse;
use iced::widget::canvas::{self, gradient, Frame, Geometry, Path};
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
