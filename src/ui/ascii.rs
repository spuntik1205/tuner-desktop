use iced::widget::image as iced_image;
use iced::Color;
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

const GLYPH_W: usize = 7;
const GLYPH_H: usize = 10;

const SHADE_RAMP: &[u8] = b" .':;-loxX%0";
const COVER_RAMP: &[u8] = b" .'`^,:;-~+=*oxcuvXCLQ0OZmwqpdbkhao%#MW&8@";

const ATLAS_CHARS: &[u8] = b" .,'`:;-_=+*~^/\\|()[]{}<>!i?loxcuvXCLQ0OZmwqpdbkhao#MW&8%B@$";

struct GlyphAtlas {
    bitmaps: Vec<[u8; GLYPH_W * GLYPH_H]>,
    map: [u8; 128],
}

static ATLAS: OnceLock<GlyphAtlas> = OnceLock::new();

fn atlas() -> &'static GlyphAtlas {
    ATLAS.get_or_init(build_atlas)
}

fn dist_seg(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let len2 = abx * abx + aby * aby;
    if len2 < 1e-6 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = (((px - ax) * abx + (py - ay) * aby) / len2).clamp(0.0, 1.0);
    let qx = ax + t * abx;
    let qy = ay + t * aby;
    ((px - qx).powi(2) + (py - qy).powi(2)).sqrt()
}

fn dist_oval(px: f32, py: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    let dx = (px - cx) / rx.max(1e-3);
    let dy = (py - cy) / ry.max(1e-3);
    let r = (dx * dx + dy * dy).sqrt();
    (r - 1.0).abs() * rx.min(ry)
}

fn dist_arc(
    px: f32,
    py: f32,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    a_start: f32,
    a_end: f32,
) -> f32 {
    let mut ang = (py - cy).atan2(px - cx);
    let s = a_start;
    let mut e = a_end;
    while e < s {
        e += TAU;
    }
    while ang < s {
        ang += TAU;
    }
    if ang <= e {
        return dist_oval(px, py, cx, cy, rx, ry);
    }
    let sx = cx + rx * s.cos();
    let sy = cy + ry * s.sin();
    let ex = cx + rx * e.cos();
    let ey = cy + ry * e.sin();
    let d1 = ((px - sx).powi(2) + (py - sy).powi(2)).sqrt();
    let d2 = ((px - ex).powi(2) + (py - ey).powi(2)).sqrt();
    d1.min(d2)
}

