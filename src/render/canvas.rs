//! Программный рендерер: RGBA-буфер и простые примитивы.
//! Не зависит от окна и GPU, поэтому кадры можно сохранять в PNG и тестировать.

use crate::geometry::Vec2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8, pub u8);

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Color(r, g, b, 255)
    }
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Color(r, g, b, a)
    }
}

pub struct Canvas {
    pub width: u32,
    pub height: u32,
    /// Пиксели в формате RGBA, по строкам сверху вниз.
    pub pixels: Vec<u8>,
}

impl Canvas {
    pub fn new(width: u32, height: u32, clear: Color) -> Self {
        let mut c = Self {
            width,
            height,
            pixels: vec![0; (width * height * 4) as usize],
        };
        c.clear(clear);
        c
    }

    pub fn clear(&mut self, color: Color) {
        for px in self.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&[color.0, color.1, color.2, color.3]);
        }
    }

    /// Смешивает цвет с пикселем (альфа-смешивание).
    pub fn blend(&mut self, x: i32, y: i32, c: Color) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let i = ((y as u32 * self.width + x as u32) * 4) as usize;
        let a = c.3 as u32;
        if a == 255 {
            self.pixels[i..i + 4].copy_from_slice(&[c.0, c.1, c.2, 255]);
            return;
        }
        let inv = 255 - a;
        for (k, src) in [c.0, c.1, c.2].iter().enumerate() {
            let dst = self.pixels[i + k] as u32;
            self.pixels[i + k] = ((*src as u32 * a + dst * inv) / 255) as u8;
        }
        self.pixels[i + 3] = 255;
    }

    pub fn fill_rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: Color) {
        let (xa, xb) = (x0.min(x1).floor() as i32, x0.max(x1).ceil() as i32);
        let (ya, yb) = (y0.min(y1).floor() as i32, y0.max(y1).ceil() as i32);
        for y in ya..yb {
            for x in xa..xb {
                self.blend(x, y, c);
            }
        }
    }

    pub fn fill_circle(&mut self, center: Vec2, radius: f32, c: Color) {
        let r = radius.max(0.5);
        for y in (center.y - r).floor() as i32..=(center.y + r).ceil() as i32 {
            for x in (center.x - r).floor() as i32..=(center.x + r).ceil() as i32 {
                let dx = x as f32 + 0.5 - center.x;
                let dy = y as f32 + 0.5 - center.y;
                if dx * dx + dy * dy <= r * r {
                    self.blend(x, y, c);
                }
            }
        }
    }

    /// Заливка выпуклого многоугольника (сканирование по строкам с чётным правилом).
    pub fn fill_polygon(&mut self, points: &[Vec2], c: Color) {
        if points.len() < 3 {
            return;
        }
        let min_y = points.iter().map(|p| p.y).fold(f32::INFINITY, f32::min).floor() as i32;
        let max_y = points.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max).ceil() as i32;
        for y in min_y..=max_y {
            let sy = y as f32 + 0.5;
            let mut xs: Vec<f32> = Vec::new();
            for i in 0..points.len() {
                let a = points[i];
                let b = points[(i + 1) % points.len()];
                if (a.y <= sy && b.y > sy) || (b.y <= sy && a.y > sy) {
                    let t = (sy - a.y) / (b.y - a.y);
                    xs.push(a.x + t * (b.x - a.x));
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
            for pair in xs.chunks_exact(2) {
                for x in pair[0].floor() as i32..pair[1].ceil() as i32 {
                    self.blend(x, y, c);
                }
            }
        }
    }

    /// Отрезок толщиной `width`, нарисованный как узкий многоугольник.
    pub fn line(&mut self, a: Vec2, b: Vec2, width: f32, c: Color) {
        let d = (b - a).normalized();
        let n = Vec2::new(-d.y, d.x) * (width * 0.5);
        self.fill_polygon(&[a + n, b + n, b - n, a - n], c);
    }

    /// Кольцо (обводка круга).
    pub fn ring(&mut self, center: Vec2, radius: f32, thickness: f32, c: Color) {
        let outer = radius + thickness * 0.5;
        let inner = (radius - thickness * 0.5).max(0.0);
        for y in (center.y - outer).floor() as i32..=(center.y + outer).ceil() as i32 {
            for x in (center.x - outer).floor() as i32..=(center.x + outer).ceil() as i32 {
                let dx = x as f32 + 0.5 - center.x;
                let dy = y as f32 + 0.5 - center.y;
                let d2 = dx * dx + dy * dy;
                if d2 <= outer * outer && d2 >= inner * inner {
                    self.blend(x, y, c);
                }
            }
        }
    }

    /// Сохранение в PNG.
    pub fn save_png(&self, path: &std::path::Path) -> Result<(), String> {
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let w = std::io::BufWriter::new(file);
        let mut enc = png::Encoder::new(w, self.width, self.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&self.pixels).map_err(|e| e.to_string())
    }
}
