//! Deterministic scenes. No filesystem, process or application secrets enter this module.
use crate::store::Appearance;
use ratatui::{buffer::Buffer, layout::Rect, style::Color};
pub const IDS: [&str; 8] = [
    "sakura",
    "momiji",
    "yuki",
    "bamboo",
    "moonlight",
    "shrine",
    "mountains",
    "lanterns",
];
pub const NAMES: [&str; 8] = [
    "Cherry dusk",
    "Copper maple",
    "Snow on silver",
    "Jade grove",
    "Crescent hush",
    "Lantern path",
    "Indigo ridges",
    "River lights",
];
pub(crate) fn matching_themes(query: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
    let query = query.to_lowercase();
    IDS.into_iter().zip(NAMES).filter(move |(id, name)| {
        query.is_empty() || format!("{id} {name}").to_lowercase().contains(&query)
    })
}
pub fn next(current: &str, delta: isize, query: &str) -> String {
    let matches: Vec<_> = matching_themes(query).map(|(id, _)| id).collect();
    if matches.is_empty() {
        return current.into();
    }
    let index = match matches.iter().position(|&id| id == current) {
        Some(index) => (index as isize + delta).rem_euclid(matches.len() as isize) as usize,
        None if delta < 0 => matches.len() - 1,
        None => 0,
    };
    matches[index].into()
}
#[derive(Clone, Copy)]
pub struct Signals {
    pub sleep_response: bool,
    pub growth: f64,
    pub all_sleeping: bool,
    pub celebration: f64,
}
impl Default for Signals {
    fn default() -> Self {
        Self {
            sleep_response: false,
            growth: 1.0,
            all_sleeping: false,
            celebration: 0.0,
        }
    }
}
pub trait Scene {
    fn draw(&self, area: Rect, time: f64, seed: u64, signals: Signals, buffer: &mut Buffer);
}
pub struct ThemeScene<'a>(pub &'a Appearance);
struct Canvas {
    w: usize,
    h: usize,
    pixels: Vec<Option<Color>>,
}
impl Canvas {
    fn new(w: u16, h: u16) -> Self {
        let w = w.saturating_sub(1) as usize * 2;
        let h = h as usize * 4;
        Self {
            w,
            h,
            pixels: vec![None; w * h],
        }
    }
    fn dot(&mut self, x: f64, y: f64, color: Color) {
        let x = x.round() as isize;
        let y = y.round() as isize;
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.pixels[y as usize * self.w + x as usize] = Some(color);
        }
    }
    fn line(&mut self, x: f64, y: f64, ex: f64, ey: f64, color: Color) {
        let n = ((ex - x).abs().max((ey - y).abs()) * 1.5).ceil() as usize;
        for i in 0..=n {
            let k = i as f64 / n.max(1) as f64;
            self.dot(x + (ex - x) * k, y + (ey - y) * k, color);
        }
    }
    fn ellipse(&mut self, x: f64, y: f64, rx: f64, ry: f64, color: Color) {
        for i in 0..100 {
            let a = i as f64 * std::f64::consts::TAU / 100.0;
            self.dot(x + rx * a.cos(), y + ry * a.sin(), color);
        }
    }
    fn paint(&self, area: Rect, ascii: bool, growth: f64, no_color: bool, buffer: &mut Buffer) {
        let map = [[0, 3], [1, 4], [2, 5], [6, 7]];
        for cy in 0..area.height as usize {
            for cx in 0..area.width.saturating_sub(1) as usize {
                let mut bits = 0u32;
                let mut color = Color::Reset;
                let mut brightest = 0u16;
                for (dy, row) in map.iter().enumerate() {
                    for (dx, bit) in row.iter().enumerate() {
                        let y = cy * 4 + dy;
                        let x = cx * 2 + dx;
                        if (y as f64) < (1.0 - growth.clamp(0.0, 1.0)) * self.h as f64 {
                            continue;
                        }
                        if let Some(c) = self.pixels[y * self.w + x] {
                            bits |= 1 << bit;
                            let light = match c {
                                Color::Rgb(r, g, b) => r as u16 + g as u16 + b as u16,
                                _ => 255,
                            };
                            if light >= brightest {
                                brightest = light;
                                color = c;
                            }
                        }
                    }
                }
                if bits != 0 {
                    let glyph = if ascii {
                        [' ', '.', ':', '-', '=', '+', '*', '#', '@'][bits.count_ones() as usize]
                    } else {
                        char::from_u32(0x2800 + bits).unwrap_or('.')
                    };
                    let cell = &mut buffer[(area.x + cx as u16, area.y + cy as u16)];
                    cell.set_char(glyph)
                        .set_fg(if no_color { Color::Reset } else { color });
                }
            }
        }
    }
}
impl Scene for ThemeScene<'_> {
    fn draw(&self, area: Rect, time: f64, seed: u64, signals: Signals, buffer: &mut Buffer) {
        if area.width < 3 || area.height < 3 {
            return;
        }
        let a = self.0;
        let t = if a.motion == "full" { time } else { 0.0 };
        let mut c = Canvas::new(area.width, area.height);
        let w = c.w as f64;
        let h = c.h as f64;
        let resting = signals.all_sleeping || (signals.celebration > 0.0 && signals.sleep_response);
        let (bark, accent) = match a.theme.as_str() {
            "momiji" => (Color::Rgb(140, 95, 71), Color::Rgb(234, 154, 76)),
            "yuki" => (Color::Rgb(132, 162, 184), Color::Rgb(227, 242, 250)),
            "bamboo" => (Color::Rgb(83, 132, 105), Color::Rgb(166, 205, 150)),
            "moonlight" => (Color::Rgb(146, 149, 168), Color::Rgb(223, 224, 232)),
            "shrine" => (Color::Rgb(174, 72, 59), Color::Rgb(237, 185, 129)),
            "mountains" => (Color::Rgb(83, 91, 140), Color::Rgb(163, 176, 216)),
            "lanterns" => (Color::Rgb(121, 92, 91), Color::Rgb(244, 187, 112)),
            _ => (Color::Rgb(152, 123, 120), Color::Rgb(242, 181, 200)),
        };
        match a.theme.as_str() {
            "bamboo" => {
                for i in 0..7 {
                    let x = w * (0.14 + i as f64 * 0.105);
                    let top = h * (0.12 + (i % 3) as f64 * 0.06);
                    let sway = (t * 0.4 + i as f64).sin() * 1.2;
                    for j in 0..7 {
                        let y = h * 0.9 - (h * 0.9 - top) * j as f64 / 7.0;
                        let next = y - (h * 0.9 - top) / 7.0;
                        c.line(x, y, x + sway, next, bark);
                        c.line(x - 1.0, y, x + 2.0, y, accent);
                        for side in [-1.0, 1.0] {
                            c.line(
                                x,
                                y,
                                x + side * w * if resting { 0.035 } else { 0.07 } + sway,
                                y - h * 0.05,
                                accent,
                            );
                        }
                    }
                }
            }
            "shrine" => {
                let left = w * 0.24;
                let right = w * 0.76;
                for x in [left, right] {
                    for d in 0..3 {
                        c.line(x + d as f64, h * 0.3, x + d as f64, h * 0.83, bark);
                    }
                }
                for y in [0.27, 0.32, 0.42] {
                    c.line(w * 0.16, h * y, w * 0.85, h * y, bark);
                }
                c.line(w * 0.16, h * 0.27, w * 0.11, h * 0.23, bark);
                c.line(w * 0.85, h * 0.27, w * 0.9, h * 0.23, bark);
                for i in 0..6 {
                    let y = h * (0.72 + i as f64 * 0.045);
                    let size = 2.0 + i as f64 * 1.3;
                    c.line(w * 0.5 - size, y, w * 0.5 + size, y, accent);
                }
                for x in [w * 0.15, w * 0.88] {
                    c.line(x, h * 0.67, x, h * 0.83, bark);
                    c.ellipse(
                        x,
                        h * 0.61,
                        w * 0.035,
                        h * 0.06,
                        if resting { bark } else { accent },
                    );
                }
            }
            "mountains" => {
                for layer in 0..4 {
                    let base = h * (0.36 + layer as f64 * 0.15);
                    let shift = (t * 0.08 + layer as f64).sin() * layer as f64;
                    for x in 0..c.w {
                        let xf = x as f64;
                        let y = base
                            - ((xf / w * 5.0 + layer as f64).sin().abs()
                                * h
                                * (0.2 - layer as f64 * 0.02));
                        c.dot(xf + shift, y, if layer % 2 == 0 { bark } else { accent });
                        if layer == 3 {
                            c.dot(xf, y + 2.0, bark);
                        }
                    }
                }
                c.ellipse(w * 0.74, h * 0.16, w * 0.055, h * 0.07, accent);
                if resting {
                    for x in 0..c.w {
                        let xf = x as f64;
                        c.dot(xf, h * 0.77 + (xf * 0.08 + t * 0.2).sin() * 2.0, accent);
                    }
                }
            }
            "lanterns" => {
                for i in 0..7 {
                    let phase = i as f64;
                    let x = w * (0.12 + i as f64 * 0.125) + (t * 0.3 + phase).sin() * 1.4;
                    let response = if i == 3 && signals.celebration > 0.0 {
                        signals.celebration * h * if signals.sleep_response { 0.04 } else { -0.04 }
                    } else {
                        0.0
                    };
                    let y = h * (0.22 + (i % 3) as f64 * 0.16)
                        + (t * 0.25 + phase).sin() * 2.0
                        + response;
                    c.ellipse(x, y, w * 0.028, h * 0.065, accent);
                    c.line(x, y + h * 0.065, x, y + h * 0.1, bark);
                    c.line(
                        x - w * 0.023,
                        y - h * 0.05,
                        x + w * 0.023,
                        y - h * 0.05,
                        bark,
                    );
                    for j in 0..4 {
                        let yy = h * 0.82 + j as f64 * 2.0;
                        c.line(x - 3.0 + j as f64, yy, x + 3.0 - j as f64, yy, bark);
                    }
                }
                for x in 0..c.w {
                    c.dot(x as f64, h * 0.8 + (x as f64 * 0.09 + t * 0.25).sin(), bark);
                }
            }
            _ => {
                struct Twig {
                    x: f64,
                    y: f64,
                    len: f64,
                    angle: f64,
                    depth: u8,
                    seed: u64,
                }
                fn branch(
                    c: &mut Canvas,
                    b: Twig,
                    t: f64,
                    bark: Color,
                    accent: Color,
                    tips: &mut Vec<(f64, f64)>,
                    blossoms: bool,
                ) {
                    let bend =
                        (t * 0.4 + (b.seed % 73) as f64).sin() * 0.012 * (6 - b.depth) as f64;
                    let angle = b.angle + bend;
                    let ex = b.x + angle.cos() * b.len;
                    let ey = b.y + angle.sin() * b.len * 0.85;
                    c.line(b.x, b.y, ex, ey, bark);
                    if b.depth >= 4 {
                        c.line(b.x + 1.0, b.y, ex + 1.0, ey, bark);
                    }
                    if b.depth == 0 {
                        tips.push((ex, ey));
                        if blossoms {
                            for n in 0..10 {
                                let phase = (b.seed.wrapping_add(n * 37) % 127) as f64;
                                c.dot(
                                    ex + phase.sin() * 3.7,
                                    ey + (phase * 0.73).cos() * 3.0,
                                    accent,
                                );
                            }
                        }
                    } else {
                        for (n, delta) in [-0.52, 0.38].into_iter().enumerate() {
                            branch(
                                c,
                                Twig {
                                    x: ex,
                                    y: ey,
                                    len: b.len * (0.60 + (b.seed % 17) as f64 * 0.01),
                                    angle: angle + delta,
                                    depth: b.depth - 1,
                                    seed: b.seed.wrapping_mul(31).wrapping_add(n as u64 + 7),
                                },
                                t,
                                bark,
                                accent,
                                tips,
                                blossoms,
                            );
                        }
                    }
                }
                let mut tips = Vec::new();
                branch(
                    &mut c,
                    Twig {
                        x: w * 0.37,
                        y: h * 0.86,
                        len: (w * 0.29).min(h * 0.27),
                        angle: -1.72,
                        depth: 6,
                        seed: seed.wrapping_add(match a.theme.as_str() {
                            "momiji" => 127,
                            "moonlight" => 19,
                            _ => 0,
                        }),
                    },
                    t,
                    bark,
                    accent,
                    &mut tips,
                    signals.growth > 0.65 && a.theme == "sakura",
                );
                if signals.growth > 0.65 {
                    for (x, y) in &tips {
                        match a.theme.as_str() {
                            "momiji" => {
                                for dx in [-3.0, 0.0, 3.0] {
                                    c.line(*x, *y + 2.0, *x + dx, *y - 2.0, accent);
                                }
                            }
                            "yuki" => {
                                let slide = if signals.celebration > 0.0 && !signals.sleep_response
                                {
                                    signals.celebration * 2.0
                                } else {
                                    0.0
                                };
                                c.line(
                                    *x - 2.0,
                                    *y - 1.0 + slide,
                                    *x + if resting { 4.0 } else { 3.0 },
                                    *y - 1.0 + slide,
                                    accent,
                                );
                            }
                            _ => {}
                        }
                    }
                }
                for x in 0..c.w {
                    c.dot(x as f64, h * 0.9 + (x as f64 / w * 6.0).sin(), bark);
                }
                tips.retain(|(x, y)| *x >= 0.0 && *x < w && *y >= 0.0 && *y < h * 0.9);
                if a.motion == "full" && !tips.is_empty() {
                    let count = if a.theme == "moonlight" {
                        4
                    } else if signals.celebration > 0.0 {
                        12
                    } else {
                        22
                    };
                    for i in 0..count {
                        let origin = tips[(i * 11) % tips.len()];
                        let age = (t * 0.13 + i as f64 * 0.31) % 1.0;
                        let x = origin.0 + age * w * 0.15 + (t * 0.7 + i as f64).sin() * age * 3.0;
                        let y = (origin.1 + age * h * 0.85).min(h * 0.9);
                        if age < 0.96 {
                            c.dot(x, y, if i % 4 == 0 { bark } else { accent });
                            if a.theme == "yuki" {
                                c.dot(x + 1.0, y, accent);
                            }
                        }
                    }
                }
                if a.theme == "moonlight" || signals.all_sleeping {
                    c.ellipse(
                        w * 0.8,
                        h * 0.16,
                        w * 0.05,
                        h * 0.065,
                        if resting { bark } else { accent },
                    );
                    c.ellipse(w * 0.82, h * 0.15, w * 0.042, h * 0.06, bark);
                }
                if signals.celebration > 0.0 && !tips.is_empty() {
                    for i in 0..10 {
                        let origin = tips[i * 5 % tips.len()];
                        c.dot(
                            origin.0 + (i as f64).sin() * signals.celebration * 6.0,
                            origin.1
                                + if signals.sleep_response {
                                    signals.celebration * 8.0
                                } else {
                                    (i as f64).cos() * signals.celebration * 2.0
                                },
                            accent,
                        );
                    }
                }
            }
        }
        c.paint(
            area,
            a.glyphs == "ascii",
            signals.growth,
            a.no_color,
            buffer,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picker_matches_theme_ids_and_names_case_insensitively() {
        for query in ["copper", "CoPpEr", "momiji", "MoMiJi"] {
            assert_eq!(next("sakura", 1, query), "momiji", "{query}");
            assert_eq!(next("sakura", -1, query), "momiji", "{query}");
        }
    }

    #[test]
    fn picker_enters_and_wraps_the_filtered_list_in_either_direction() {
        // One match comes from a display name (Lantern path), the other from an ID.
        let query = "antern";
        assert_eq!(next("sakura", 1, query), "shrine");
        assert_eq!(next("sakura", -1, query), "lanterns");
        assert_eq!(next("shrine", 1, query), "lanterns");
        assert_eq!(next("lanterns", 1, query), "shrine");
        assert_eq!(next("shrine", -1, query), "lanterns");
    }

    #[test]
    fn picker_keeps_the_current_theme_when_no_theme_matches() {
        assert_eq!(next("bamboo", 1, "absent"), "bamboo");
        assert_eq!(next("bamboo", -1, "absent"), "bamboo");
    }

    #[test]
    fn all_scenes_are_distinct_and_repeatable() {
        let area = Rect::new(0, 0, 80, 24);
        let mut frames = Vec::new();
        for id in IDS {
            let a = Appearance {
                theme: id.into(),
                ..Default::default()
            };
            let mut first = Buffer::empty(area);
            let mut second = first.clone();
            ThemeScene(&a).draw(area, 3.1, 331, Signals::default(), &mut first);
            ThemeScene(&a).draw(area, 3.1, 331, Signals::default(), &mut second);
            assert_eq!(first, second);
            for old in &frames {
                assert_ne!(old, &first, "duplicate scene {id}");
            }
            frames.push(first);
        }
    }
}
