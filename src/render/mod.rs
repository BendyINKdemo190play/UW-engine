//! Рендеринг: программный рендерер и отрисовка сцены.

pub mod assets;
pub mod canvas;
pub mod scene;
pub mod text;

pub use canvas::{Canvas, Color};
pub use assets::{draw_sprite, Assets};
pub use scene::{draw_digits, draw_scene, shop_slots, Hud, View};
pub use text::{draw_label, draw_label_centered, label_width};
