//! Геометрия: векторы, углы и фигуры для коллизий.

pub mod angle;
pub mod intersect;
pub mod shape;
pub mod vec2;

pub use angle::Angle;
pub use intersect::{intersect, Contact};
pub use shape::{Pose, Shape, WorldShape};
pub use vec2::Vec2;