fn glyph_distance(ch: u8, u: f32, v: f32) -> f32 {
    match ch {
        b' ' => 10.0,
        b'.' => ((u - 0.50).powi(2) + (v - 0.80).powi(2)).sqrt() - 0.04,
        b',' => {
            let d = ((u - 0.52).powi(2) + (v - 0.77).powi(2)).sqrt() - 0.03;
            d.min(dist_seg(u, v, 0.54, 0.78, 0.40, 0.94))
        }
        b'\'' => dist_seg(u, v, 0.52, 0.14, 0.45, 0.34),
        b'`' => dist_seg(u, v, 0.42, 0.14, 0.56, 0.32),
        b':' => {
            let d1 = ((u - 0.50).powi(2) + (v - 0.36).powi(2)).sqrt() - 0.04;
            let d2 = ((u - 0.50).powi(2) + (v - 0.74).powi(2)).sqrt() - 0.04;
            d1.min(d2)
        }
        b';' => {
            let d1 = ((u - 0.50).powi(2) + (v - 0.36).powi(2)).sqrt() - 0.04;
            d1.min(dist_seg(u, v, 0.53, 0.74, 0.40, 0.92))
        }
        b'-' => dist_seg(u, v, 0.14, 0.52, 0.86, 0.52),
        b'_' => dist_seg(u, v, 0.08, 0.88, 0.92, 0.88),
        b'=' => dist_seg(u, v, 0.14, 0.41, 0.86, 0.41)
            .min(dist_seg(u, v, 0.14, 0.63, 0.86, 0.63)),
        b'+' => dist_seg(u, v, 0.16, 0.52, 0.84, 0.52)
            .min(dist_seg(u, v, 0.50, 0.25, 0.50, 0.79)),
        b'*' => dist_seg(u, v, 0.50, 0.20, 0.50, 0.68)
            .min(dist_seg(u, v, 0.22, 0.31, 0.78, 0.57))
            .min(dist_seg(u, v, 0.78, 0.31, 0.22, 0.57)),
        b'~' => {
            let target_y = 0.48 + 0.09 * ((u - 0.14) * PI / 0.36).sin();
            if (0.12..=0.88).contains(&u) {
                (v - target_y).abs()
            } else {
                dist_seg(u, v, 0.12, 0.48, 0.88, 0.48).max(0.18)
            }
        }
        b'^' => dist_seg(u, v, 0.20, 0.42, 0.50, 0.16)
            .min(dist_seg(u, v, 0.50, 0.16, 0.80, 0.42)),
        b'/' => dist_seg(u, v, 0.82, 0.14, 0.18, 0.86),
        b'\\' => dist_seg(u, v, 0.18, 0.14, 0.82, 0.86),
        b'|' => dist_seg(u, v, 0.50, 0.10, 0.50, 0.90),
        b'(' => dist_arc(u, v, 0.72, 0.50, 0.42, 0.40, PI * 0.62, PI * 1.38),
        b')' => dist_arc(u, v, 0.28, 0.50, 0.42, 0.40, -PI * 0.38, PI * 0.38),
        b'[' => dist_seg(u, v, 0.62, 0.14, 0.36, 0.14)
            .min(dist_seg(u, v, 0.36, 0.14, 0.36, 0.86))
            .min(dist_seg(u, v, 0.36, 0.86, 0.62, 0.86)),
        b']' => dist_seg(u, v, 0.38, 0.14, 0.64, 0.14)
            .min(dist_seg(u, v, 0.64, 0.14, 0.64, 0.86))
            .min(dist_seg(u, v, 0.64, 0.86, 0.38, 0.86)),
        b'<' => dist_seg(u, v, 0.78, 0.24, 0.22, 0.52)
            .min(dist_seg(u, v, 0.22, 0.52, 0.78, 0.80)),
        b'>' => dist_seg(u, v, 0.22, 0.24, 0.78, 0.52)
            .min(dist_seg(u, v, 0.78, 0.52, 0.22, 0.80)),
        b'!' => dist_seg(u, v, 0.50, 0.14, 0.50, 0.62)
            .min(((u - 0.50).powi(2) + (v - 0.81).powi(2)).sqrt() - 0.04),
        b'i' => dist_seg(u, v, 0.50, 0.40, 0.50, 0.84)
            .min(((u - 0.50).powi(2) + (v - 0.21).powi(2)).sqrt() - 0.04),
        b'?' => dist_arc(u, v, 0.48, 0.34, 0.26, 0.20, PI, TAU * 1.08)
            .min(dist_seg(u, v, 0.70, 0.42, 0.50, 0.64))
            .min(((u - 0.50).powi(2) + (v - 0.82).powi(2)).sqrt() - 0.04),
        b'l' => dist_seg(u, v, 0.50, 0.14, 0.50, 0.84)
            .min(dist_seg(u, v, 0.36, 0.16, 0.50, 0.14))
            .min(dist_seg(u, v, 0.36, 0.84, 0.64, 0.84)),
        b'o' => dist_oval(u, v, 0.50, 0.58, 0.28, 0.23),
        b'c' => dist_arc(u, v, 0.54, 0.58, 0.28, 0.23, PI * 0.24, PI * 1.76),
        b'u' => dist_seg(u, v, 0.26, 0.36, 0.26, 0.66)
            .min(dist_seg(u, v, 0.74, 0.36, 0.74, 0.81))
            .min(dist_arc(u, v, 0.50, 0.64, 0.24, 0.17, 0.0, PI)),
        b'v' => dist_seg(u, v, 0.22, 0.36, 0.50, 0.81)
            .min(dist_seg(u, v, 0.50, 0.81, 0.78, 0.36)),
        b'x' => dist_seg(u, v, 0.22, 0.35, 0.78, 0.82)
            .min(dist_seg(u, v, 0.78, 0.35, 0.22, 0.82)),
        b'X' => dist_seg(u, v, 0.18, 0.16, 0.82, 0.84)
            .min(dist_seg(u, v, 0.82, 0.16, 0.18, 0.84)),
        b'O' => dist_oval(u, v, 0.50, 0.50, 0.32, 0.33),
        b'0' => dist_oval(u, v, 0.50, 0.50, 0.29, 0.33)
            .min(dist_seg(u, v, 0.28, 0.74, 0.72, 0.26)),
        b'C' => dist_arc(u, v, 0.54, 0.50, 0.30, 0.32, PI * 0.25, PI * 1.75),
        b'L' => dist_seg(u, v, 0.24, 0.16, 0.24, 0.84)
            .min(dist_seg(u, v, 0.24, 0.84, 0.80, 0.84)),
        b'Q' => dist_oval(u, v, 0.50, 0.47, 0.30, 0.30)
            .min(dist_seg(u, v, 0.52, 0.62, 0.82, 0.88)),
        b'Z' => dist_seg(u, v, 0.18, 0.18, 0.82, 0.18)
            .min(dist_seg(u, v, 0.82, 0.18, 0.18, 0.83))
            .min(dist_seg(u, v, 0.18, 0.83, 0.82, 0.83)),
        b'm' => dist_seg(u, v, 0.16, 0.36, 0.16, 0.82)
            .min(dist_seg(u, v, 0.50, 0.38, 0.50, 0.82))
            .min(dist_seg(u, v, 0.84, 0.40, 0.84, 0.82))
            .min(dist_seg(u, v, 0.16, 0.40, 0.50, 0.36))
            .min(dist_seg(u, v, 0.50, 0.38, 0.84, 0.40)),
        b'w' => dist_seg(u, v, 0.14, 0.36, 0.32, 0.82)
            .min(dist_seg(u, v, 0.32, 0.82, 0.50, 0.44))
            .min(dist_seg(u, v, 0.50, 0.44, 0.68, 0.82))
            .min(dist_seg(u, v, 0.68, 0.82, 0.86, 0.36)),
        b'q' => dist_oval(u, v, 0.46, 0.55, 0.25, 0.21)
            .min(dist_seg(u, v, 0.72, 0.36, 0.72, 0.94)),
        b'p' => dist_oval(u, v, 0.54, 0.55, 0.25, 0.21)
            .min(dist_seg(u, v, 0.26, 0.36, 0.26, 0.94)),
        b'd' => dist_oval(u, v, 0.46, 0.61, 0.25, 0.21)
            .min(dist_seg(u, v, 0.74, 0.15, 0.74, 0.82)),
        b'b' => dist_oval(u, v, 0.54, 0.61, 0.25, 0.21)
            .min(dist_seg(u, v, 0.26, 0.15, 0.26, 0.82)),
        b'k' => dist_seg(u, v, 0.24, 0.15, 0.24, 0.84)
            .min(dist_seg(u, v, 0.76, 0.36, 0.26, 0.62))
            .min(dist_seg(u, v, 0.38, 0.56, 0.80, 0.84)),
        b'h' => dist_seg(u, v, 0.24, 0.15, 0.24, 0.84)
            .min(dist_arc(u, v, 0.50, 0.54, 0.26, 0.18, PI, TAU))
            .min(dist_seg(u, v, 0.76, 0.54, 0.76, 0.84)),
        b'a' => dist_oval(u, v, 0.48, 0.67, 0.24, 0.15)
            .min(dist_arc(u, v, 0.48, 0.46, 0.24, 0.14, PI * 1.1, TAU * 0.98))
            .min(dist_seg(u, v, 0.74, 0.46, 0.74, 0.83)),
        b'M' => dist_seg(u, v, 0.16, 0.84, 0.16, 0.16)
            .min(dist_seg(u, v, 0.16, 0.16, 0.50, 0.58))
            .min(dist_seg(u, v, 0.50, 0.58, 0.84, 0.16))
            .min(dist_seg(u, v, 0.84, 0.16, 0.84, 0.84)),
        b'W' => dist_seg(u, v, 0.14, 0.16, 0.32, 0.84)
            .min(dist_seg(u, v, 0.32, 0.84, 0.50, 0.42))
            .min(dist_seg(u, v, 0.50, 0.42, 0.68, 0.84))
            .min(dist_seg(u, v, 0.68, 0.84, 0.86, 0.16)),
        b'&' => dist_oval(u, v, 0.42, 0.31, 0.18, 0.14)
            .min(dist_oval(u, v, 0.44, 0.67, 0.26, 0.17))
            .min(dist_seg(u, v, 0.30, 0.38, 0.82, 0.84)),
        b'%' => dist_seg(u, v, 0.78, 0.18, 0.22, 0.82)
            .min(dist_oval(u, v, 0.28, 0.28, 0.13, 0.11))
            .min(dist_oval(u, v, 0.72, 0.72, 0.13, 0.11)),
        b'#' => dist_seg(u, v, 0.36, 0.16, 0.26, 0.84)
            .min(dist_seg(u, v, 0.72, 0.16, 0.62, 0.84))
            .min(dist_seg(u, v, 0.14, 0.38, 0.86, 0.38))
            .min(dist_seg(u, v, 0.12, 0.64, 0.84, 0.64)),
        b'B' => dist_seg(u, v, 0.24, 0.16, 0.24, 0.84)
            .min(dist_oval(u, v, 0.48, 0.33, 0.26, 0.16))
            .min(dist_oval(u, v, 0.50, 0.67, 0.28, 0.17)),
        b'8' => dist_oval(u, v, 0.50, 0.33, 0.25, 0.16)
            .min(dist_oval(u, v, 0.50, 0.68, 0.28, 0.17)),
        b'$' => dist_seg(u, v, 0.50, 0.10, 0.50, 0.90)
            .min(dist_arc(u, v, 0.52, 0.35, 0.24, 0.15, PI * 0.4, PI * 1.9))
            .min(dist_arc(u, v, 0.48, 0.65, 0.26, 0.15, -PI * 0.6, PI * 0.9)),
        b'@' => dist_oval(u, v, 0.50, 0.50, 0.36, 0.36)
            .min(dist_oval(u, v, 0.50, 0.52, 0.17, 0.16))
            .min(dist_seg(u, v, 0.68, 0.36, 0.68, 0.68)),
        _ => dist_oval(u, v, 0.50, 0.54, 0.25, 0.24),
    }
}

