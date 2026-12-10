//! Тесты пересечений. Подключаются из `intersect.rs` через `#[cfg(test)] mod`.

use super::*;
use crate::geometry::{Angle, Pose, Shape, Vec2};
use std::f32::consts::FRAC_PI_4;

fn circle(x: f32, y: f32, r: f32) -> WorldShape {
    WorldShape::Circle {
        center: Vec2::new(x, y),
        radius: r,
    }
}

fn rect_at(x: f32, y: f32, hw: f32, hh: f32, rot: f32) -> WorldShape {
    Shape::Rect {
        half_width: hw,
        half_height: hh,
    }
    .to_world(&Pose::new(Vec2::new(x, y), Angle::from_radians(rot)))
}

#[test]
fn circles_apart_do_not_touch() {
    assert!(intersect(&circle(0.0, 0.0, 1.0), &circle(5.0, 0.0, 1.0)).is_none());
}

#[test]
fn circles_overlap_with_depth() {
    let c = intersect(&circle(0.0, 0.0, 1.0), &circle(1.5, 0.0, 1.0)).unwrap();
    assert!((c.depth - 0.5).abs() < 1e-5);
    assert!((c.normal.x - 1.0).abs() < 1e-5);
}

#[test]
fn axis_rect_hits_circle_on_side() {
    let rect = rect_at(0.0, 0.0, 1.0, 1.0, 0.0);
    let hit = intersect(&rect, &circle(1.5, 0.0, 0.6));
    assert!(hit.is_some());
    assert!((hit.unwrap().depth - 0.1).abs() < 1e-4);
}

#[test]
fn axis_rect_misses_distant_circle() {
    let rect = rect_at(0.0, 0.0, 1.0, 1.0, 0.0);
    assert!(intersect(&rect, &circle(3.0, 0.0, 0.5)).is_none());
}

#[test]
fn rotated_rect_is_respected() {
    // Длинный тонкий прямоугольник, повёрнутый на 90°, стоит вертикально.
    // Точка на горизонтали за его левым краем не должна касаться,
    // а точка на вертикали — должна.
    let rect = rect_at(0.0, 0.0, 3.0, 0.2, std::f32::consts::FRAC_PI_2);
    assert!(intersect(&rect, &circle(0.0, 2.5, 0.1)).is_some());
    assert!(intersect(&rect, &circle(1.0, 0.0, 0.1)).is_none());
}

#[test]
fn rotated_rect_vs_rect_sat() {
    let a = rect_at(0.0, 0.0, 1.0, 1.0, 0.0);
    let b = rect_at(1.5, 0.0, 1.0, 1.0, FRAC_PI_4);
    assert!(intersect(&a, &b).is_some());
    let far = rect_at(4.0, 0.0, 1.0, 1.0, FRAC_PI_4);
    assert!(intersect(&a, &far).is_none());
}

#[test]
fn capsule_hits_circle_along_segment() {
    let cap = WorldShape::Capsule {
        a: Vec2::new(0.0, 0.0),
        b: Vec2::new(10.0, 0.0),
        radius: 0.5,
    };
    assert!(intersect(&cap, &circle(5.0, 0.8, 0.5)).is_some());
    assert!(intersect(&cap, &circle(5.0, 2.0, 0.5)).is_none());
}
