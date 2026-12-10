//! Фигуры коллайдеров в мировых координатах.
//!
//! Фигура всегда описывается в локальной системе объекта и затем
//! переводится в мировую через `Pose` (позиция + поворот). Поэтому
//! вращение родителя автоматически переносится на коллайдер.

use super::{Angle, Vec2};

/// Положение и поворот объекта в мире.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pose {
    pub position: Vec2,
    pub rotation: Angle,
}

impl Pose {
    pub fn new(position: Vec2, rotation: Angle) -> Self {
        Self { position, rotation }
    }

    /// Переводит точку из локальных координат объекта в мировые.
    pub fn to_world(&self, local: Vec2) -> Vec2 {
        self.position + local.rotated(self.rotation.radians())
    }
}

/// Фигура в локальных координатах (центр объекта — начало координат).
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Circle { radius: f32 },
    /// Прямоугольник с половинными размерами; поворот задаётся позой.
    Rect { half_width: f32, half_height: f32 },
    /// Выпуклый многоугольник в порядке обхода против часовой стрелки.
    Polygon { points: Vec<Vec2> },
    /// Отрезок с радиусом (капсула). Концы — точки `a` и `b`.
    Capsule { a: Vec2, b: Vec2, radius: f32 },
}

/// Фигура, переведённая в мировые координаты. Именно её используют пересечения.
#[derive(Debug, Clone, PartialEq)]
pub enum WorldShape {
    Circle { center: Vec2, radius: f32 },
    /// Выпуклый многоугольник в мировых координатах.
    Convex { points: Vec<Vec2> },
    Capsule { a: Vec2, b: Vec2, radius: f32 },
}

impl Shape {
    /// Переводит фигуру в мировые координаты с учётом позы.
    pub fn to_world(&self, pose: &Pose) -> WorldShape {
        match self {
            Shape::Circle { radius } => WorldShape::Circle {
                center: pose.position,
                radius: *radius,
            },
            Shape::Rect {
                half_width,
                half_height,
            } => {
                let (hw, hh) = (*half_width, *half_height);
                let corners = [
                    Vec2::new(-hw, -hh),
                    Vec2::new(hw, -hh),
                    Vec2::new(hw, hh),
                    Vec2::new(-hw, hh),
                ];
                WorldShape::Convex {
                    points: corners.iter().map(|&p| pose.to_world(p)).collect(),
                }
            }
            Shape::Polygon { points } => WorldShape::Convex {
                points: points.iter().map(|&p| pose.to_world(p)).collect(),
            },
            Shape::Capsule { a, b, radius } => WorldShape::Capsule {
                a: pose.to_world(*a),
                b: pose.to_world(*b),
                radius: *radius,
            },
        }
    }
}

impl WorldShape {
    /// Ограничивающий круг. Нужен для грубой фазы и пространственного разделения.
    pub fn bounding_circle(&self) -> (Vec2, f32) {
        match self {
            WorldShape::Circle { center, radius } => (*center, *radius),
            WorldShape::Convex { points } => {
                let n = points.len().max(1) as f32;
                let c = points.iter().fold(Vec2::ZERO, |acc, &p| acc + p) * (1.0 / n);
                let r = points
                    .iter()
                    .map(|&p| c.distance(p))
                    .fold(0.0_f32, f32::max);
                (c, r)
            }
            WorldShape::Capsule { a, b, radius } => {
                let c = (*a + *b) * 0.5;
                let r = c.distance(*a) + radius;
                (c, r)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    #[test]
    fn rotated_rect_corners_follow_pose() {
        let shape = Shape::Rect {
            half_width: 2.0,
            half_height: 1.0,
        };
        let pose = Pose::new(Vec2::new(10.0, 0.0), Angle::from_radians(FRAC_PI_2));
        let WorldShape::Convex { points } = shape.to_world(&pose) else {
            panic!("ожидался выпуклый многоугольник");
        };
        // Угол (2, 1) после поворота на 90° даёт (-1, 2), затем сдвиг на (10, 0).
        let expected = Vec2::new(9.0, 2.0);
        assert!(points.iter().any(|p| p.distance(expected) < 1e-4));
    }

    #[test]
    fn circle_center_is_pose_position() {
        let shape = Shape::Circle { radius: 3.0 };
        let pose = Pose::new(Vec2::new(5.0, 6.0), Angle::from_radians(1.0));
        assert_eq!(
            shape.to_world(&pose),
            WorldShape::Circle {
                center: Vec2::new(5.0, 6.0),
                radius: 3.0
            }
        );
    }
}