fn build_atlas() -> GlyphAtlas {
    let mut bitmaps = Vec::with_capacity(ATLAS_CHARS.len());
    let mut map = [0u8; 128];
    let stroke = 0.088;

    for (idx, &ch) in ATLAS_CHARS.iter().enumerate() {
        if (ch as usize) < 128 {
            map[ch as usize] = idx as u8;
        }
        let mut cell = [0u8; GLYPH_W * GLYPH_H];
        for py in 0..GLYPH_H {
            for px in 0..GLYPH_W {
                let mut cov_sum = 0.0f32;
                for sy in 0..3 {
                    for sx in 0..3 {
                        let u = (px as f32 + (sx as f32 + 0.5) / 3.0) / GLYPH_W as f32;
                        let v = (py as f32 + (sy as f32 + 0.5) / 3.0) / GLYPH_H as f32;
                        let d = glyph_distance(ch, u, v);
                        let alpha = ((stroke - d) / 0.055 + 0.5).clamp(0.0, 1.0);
                        cov_sum += alpha;
                    }
                }
                cell[py * GLYPH_W + px] = ((cov_sum / 9.0) * 255.0).round() as u8;
            }
        }
        bitmaps.push(cell);
    }
    GlyphAtlas { bitmaps, map }
}

#[inline]
fn glyph_mask(ch: u8) -> &'static [u8; GLYPH_W * GLYPH_H] {
    let a = atlas();
    let idx = if (ch as usize) < 128 {
        a.map[ch as usize] as usize
    } else {
        0
    };
    &a.bitmaps[idx]
}

#[inline]
fn blend_pixel(buf: &mut [u8], idx: usize, rgb: [u8; 3], alpha_cov: f32) {
    if alpha_cov <= 0.005 {
        return;
    }
    let a = alpha_cov.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    buf[idx] = (f32::from(buf[idx]) * inv + f32::from(rgb[0]) * a).min(255.0) as u8;
    buf[idx + 1] = (f32::from(buf[idx + 1]) * inv + f32::from(rgb[1]) * a).min(255.0) as u8;
    buf[idx + 2] = (f32::from(buf[idx + 2]) * inv + f32::from(rgb[2]) * a).min(255.0) as u8;
}

/// Converts album/track cover bytes into a high-resolution (44x32, 308x320) edge-aware colored ASCII texture.
pub fn cover_bytes_to_ascii_handle(bytes: &[u8]) -> Option<iced_image::Handle> {
    let img = image::load_from_memory(bytes).ok()?;
    let cols = 44usize;
    let rows = 31usize;
    let sampled = img.resize_exact(cols as u32, rows as u32, image::imageops::FilterType::Triangle);
    let rgb = sampled.to_rgb8();

    let out_w = cols * GLYPH_W;
    let out_h = rows * GLYPH_H;
    let mut lum_grid = vec![0.0f32; cols * rows];
    let mut min_lum = 1.0f32;
    let mut max_lum = 0.0f32;

    for gy in 0..rows {
        for gx in 0..cols {
            let p = rgb.get_pixel(gx as u32, gy as u32);
            let lum = (0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]))
                / 255.0;
            lum_grid[gy * cols + gx] = lum;
            min_lum = min_lum.min(lum);
            max_lum = max_lum.max(lum);
        }
    }
    let span_lum = (max_lum - min_lum).max(0.18);

    let mut buf = vec![0u8; out_w * out_h * 4];
    for px in buf.chunks_exact_mut(4) {
        px[0] = 6;
        px[1] = 6;
        px[2] = 9;
        px[3] = 255;
    }

    for gy in 0..rows {
        for gx in 0..cols {
            let p = rgb.get_pixel(gx as u32, gy as u32);
            let rf = f32::from(p[0]) / 255.0;
            let gf = f32::from(p[1]) / 255.0;
            let bf = f32::from(p[2]) / 255.0;

            let l_norm = ((lum_grid[gy * cols + gx] - min_lum) / span_lum).clamp(0.04, 1.0);
            let l_left = lum_grid[gy * cols + gx.saturating_sub(1)];
            let l_right = lum_grid[gy * cols + (gx + 1).min(cols - 1)];
            let l_up = lum_grid[gy.saturating_sub(1) * cols + gx];
            let l_down = lum_grid[(gy + 1).min(rows - 1) * cols + gx];
            let dx = (l_right - l_left) * 0.5;
            let dy = (l_down - l_up) * 0.5;
            let edge = (dx * dx + dy * dy).sqrt();

            let ch = if edge > 0.13 {
                let ang = dy.atan2(dx).abs();
                if ang < PI * 0.2 || ang > PI * 0.8 {
                    b'|'
                } else if (PI * 0.35..=PI * 0.65).contains(&ang) {
                    b'-'
                } else if dx * dy > 0.0 {
                    b'/'
                } else {
                    b'\\'
                }
            } else {
                let vis = l_norm.powf(0.76);
                let idx = ((vis * (COVER_RAMP.len() - 1) as f32).round() as usize)
                    .clamp(1, COVER_RAMP.len() - 1);
                COVER_RAMP[idx]
            };

            // Preserve natural hue while keeping dark cover regions readable on charcoal
            let max_c = rf.max(gf).max(bf).max(0.01);
            let lift = if max_c < 0.25 {
                0.28 / max_c
            } else if max_c < 0.55 {
                1.25
            } else {
                1.08
            };
            let cr = ((rf * lift) * 255.0).clamp(32.0, 255.0) as u8;
            let cg = ((gf * lift) * 255.0).clamp(28.0, 255.0) as u8;
            let cb = ((bf * lift) * 255.0).clamp(30.0, 255.0) as u8;

            let mask = glyph_mask(ch);
            for py in 0..GLYPH_H {
                for px in 0..GLYPH_W {
                    let cov = f32::from(mask[py * GLYPH_W + px]) / 255.0;
                    if cov > 0.01 {
                        let o = ((gy * GLYPH_H + py) * out_w + (gx * GLYPH_W + px)) * 4;
                        blend_pixel(&mut buf, o, [cr, cg, cb], cov * (0.45 + 0.55 * l_norm));
                    }
                }
            }
        }
    }

    Some(iced_image::Handle::from_rgba(out_w as u32, out_h as u32, buf))
}

