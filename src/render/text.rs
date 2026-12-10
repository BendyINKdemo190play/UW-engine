//! Текст в игре. Шрифт DejaVu Sans Condensed Bold (свободная лицензия, см. assets/fonts)
//! вшит в движок, глифы растеризует fontdue. Поддерживается всё, что есть в шрифте, включая кириллицу.

use std::sync::OnceLock;

use fontdue::{Font, FontSettings};

use super::canvas::{Canvas, Color};

const FONT_BYTES: &[u8] = include_bytes!("../../assets/fonts/DejaVuSansCondensed-Bold.ttf");

/// Доля высоты шрифта, которую занимает заглавная буква над базовой линией (примерно).
const CAP_RATIO: f32 = 0.73;

fn font() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        Font::from_bytes(FONT_BYTES, FontSettings::default()).expect("вшитый шрифт читается")
    })
}

/// Ширина строки в пикселях при высоте шрифта `px`.
pub fn label_width(text: &str, px: f32) -> f32 {
    let f = font();
    text.chars().map(|c| f.metrics(c, px).advance_width).sum()
}

/// Выводит строку так, что верх строки стоит в `y`.
pub fn draw_label(canvas: &mut Canvas, x: f32, y: f32, text: &str, px: f32, color: Color) {
    let ascent = font().horizontal_line_metrics(px).map(|m| m.ascent).unwrap_or(px * 0.8);
    draw_at_baseline(canvas, x, y + ascent, text, px, color);
}

/// Выводит строку так, что заглавные буквы центрированы по вертикали на `cy`,
/// а строка по горизонтали — на `cx`.
pub fn draw_label_centered(canvas: &mut Canvas, cx: f32, cy: f32, text: &str, px: f32, color: Color) {
    let x = cx - label_width(text, px) / 2.0;
    draw_at_baseline(canvas, x, cy + CAP_RATIO * px / 2.0, text, px, color);
}

fn draw_at_baseline(canvas: &mut Canvas, x: f32, baseline: f32, text: &str, px: f32, color: Color) {
    let f = font();
    let mut cx = x;
    for c in text.chars() {
        let (m, coverage) = f.rasterize(c, px);
        let left = (cx + m.xmin as f32).round() as i32;
        let top = (baseline - (m.height as f32 + m.ymin as f32)).round() as i32;
        for row in 0..m.height {
            for col in 0..m.width {
                let a = coverage[row * m.width + col];
                if a > 0 {
                    let c = Color::rgba(color.0, color.1, color.2, ((a as u32 * color.3 as u32) / 255) as u8);
                    canvas.blend(left + col as i32, top + row as i32, c);
                }
            }
        }
        cx += m.advance_width;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cyrillic_is_drawn() {
        let mut canvas = Canvas::new(120, 40, Color::rgb(0, 0, 0));
        draw_label(&mut canvas, 4.0, 4.0, "Мечник Ёж", 20.0, Color::rgb(255, 255, 255));
        let lit = canvas.pixels.chunks_exact(4).filter(|px| px[0] > 0).count();
        assert!(lit > 100, "lit pixels: {lit}");
    }

    #[test]
    fn width_grows_with_text() {
        assert!(label_width("Поражение", 20.0) > label_width("Бой", 20.0));
        assert_eq!(label_width("", 20.0), 0.0);
    }

    #[test]
    fn centered_label_stays_inside_canvas() {
        let mut canvas = Canvas::new(200, 60, Color::rgb(0, 0, 0));
        draw_label_centered(&mut canvas, 100.0, 30.0, "ПОРАЖЕНИЕ", 28.0, Color::rgb(255, 255, 255));
        let lit = canvas.pixels.chunks_exact(4).filter(|px| px[0] > 0).count();
        assert!(lit > 200);
    }
}
