//! Оформление поля: фон, картинки клеток и украшения (замок, мешки с монетами и т. п.).
//!
//! Всё задаётся картинками из папки проекта. Если картинка не указана, рисуется
//! цвет по умолчанию, так что старые проекты выглядят как раньше.

use serde::{Deserialize, Serialize};

use crate::geometry::Vec2;

use super::GridDef;

/// Прямоугольник в клетках поля: левый верхний угол и размер.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RectDef {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Украшение: картинка, растянутая на прямоугольник. Рисуется под юнитами.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecorDef {
    /// Путь к картинке относительно папки проекта.
    pub file: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct VisualsDef {
    /// Картинка фона. Растягивается на `area`, если она задана, иначе на всю сцену.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// Область фона в клетках. Если не задана, фон занимает всю сцену (поле и украшения).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<RectDef>,
    /// Картинка клеток с чётной суммой (col + row). Если не задана, цвет по умолчанию.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell_even: Option<String>,
    /// Картинка клеток с нечётной суммой. Вместе с `cell_even` даёт шахматку.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell_odd: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decor: Vec<DecorDef>,
}

impl VisualsDef {
    /// Ничего не задано: оформление по умолчанию.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Причина, почему оформление не годно, или `None`.
    pub fn problem(&self) -> Option<String> {
        if let Some(a) = &self.area {
            if !(a.x.is_finite() && a.y.is_finite() && a.w.is_finite() && a.h.is_finite()) {
                return Some("область фона: координаты должны быть числами".into());
            }
            if a.w <= 0.0 || a.h <= 0.0 {
                return Some("область фона: ширина и высота должны быть больше нуля".into());
            }
        }
        for (i, d) in self.decor.iter().enumerate() {
            if d.file.trim().is_empty() {
                return Some(format!("украшение {}: не выбран файл картинки", i + 1));
            }
            if !(d.x.is_finite() && d.y.is_finite() && d.w.is_finite() && d.h.is_finite()) {
                return Some(format!("украшение {}: координаты должны быть числами", i + 1));
            }
            if d.w <= 0.0 || d.h <= 0.0 {
                return Some(format!("украшение {}: ширина и высота должны быть больше нуля", i + 1));
            }
        }
        None
    }
}

/// Границы сцены в клетках: поле, область фона и все украшения.
/// Возвращает (левый верхний угол, правый нижний угол).
pub fn scene_bounds(grid: &GridDef, visuals: &VisualsDef) -> (Vec2, Vec2) {
    let mut min = grid.origin;
    let mut max = Vec2::new(
        grid.origin.x + grid.cols as f32 * grid.cell_size,
        grid.origin.y + grid.rows as f32 * grid.cell_size,
    );
    let mut grow = |x: f32, y: f32, w: f32, h: f32| {
        min = Vec2::new(min.x.min(x), min.y.min(y));
        max = Vec2::new(max.x.max(x + w), max.y.max(y + h));
    };
    if let Some(a) = &visuals.area {
        grow(a.x, a.y, a.w, a.h);
    }
    for d in &visuals.decor {
        grow(d.x, d.y, d.w, d.h);
    }
    (min, max)
}