/// Deterministic high-resolution colored ASCII fallback artwork while a cover loads or has no thumbnail.
pub fn fallback_ascii_handle(seed: &str, accent: Color) -> iced_image::Handle {
    let cols = 44usize;
    let rows = 31usize;
    let out_w = cols * GLYPH_W;
    let out_h = rows * GLYPH_H;

    let mut hash: u32 = 2166136261;
    for b in seed.bytes() {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(16777619);
    }

    let phase = (hash % 360) as f32 * 0.01745;
    let freq = 1.6 + ((hash >> 8) % 5) as f32 * 0.35;

    let mut buf = vec![0u8; out_w * out_h * 4];
    for px in buf.chunks_exact_mut(4) {
        px[0] = 6;
        px[1] = 6;
        px[2] = 9;
        px[3] = 255;
    }

    for gy in 0..rows {
        for gx in 0..cols {
            let nx = gx as f32 / cols as f32 * 2.0 - 1.0;
            let ny = gy as f32 / rows as f32 * 2.0 - 1.0;
            let r = (nx * nx + ny * ny).sqrt();
            let ang = ny.atan2(nx);
            let wave = 0.5 + 0.5 * (r * freq * 3.1 - phase + (ang * 3.0).sin() * 0.85).sin();
            let ring = (1.0 - (r - 0.62).abs() * 2.2).clamp(0.0, 1.0);
            let lum = (wave * 0.68 + ring * 0.45).clamp(0.08, 0.98);

            let idx = ((lum * (SHADE_RAMP.len() - 1) as f32).round() as usize)
                .clamp(1, SHADE_RAMP.len() - 1);
            let ch = SHADE_RAMP[idx];

            let mix = (lum * 0.88).clamp(0.22, 1.0);
            let cr = ((accent.r * mix + 0.14) * 255.0).clamp(42.0, 255.0) as u8;
            let cg = ((accent.g * mix + 0.08) * 255.0).clamp(24.0, 255.0) as u8;
            let cb = ((accent.b * mix + 0.10) * 255.0).clamp(28.0, 255.0) as u8;

            let mask = glyph_mask(ch);
            for py in 0..GLYPH_H {
                for px in 0..GLYPH_W {
                    let cov = f32::from(mask[py * GLYPH_W + px]) / 255.0;
                    if cov > 0.01 {
                        let o = ((gy * GLYPH_H + py) * out_w + (gx * GLYPH_W + px)) * 4;
                        blend_pixel(&mut buf, o, [cr, cg, cb], cov * lum);
                    }
                }
            }
        }
    }

    iced_image::Handle::from_rgba(out_w as u32, out_h as u32, buf)
}

#[derive(Clone, Copy)]
struct RoseCell {
    z: f32,
    nx: f32,
    ny: f32,
    nz: f32,
    r_frac: f32,
    t_norm: f32,
    theta: f32,
    hit: bool,
}

impl Default for RoseCell {
    fn default() -> Self {
        Self {
            z: f32::NEG_INFINITY,
            nx: 0.0,
            ny: 0.0,
            nz: 1.0,
            r_frac: 0.0,
            t_norm: 0.0,
            theta: 0.0,
            hit: false,
        }
    }
}

#[derive(Clone, Copy)]
struct RoseVertex {
    sx: f32,
    sy: f32,
    sz: f32,
    nx: f32,
    ny: f32,
    nz: f32,
    r_frac: f32,
    t_norm: f32,
    theta: f32,
}

#[inline]
fn eval_rose_point(r: f32, theta: f32, max_theta: f32, open_factor: f32) -> [f32; 3] {
    let t_norm = theta / max_theta;
    // Gentle 5-lobe petal silhouette without sharp jutting notches
    let petal_wave = 0.5 - 0.5 * (5.0 * theta).cos();
    let petal_cut = 1.0 - 0.14 * petal_wave;

    let phi = (PI * 0.42 * open_factor) * (-theta / (6.2 * PI)).exp();
    let y_cup = 1.32 * r * r * (1.22 * r - 1.0).powi(2) * phi.sin();

    let radial = petal_cut * (r.powf(0.88) * phi.sin() + y_cup * phi.cos());
    let up = petal_cut * (r.powf(0.76) * phi.cos() * 1.12 - y_cup * phi.sin()) + 0.12 * t_norm;

    [
        radial * theta.cos(),
        up - 0.48,
        radial * theta.sin(),
    ]
}

#[inline]
fn rotate_point(p: [f32; 3], cy: f32, sy: f32, cx: f32, sx: f32) -> [f32; 3] {
    let x1 = p[0] * cy + p[2] * sy;
    let z1 = -p[0] * sy + p[2] * cy;
    let y1 = p[1];

    let y2 = y1 * cx - z1 * sx;
    let z2 = y1 * sx + z1 * cx;
    [x1, y2, z2]
}

#[inline]
fn edge_fn(ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32) -> f32 {
    (bx - ax) * (py - ay) - (by - ay) * (px - ax)
}

#[allow(clippy::too_many_arguments)]
fn raster_rose_tri(
    grid: &mut [RoseCell],
    cols: usize,
    rows: usize,
    v0: RoseVertex,
    v1: RoseVertex,
    v2: RoseVertex,
) {
    let mut area = edge_fn(v0.sx, v0.sy, v1.sx, v1.sy, v2.sx, v2.sy);
    if area.abs() < 1e-5 {
        return;
    }
    let (a, b, c) = if area < 0.0 {
        area = -area;
        (v0, v2, v1)
    } else {
        (v0, v1, v2)
    };
    let inv_area = 1.0 / area;

    let min_x = (a.sx.min(b.sx).min(c.sx).floor() as isize).max(0) as usize;
    let max_x = (a.sx.max(b.sx).max(c.sx).ceil() as isize).min(cols as isize - 1) as usize;
    let min_y = (a.sy.min(b.sy).min(c.sy).floor() as isize).max(0) as usize;
    let max_y = (a.sy.max(b.sy).max(c.sy).ceil() as isize).min(rows as isize - 1) as usize;

    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let w0 = edge_fn(b.sx, b.sy, c.sx, c.sy, px, py);
            if w0 < -0.02 {
                continue;
            }
            let w1 = edge_fn(c.sx, c.sy, a.sx, a.sy, px, py);
            if w1 < -0.02 {
                continue;
            }
            let w2 = edge_fn(a.sx, a.sy, b.sx, b.sy, px, py);
            if w2 < -0.02 {
                continue;
            }

            let bw0 = w0 * inv_area;
            let bw1 = w1 * inv_area;
            let bw2 = w2 * inv_area;
            let z = bw0 * a.sz + bw1 * b.sz + bw2 * c.sz;

            let idx = y * cols + x;
            if z > grid[idx].z {
                let mut nx = bw0 * a.nx + bw1 * b.nx + bw2 * c.nx;
                let mut ny = bw0 * a.ny + bw1 * b.ny + bw2 * c.ny;
                let mut nz = bw0 * a.nz + bw1 * b.nz + bw2 * c.nz;
                let nlen = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-5);
                nx /= nlen;
                ny /= nlen;
                nz /= nlen;

                grid[idx] = RoseCell {
                    z,
                    nx,
                    ny,
                    nz,
                    r_frac: bw0 * a.r_frac + bw1 * b.r_frac + bw2 * c.r_frac,
                    t_norm: bw0 * a.t_norm + bw1 * b.t_norm + bw2 * c.t_norm,
                    theta: bw0 * a.theta + bw1 * b.theta + bw2 * c.theta,
                    hit: true,
                };
            }
        }
    }
}

