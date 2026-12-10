//! Загрузка изображений (PNG) и отрисовка кадров спрайт-листов.

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use super::canvas::{Canvas, Color};
use crate::geometry::Vec2;
use crate::sim::components::SpriteDef;

/// Декодированное изображение в формате RGBA8.
#[derive(Debug, Clone)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Кэш изображений. Файл читается один раз, ошибки запоминаются, чтобы не
/// повторять попытки на каждом кадре.
pub struct Assets {
    root: PathBuf,
    images: HashMap<String, Option<Image>>,
}

impl Assets {
    /// `root` — папка, относительно которой заданы пути спрайтов (обычно папка проекта).
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            images: HashMap::new(),
        }
    }

    pub fn get(&mut self, file: &str) -> Option<&Image> {
        if !self.images.contains_key(file) {
            let loaded = load_png(&self.root.join(file));
            self.images.insert(file.to_string(), loaded);
        }
        self.images.get(file).and_then(|o| o.as_ref())
    }
}

/// Читает PNG с 8-битными каналами (RGB, RGBA, оттенки серого) и приводит к RGBA8.
pub fn load_png(path: &Path) -> Option<Image> {
    let file = File::open(path).ok()?;
    let mut reader = png::Decoder::new(BufReader::new(file)).read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let src = &buf[..info.buffer_size()];
    let pixels = match info.color_type {
        png::ColorType::Rgba => src.to_vec(),
        png::ColorType::Rgb => src
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::Grayscale => src.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => src
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        // Индексированные PNG не поддерживаются: их не нужно разворачивать для спрайтов.
        png::ColorType::Indexed => return None,
    };
    if info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    Some(Image {
        width: info.width,
        height: info.height,
        pixels,
    })
}

/// Номер кадра для момента `time`: `floor(time * fps)` по кольцу из `frames` кадров.
pub fn frame_index(time: f32, fps: f32, frames: u32) -> u32 {
    let frames = frames.max(1);
    ((time * fps).floor().max(0.0) as u32) % frames
}

/// Кадр для состояния: если у спрайта есть отрезок `state`, кадры идут по нему,
/// иначе по всему листу (`frames`, `fps`).
pub fn state_frame(def: &SpriteDef, state: &str, time: f32) -> u32 {
    match def.clips.get(state) {
        Some(clip) if clip.count > 0 => clip.first + frame_index(time, clip.fps, clip.count),
        _ => frame_index(time, def.fps, def.frames),
    }
}

/// Рисует текущий кадр спрайта в мировой точке `center` с поворотом `rotation` (радианы).
/// Кадр выбирается по состоянию `state` и времени `time` симуляции (см. `state_frame`).
pub fn draw_sprite(
    canvas: &mut Canvas,
    image: &Image,
    def: &SpriteDef,
    state: &str,
    time: f32,
    center: Vec2,
    rotation: f32,
    scale: f32,
    origin: Vec2,
) {
    let cols = def.cols.max(1);
    let rows = def.rows.max(1);
    let frame = state_frame(def, state, time);
    let (col, row) = (frame % cols, (frame / cols) % rows);
    let fw = image.width / cols;
    let fh = image.height / rows;
    if fw == 0 || fh == 0 {
        return;
    }
    // Экранный центр и половина размера.
    let c = (center - origin) * scale;
    let half = def.size * scale * 0.5;
    let (sin, cos) = (-rotation).sin_cos();
    let reach = (half * std::f32::consts::SQRT_2).ceil() as i32 + 1;
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let px = c.x + dx as f32 + 0.5;
            let py = c.y + dy as f32 + 0.5;
            // Точка в локальных координатах спрайта: отменяем поворот.
            let (lx, ly) = ((px - c.x) * cos - (py - c.y) * sin, (px - c.x) * sin + (py - c.y) * cos);
            if lx.abs() > half || ly.abs() > half {
                continue;
            }
            let u = (lx / half + 1.0) * 0.5;
            let v = (ly / half + 1.0) * 0.5;
            let tx = (col * fw) as f32 + u * fw as f32;
            let ty = (row * fh) as f32 + v * fh as f32;
            let (tx, ty) = ((tx as u32).min(image.width - 1), (ty as u32).min(image.height - 1));
            let i = ((ty * image.width + tx) * 4) as usize;
            let a = image.pixels[i + 3];
            if a == 0 {
                continue;
            }
            canvas.blend(
                (c.x + dx as f32).floor() as i32,
                (c.y + dy as f32).floor() as i32,
                Color::rgba(image.pixels[i], image.pixels[i + 1], image.pixels[i + 2], a),
            );
        }
    }
}