/// Renders an animated high-resolution (84x40 chars, 588x400 RGBA) volumetric 3D Red ASCII Rose with bloom glow.
pub fn render_ascii_flower_handle(
    time_secs: f32,
    energy: f32,
    playing: bool,
) -> iced_image::Handle {
    let (w, h, rgba) = render_ascii_flower_rgba(time_secs, energy, playing);
    iced_image::Handle::from_rgba(w, h, rgba)
}

fn render_ascii_flower_rgba(time_secs: f32, energy: f32, playing: bool) -> (u32, u32, Vec<u8>) {
    let cols = 76usize;
    let rows = 42usize;
    let out_h = rows * GLYPH_H; // 420

    let nr = 24usize;
    let ntheta = 320usize;
    let max_theta = 11.4 * PI;

    let e = if playing { energy.clamp(0.0, 1.0) } else { 0.08 };
    let open_factor = (0.98 + 0.05 * (time_secs * 1.15).sin() + e * 0.14).clamp(0.90, 1.14);
    let yaw = time_secs * if playing { 0.44 } else { 0.22 };
    let pitch = 0.64 + 0.05 * (time_secs * 0.8).sin();
    let (sy, cy) = yaw.sin_cos();
    let (sx, cx) = pitch.sin_cos();

    // Keep full bottom petals & leaves comfortably inside the 76x42 frame at all rotation angles
    let scale_px = out_h as f32 * 0.355;
    let scale_x = scale_px / GLYPH_W as f32;
    let scale_y = scale_px / GLYPH_H as f32;
    let center_x = cols as f32 * 0.50;
    let center_y = rows as f32 * 0.48;

    let dr_eps = 0.025f32;
    let dt_eps = 0.025f32;

    let mut verts = Vec::with_capacity((nr + 1) * (ntheta + 1));
    for ir in 0..=nr {
        let r = ir as f32 / nr as f32;
        for it in 0..=ntheta {
            let theta = (it as f32 / ntheta as f32) * max_theta;
            let p0 = rotate_point(eval_rose_point(r, theta, max_theta, open_factor), cy, sy, cx, sx);
            let pr = rotate_point(
                eval_rose_point((r + dr_eps).min(1.0), theta, max_theta, open_factor),
                cy,
                sy,
                cx,
                sx,
            );
            let pt = rotate_point(
                eval_rose_point(r, theta + dt_eps, max_theta, open_factor),
                cy,
                sy,
                cx,
                sx,
            );

            let ux = pr[0] - p0[0];
            let uy = pr[1] - p0[1];
            let uz = pr[2] - p0[2];
            let vx = pt[0] - p0[0];
            let vy = pt[1] - p0[1];
            let vz = pt[2] - p0[2];

            let mut nx = uy * vz - uz * vy;
            let mut ny = uz * vx - ux * vz;
            let mut nz = ux * vy - uy * vx;
            if nz < 0.0 {
                nx = -nx;
                ny = -ny;
                nz = -nz;
            }
            let nlen = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-5);
            nx /= nlen;
            ny /= nlen;
            nz /= nlen;

            let persp = 1.0 / (1.0 - p0[2] * 0.16).max(0.55);
            verts.push(RoseVertex {
                sx: center_x + p0[0] * scale_x * persp,
                sy: center_y - p0[1] * scale_y * persp,
                sz: p0[2],
                nx,
                ny,
                nz,
                r_frac: r,
                t_norm: theta / max_theta,
                theta,
            });
        }
    }

    let mut grid = vec![RoseCell::default(); cols * rows];
    let stride = ntheta + 1;
    for ir in 0..nr {
        for it in 0..ntheta {
            let i00 = ir * stride + it;
            let i10 = (ir + 1) * stride + it;
            let i01 = ir * stride + it + 1;
            let i11 = (ir + 1) * stride + it + 1;
            raster_rose_tri(&mut grid, cols, rows, verts[i00], verts[i10], verts[i11]);
            raster_rose_tri(&mut grid, cols, rows, verts[i00], verts[i11], verts[i01]);
        }
    }

    // Prune isolated 1-cell protrusions so stray characters never dangle off the rose
    let hit_snapshot: Vec<bool> = grid.iter().map(|c| c.hit).collect();
    for y in 0..rows {
        for x in 0..cols {
            let idx = y * cols + x;
            if !hit_snapshot[idx] {
                continue;
            }
            let mut nbs = 0u8;
            for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                let nx = x as isize + dx;
                let ny = y as isize + dy;
                if nx >= 0
                    && ny >= 0
                    && nx < cols as isize
                    && ny < rows as isize
                    && hit_snapshot[ny as usize * cols + nx as usize]
                {
                    nbs += 1;
                }
            }
            if nbs < 2 {
                grid[idx].hit = false;
            }
        }
    }

    let mut cells: Vec<Option<DrawnCell>> = Vec::with_capacity(cols * rows);

    let lx = -0.38f32;
    let ly = 0.72f32;
    let lz = 0.58f32;

    for y in 0..rows {
        for x in 0..cols {
            let cell = grid[y * cols + x];
            if !cell.hit {
                cells.push(None);
                continue;
            }

            // Detect outer silhouette and overlapping petal folds
            let mut is_outer = false;
            let mut fold_strength = 0.0f32;
            let mut gx = 0.0f32;
            let mut gy = 0.0f32;
            for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                let nx = x as isize + dx;
                let ny = y as isize + dy;
                if nx < 0 || ny < 0 || nx >= cols as isize || ny >= rows as isize {
                    is_outer = true;
                    gx -= dx as f32;
                    gy -= dy as f32;
                } else {
                    let nb = grid[ny as usize * cols + nx as usize];
                    if !nb.hit {
                        is_outer = true;
                        gx -= dx as f32;
                        gy -= dy as f32;
                    } else {
                        let dz = cell.z - nb.z;
                        let dt = (cell.theta - nb.theta).abs();
                        // Outline only genuine petal-to-petal overlap lips, not smooth petal slopes
                        if dt > 1.75 && dz > 0.035 {
                            fold_strength = fold_strength.max((dz * 5.0).clamp(0.50, 1.0));
                            gx -= dx as f32;
                            gy -= dy as f32;
                        }
                    }
                }
            }

            let diff = (cell.nx * lx + cell.ny * ly + cell.nz * lz).max(0.0);
            let fresnel = (1.0 - cell.nz.abs()).powf(1.8);
            let ao = (0.34 + 0.66 * cell.r_frac).clamp(0.30, 1.0);
            let dither = ((x as f32 * 1.73 + y as f32 * 2.41).sin() * 0.032)
                + ((cell.theta * 3.1 + cell.r_frac * 9.0).cos() * 0.022);
            let lum = (0.20 * ao
                + 0.56 * diff * (0.42 + 0.58 * cell.r_frac)
                + 0.32 * fresnel
                + dither
                + if is_outer { 0.48 } else { fold_strength * 0.22 })
            .clamp(0.22, 1.0);

            // Edge directional contour character or satin interior ASCII ramp
            let is_edge = is_outer || fold_strength > 0.64;
            let ch = if is_edge {
                let g_len = (gx * gx + gy * gy).sqrt();
                if g_len > 0.1 {
                    let ang = gy.atan2(gx);
                    let abs_a = ang.abs();
                    if abs_a < PI * 0.22 || abs_a > PI * 0.78 {
                        b'|'
                    } else if (PI * 0.34..=PI * 0.66).contains(&abs_a) {
                        if gy < 0.0 { b'_' } else { b'-' }
                    } else if gx * gy > 0.0 {
                        b'/'
                    } else {
                        b'\\'
                    }
                } else if y < rows / 2 {
                    b'-'
                } else {
                    b'_'
                }
            } else {
                let idx = ((lum * (SHADE_RAMP.len() - 1) as f32).round() as usize)
                    .clamp(1, SHADE_RAMP.len() - 1);
                SHADE_RAMP[idx]
            };

            // Scarlet/crimson rose interior -> luminous pink/white outer contour + subtle center flecks
            let is_gold_speck = cell.t_norm > 0.80
                && cell.r_frac > 0.55
                && ((x * 5 + y * 9 + (time_secs * 2.0) as usize) % 4 == 0);
            let gold_core = if is_gold_speck && !is_outer { 0.88 } else { 0.0 };

            let (mut r_c, mut g_c, mut b_c) = if is_outer {
                (255.0, 246.0, 250.0)
            } else if fold_strength > 0.52 {
                (255.0, 224.0, 236.0)
            } else if lum < 0.44 {
                let k = lum / 0.44;
                (
                    112.0 + 126.0 * k,
                    12.0 + 28.0 * k,
                    30.0 + 44.0 * k,
                )
            } else if lum < 0.78 {
                let k = (lum - 0.44) / 0.34;
                (
                    238.0 + 17.0 * k,
                    40.0 + 96.0 * k,
                    74.0 + 82.0 * k,
                )
            } else {
                let k = (lum - 0.78) / 0.22;
                (
                    255.0,
                    148.0 + 92.0 * k,
                    168.0 + 78.0 * k,
                )
            };

            if gold_core > 0.01 {
                r_c = r_c * (1.0 - gold_core) + 255.0 * gold_core;
                g_c = g_c * (1.0 - gold_core) + 218.0 * gold_core;
                b_c = b_c * (1.0 - gold_core) + 74.0 * gold_core;
            }

            let rgb = [
                r_c.clamp(0.0, 255.0) as u8,
                g_c.clamp(0.0, 255.0) as u8,
                b_c.clamp(0.0, 255.0) as u8,
            ];

            let glow_str = if is_outer {
                1.65 + e * 0.30
            } else if fold_strength > 0.52 {
                1.15 + e * 0.24
            } else {
                ((lum - 0.26).max(0.0) * 0.85 + e * 0.18).clamp(0.0, 1.0)
            };

            cells.push(Some(DrawnCell { ch, rgb, glow_str }));
        }
    }

    composite_glow_cells(cols, rows, 4, 1.0, &cells)
}

#[derive(Clone)]
struct DrawnCell {
    ch: u8,
    rgb: [u8; 3],
    glow_str: f32,
}

fn composite_glow_cells(
    cols: usize,
    rows: usize,
    glow_div: usize,
    stroke_scale: f32,
    cells: &[Option<DrawnCell>],
) -> (u32, u32, Vec<u8>) {
    let out_w = cols * GLYPH_W;
    let out_h = rows * GLYPH_H;
    let div = glow_div.max(1);
    let bw = (out_w / div).max(4);
    let bh = (out_h / div).max(4);

    let mut glow_r = vec![0.0f32; bw * bh];
    let mut glow_g = vec![0.0f32; bw * bh];
    let mut glow_b = vec![0.0f32; bw * bh];
    let mut glow_a = vec![0.0f32; bw * bh];

    for y in 0..rows {
        for x in 0..cols {
            let Some(cell) = &cells[y * cols + x] else {
                continue;
            };
            if cell.glow_str > 0.02 {
                // Fill full glyph footprint so edges emit a continuous halo
                let bx0 = (x * GLYPH_W) / div;
                let bx1 = ((x * GLYPH_W + GLYPH_W - 1) / div).min(bw - 1);
                let by0 = (y * GLYPH_H) / div;
                let by1 = ((y * GLYPH_H + GLYPH_H - 1) / div).min(bh - 1);
                let area = ((bx1 - bx0 + 1) * (by1 - by0 + 1)) as f32;
                let w_each = cell.glow_str / area.sqrt();
                for by in by0..=by1 {
                    for bx in bx0..=bx1 {
                        let bi = by * bw + bx;
                        glow_r[bi] += f32::from(cell.rgb[0]) * w_each;
                        glow_g[bi] += f32::from(cell.rgb[1]) * w_each;
                        glow_b[bi] += f32::from(cell.rgb[2]) * w_each;
                        glow_a[bi] += w_each;
                    }
                }
            }
        }
    }

    // Dual-radius bloom: tight bright aura + soft wide glow
    blur_channel(&mut glow_r, bw, bh);
    blur_channel(&mut glow_g, bw, bh);
    blur_channel(&mut glow_b, bw, bh);
    blur_channel(&mut glow_a, bw, bh);

    let tight_a = glow_a.clone();
    let tight_r = glow_r.clone();
    let tight_g = glow_g.clone();
    let tight_b = glow_b.clone();

    blur_channel(&mut glow_r, bw, bh);
    blur_channel(&mut glow_g, bw, bh);
    blur_channel(&mut glow_b, bw, bh);
    blur_channel(&mut glow_a, bw, bh);
    blur_channel(&mut glow_r, bw, bh);
    blur_channel(&mut glow_g, bw, bh);
    blur_channel(&mut glow_b, bw, bh);
    blur_channel(&mut glow_a, bw, bh);

    let mut out = vec![0u8; out_w * out_h * 4];
    let div_f = div as f32;

    // Write transparent dual-pass glow halo layer first
    for py in 0..out_h {
        let fy = (py as f32 + 0.5) / div_f - 0.5;
        let y0 = fy.floor().clamp(0.0, (bh - 1) as f32) as usize;
        let y1 = (y0 + 1).min(bh - 1);
        let ty = (fy - y0 as f32).clamp(0.0, 1.0);
        for px in 0..out_w {
            let fx = (px as f32 + 0.5) / div_f - 0.5;
            let x0 = fx.floor().clamp(0.0, (bw - 1) as f32) as usize;
            let x1 = (x0 + 1).min(bw - 1);
            let tx = (fx - x0 as f32).clamp(0.0, 1.0);

            let wa = bilerp(&glow_a, bw, x0, y0, x1, y1, tx, ty);
            let ta = bilerp(&tight_a, bw, x0, y0, x1, y1, tx, ty);
            let a_sum = ta * 0.72 + wa * 0.62;
            if a_sum <= 0.008 {
                continue;
            }
            let denom = (ta + wa).max(0.001);
            let r = (bilerp(&tight_r, bw, x0, y0, x1, y1, tx, ty)
                + bilerp(&glow_r, bw, x0, y0, x1, y1, tx, ty))
                / denom;
            let g = (bilerp(&tight_g, bw, x0, y0, x1, y1, tx, ty)
                + bilerp(&glow_g, bw, x0, y0, x1, y1, tx, ty))
                / denom;
            let b = (bilerp(&tight_b, bw, x0, y0, x1, y1, tx, ty)
                + bilerp(&glow_b, bw, x0, y0, x1, y1, tx, ty))
                / denom;

            let ga = a_sum.clamp(0.0, 0.90);
            let o = (py * out_w + px) * 4;
            out[o] = r.clamp(0.0, 255.0) as u8;
            out[o + 1] = g.clamp(0.0, 255.0) as u8;
            out[o + 2] = b.clamp(0.0, 255.0) as u8;
            out[o + 3] = (ga * 255.0) as u8;
        }
    }

    // Stamp crisp antialiased opaque ASCII glyphs onto straight-alpha RGBA
    for gy in 0..rows {
        for gx in 0..cols {
            let Some(cell) = &cells[gy * cols + gx] else {
                continue;
            };
            let mask = glyph_mask(cell.ch);
            let boost = stroke_scale * if cell.glow_str > 1.0 { 1.28 } else { 1.0 };
            for py in 0..GLYPH_H {
                for px in 0..GLYPH_W {
                    let cov = ((f32::from(mask[py * GLYPH_W + px]) / 255.0) * boost).min(1.0);
                    if cov <= 0.01 {
                        continue;
                    }
                    let o = ((gy * GLYPH_H + py) * out_w + (gx * GLYPH_W + px)) * 4;
                    let bg_a = f32::from(out[o + 3]) / 255.0;
                    let out_a = cov + bg_a * (1.0 - cov);
                    if out_a > 0.001 {
                        let inv_a = 1.0 / out_a;
                        for ch_i in 0..3 {
                            let fg = f32::from(cell.rgb[ch_i]);
                            let bg = f32::from(out[o + ch_i]);
                            out[o + ch_i] = ((fg * cov + bg * bg_a * (1.0 - cov)) * inv_a)
                                .clamp(0.0, 255.0) as u8;
                        }
                        out[o + 3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }

    (out_w as u32, out_h as u32, out)
}

#[inline]
fn bilerp(arr: &[f32], w: usize, x0: usize, y0: usize, x1: usize, y1: usize, tx: f32, ty: f32) -> f32 {
    let v00 = arr[y0 * w + x0];
    let v10 = arr[y0 * w + x1];
    let v01 = arr[y1 * w + x0];
    let v11 = arr[y1 * w + x1];
    let a = v00 + (v10 - v00) * tx;
    let b = v01 + (v11 - v01) * tx;
    a + (b - a) * ty
}

fn blur_channel(buf: &mut [f32], w: usize, h: usize) {
    let mut tmp = vec![0.0f32; buf.len()];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let xm2 = x.saturating_sub(2);
            let xm1 = x.saturating_sub(1);
            let xp1 = (x + 1).min(w - 1);
            let xp2 = (x + 2).min(w - 1);
            tmp[row + x] = (buf[row + xm2]
                + buf[row + xm1] * 4.0
                + buf[row + x] * 6.0
                + buf[row + xp1] * 4.0
                + buf[row + xp2])
                / 16.0;
        }
    }
    for y in 0..h {
        let ym2 = y.saturating_sub(2) * w;
        let ym1 = y.saturating_sub(1) * w;
        let y0 = y * w;
        let yp1 = (y + 1).min(h - 1) * w;
        let yp2 = (y + 2).min(h - 1) * w;
        for x in 0..w {
            buf[y0 + x] = (tmp[ym2 + x]
                + tmp[ym1 + x] * 4.0
                + tmp[y0 + x] * 6.0
                + tmp[yp1 + x] * 4.0
                + tmp[yp2 + x])
                / 16.0;
        }
    }
}

#[cfg(test)]
const LOGO_BANNER_GRID: [&str; 13] = [
    "                 ",
    "       /^\\       ",
    "       |%|       ",
    "    /\\ |#| /\\    ",
    "    |+ |#| +|    ",
    " /\\ |# |*| #| /\\ ",
    " |+ |% *#* %| +| ",
    " \\/ |# |*| #| \\/ ",
    "    |+ |#| +|    ",
    "    \\/ |#| \\/    ",
    "       |%|       ",
    "       \\_/       ",
    "                 ",
];

#[cfg(test)]
const LOGO_RAIL_GRID: [&str; 11] = [
    "             ",
    "      ^      ",
    "      |      ",
    "    : # :    ",
    "  : | % | :  ",
    "  | # * # |  ",
    "  : | % | :  ",
    "    : # :    ",
    "      |      ",
    "      v      ",
    "             ",
];

#[cfg(test)]
fn render_ascii_logo_rgba(accent: Color, large: bool) -> (u32, u32, Vec<u8>) {
    let rows_str: &[&str] = if large { &LOGO_BANNER_GRID } else { &LOGO_RAIL_GRID };
    let rows = rows_str.len();
    let cols = rows_str[0].len();
    let cx = (cols as f32 - 1.0) * 0.5;
    let cy = (rows as f32 - 1.0) * 0.5;
    let max_d = (cx * cx + cy * cy).sqrt().max(1.0);

    let ar = (accent.r * 255.0).clamp(0.0, 255.0);
    let ag = (accent.g * 255.0).clamp(0.0, 255.0);
    let ab = (accent.b * 255.0).clamp(0.0, 255.0);

    let mut cells: Vec<Option<DrawnCell>> = Vec::with_capacity(cols * rows);
    for (y, line) in rows_str.iter().enumerate() {
        for (x, ch) in line.bytes().enumerate() {
            if ch == b' ' {
                cells.push(None);
                continue;
            }

            let dx = (x as f32 - cx) / cx.max(1.0);
            let dy = (y as f32 - cy) / cy.max(1.0);
            let norm_d = ((dx * dx + dy * dy).sqrt() / max_d * max_d.min(1.3)).clamp(0.0, 1.0);
            let radial = (1.0 - norm_d).clamp(0.0, 1.0);

            let is_tip_or_cap = matches!(ch, b'/' | b'\\' | b'^' | b'_' | b'v' | b'.' | b':');
            let is_core = ch == b'*' || (ch == b'#' && dx.abs() < 0.22 && dy.abs() < 0.22);

            let (rgb, glow_str) = if is_core {
                // Incandescent white-rose waveform center
                (
                    [
                        (ar * 0.22 + 255.0 * 0.78).clamp(0.0, 255.0) as u8,
                        (ag * 0.22 + 238.0 * 0.78).clamp(0.0, 255.0) as u8,
                        (ab * 0.22 + 244.0 * 0.78).clamp(0.0, 255.0) as u8,
                    ],
                    1.38,
                )
            } else if is_tip_or_cap {
                // Bright pearl-white bevels & waveform tips like the rose contour
                let white_mix = if matches!(ch, b'/' | b'\\' | b'^' | b'_' | b'v') {
                    0.82
                } else {
                    0.55
                };
                (
                    [
                        (ar * (1.0 - white_mix) + 255.0 * white_mix).clamp(0.0, 255.0) as u8,
                        (ag * (1.0 - white_mix) + 242.0 * white_mix).clamp(0.0, 255.0) as u8,
                        (ab * (1.0 - white_mix) + 248.0 * white_mix).clamp(0.0, 255.0) as u8,
                    ],
                    1.25,
                )
            } else {
                // Saturated accent shoulders brightening cleanly toward the center bar
                let lift = 0.28 + radial * 0.44;
                (
                    [
                        (ar + (255.0 - ar) * lift * 0.65).clamp(0.0, 255.0) as u8,
                        (ag + (235.0 - ag) * lift * 0.40).clamp(0.0, 255.0) as u8,
                        (ab + (242.0 - ab) * lift * 0.48).clamp(0.0, 255.0) as u8,
                    ],
                    0.75 + radial * 0.45,
                )
            };

            cells.push(Some(DrawnCell { ch, rgb, glow_str }));
        }
    }

    let stroke_scale = if large { 1.15 } else { 1.38 };
    composite_glow_cells(cols, rows, 2, stroke_scale, &cells)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_ascii_rose_non_empty_with_bloom() {
        let (w, h, rgba) = render_ascii_flower_rgba(0.6, 0.35, true);
        assert_eq!(w, 532);
        assert_eq!(h, 420);
        assert_eq!(rgba.len(), (w * h * 4) as usize);

        let lit_pixels = rgba.chunks_exact(4).filter(|p| p[3] > 180).count();
        assert!(lit_pixels > 4000, "expected detailed rose glyphs, got {lit_pixels}");

        // Verify bottom petals/leaves never clip past the 76x42 canvas across full rotation
        for step in 0..8 {
            let t = step as f32 * 1.8;
            let (_, fh, frgba) = render_ascii_flower_rgba(t, 0.85, true);
            let row_stride = 532 * 4;
            let bottom_row_opaque = frgba[(fh as usize - 1) * row_stride..]
                .chunks_exact(4)
                .filter(|p| p[3] > 200)
                .count();
            assert_eq!(bottom_row_opaque, 0, "bottom petals clipped at t={t}");
        }

        let red_crimson = Color::from_rgb8(255, 59, 78);
        let (bw, bh, brgba) = render_ascii_logo_rgba(red_crimson, true);
        assert_eq!(bw, 17 * GLYPH_W as u32);
        assert_eq!(bh, 13 * GLYPH_H as u32);
        assert!(brgba.chunks_exact(4).filter(|p| p[3] > 160).count() > 250);

        let (rw, rh, rrgba) = render_ascii_logo_rgba(red_crimson, false);
        assert_eq!(rw, 13 * GLYPH_W as u32);
        assert_eq!(rh, 11 * GLYPH_H as u32);
        assert!(rrgba.chunks_exact(4).filter(|p| p[3] > 160).count() > 140);

        if let Ok(dir) = std::env::var("TUNER_PREVIEW_DIR") {
            let composite_preview = |pw: u32, ph: u32, src: &[u8], name: &str| {
                let mut bg = vec![0u8; src.len()];
                for (dst, s) in bg.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                    let a = f32::from(s[3]) / 255.0;
                    dst[0] = (f32::from(s[0]) * a + 10.0 * (1.0 - a)) as u8;
                    dst[1] = (f32::from(s[1]) * a + 10.0 * (1.0 - a)) as u8;
                    dst[2] = (f32::from(s[2]) * a + 12.0 * (1.0 - a)) as u8;
                    dst[3] = 255;
                }
                if let Some(img) = image::RgbaImage::from_raw(pw, ph, bg) {
                    let _ = img.save(std::path::Path::new(&dir).join(name));
                }
            };

            composite_preview(w, h, &rgba, "rose_preview.png");
            composite_preview(bw, bh, &brgba, "logo_banner_preview.png");
            composite_preview(rw, rh, &rrgba, "logo_rail_preview.png");

            // Generate a synthetic album artwork buffer and verify its colored ASCII conversion
            let mut synth = image::RgbaImage::new(128, 128);
            for (py, row_px) in (0..128u32).map(|y| (y, 0..128u32)) {
                for px in row_px {
                    let dx = px as f32 - 64.0;
                    let dy = py as f32 - 64.0;
                    let d = (dx * dx + dy * dy).sqrt();
                    let p = if d < 36.0 {
                        image::Rgba([245, 72, 108, 255])
                    } else if d < 42.0 {
                        image::Rgba([255, 224, 232, 255])
                    } else {
                        image::Rgba([
                            ((px * 2) % 160) as u8,
                            ((py * 2) % 90) as u8,
                            110,
                            255,
                        ])
                    };
                    synth.put_pixel(px, py, p);
                }
            }
            let mut encoded = Vec::new();
            let _ = synth.write_to(
                &mut std::io::Cursor::new(&mut encoded),
                image::ImageFormat::Png,
            );
            if let Some(iced_image::Handle::Rgba { width, height, pixels, .. }) =
                cover_bytes_to_ascii_handle(&encoded)
            {
                assert_eq!(width, 44 * GLYPH_W as u32);
                assert_eq!(height, 31 * GLYPH_H as u32);
                if let Some(cov_img) = image::RgbaImage::from_raw(width, height, pixels.to_vec()) {
                    let _ = cov_img.save(std::path::Path::new(&dir).join("cover_preview.png"));
                }
            }
        }
    }
}