/// Рисует картинку целиком в экранный прямоугольник (x0, y0)-(x1, y1), растягивая её.
/// Ближайший сосед: пиксель-арт не размывается. Прозрачные пиксели пропускаются.
pub fn draw_image_rect(canvas: &mut Canvas, image: &Image, x0: f32, y0: f32, x1: f32, y1: f32) {
    let (w, h) = (x1 - x0, y1 - y0);
    if image.width == 0 || image.height == 0 || !(w > 0.0 && h > 0.0) {
        return;
    }
    let px0 = x0.floor().max(0.0) as i32;
    let py0 = y0.floor().max(0.0) as i32;
    let px1 = (x1.ceil() as i32).min(canvas.width as i32);
    let py1 = (y1.ceil() as i32).min(canvas.height as i32);
    for py in py0..py1 {
        let v = ((py as f32 + 0.5 - y0) / h).clamp(0.0, 0.999_999);
        let ty = (v * image.height as f32) as u32;
        for px in px0..px1 {
            let u = ((px as f32 + 0.5 - x0) / w).clamp(0.0, 0.999_999);
            let tx = (u * image.width as f32) as u32;
            let i = ((ty * image.width + tx) * 4) as usize;
            let a = image.pixels[i + 3];
            if a == 0 {
                continue;
            }
            canvas.blend(px, py, Color::rgba(image.pixels[i], image.pixels[i + 1], image.pixels[i + 2], a));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_loop_with_time() {
        // 4 кадра по 8 кадров в секунду: 0, 1, 2, 3, 0, ...
        assert_eq!(frame_index(0.0, 8.0, 4), 0);
        assert_eq!(frame_index(0.13, 8.0, 4), 1);
        assert_eq!(frame_index(0.38, 8.0, 4), 3);
        assert_eq!(frame_index(0.5, 8.0, 4), 0);
    }

    #[test]
    fn zero_frames_is_safe() {
        assert_eq!(frame_index(10.0, 8.0, 0), 0);
    }

    #[test]
    fn png_loads_as_rgba() {
        let img = load_png(Path::new("assets/demo/enemy.png")).expect("демо-картинка читается");
        assert_eq!((img.width, img.height), (256, 64));
        assert_eq!(img.pixels.len(), 256 * 64 * 4);
    }

    #[test]
    fn image_stretches_over_rect_and_skips_transparent() {
        // 2x1: слева красный непрозрачный, справа полностью прозрачный.
        let img = Image { width: 2, height: 1, pixels: vec![255, 0, 0, 255, 0, 0, 0, 0] };
        let mut c = Canvas::new(8, 4, Color::rgb(0, 0, 0));
        draw_image_rect(&mut c, &img, 0.0, 0.0, 8.0, 4.0);
        let at = |x: u32, y: u32| {
            let i = ((y * 8 + x) * 4) as usize;
            (c.pixels[i], c.pixels[i + 1], c.pixels[i + 2])
        };
        assert_eq!(at(1, 1), (255, 0, 0), "левая половина — красная");
        assert_eq!(at(6, 1), (0, 0, 0), "правая половина прозрачна, фон остаётся");
    }

    #[test]
    fn missing_png_gives_none_and_is_cached() {
        let mut a = Assets::new(".");
        assert!(a.get("no/such/file.png").is_none());
        assert!(a.get("no/such/file.png").is_none());
    }

    #[test]
    fn state_clip_limits_frames_to_its_range() {
        let mut def = SpriteDef {
            file: "x.png".into(),
            cols: 4,
            rows: 2,
            frames: 8,
            fps: 8.0,
            size: 1.0,
            clips: Default::default(),
        };
        // Без отрезка — весь лист.
        assert_eq!(state_frame(&def, "walk", 0.13), 1);
        def.clips.insert("walk".into(), crate::sim::components::Clip { first: 4, count: 2, fps: 4.0 });
        // Ходьба идёт по кадрам 4 и 5: 0.0 с → 4, 0.25 с → 5, 0.5 с → 4.
        assert_eq!(state_frame(&def, "walk", 0.0), 4);
        assert_eq!(state_frame(&def, "walk", 0.25), 5);
        assert_eq!(state_frame(&def, "walk", 0.5), 4);
        // Другое состояние без отрезка идёт по всему листу.
        assert_eq!(state_frame(&def, "attack", 0.13), 1);
    }
}
