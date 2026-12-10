//! Проверка пересечения мировых фигур и вычисление глубины проникновения.
//!
//! Выпуклые многоугольники проверяются методом разделяющих осей (SAT).
//! Поскольку фигуры уже переведены в мировые координаты, повороты
//! родительских объектов учитываются автоматически.

use super::{Vec2, WorldShape};

/// Результат пересечения: есть ли контакт и на какую глубину проникли.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    /// Единичная нормаль, указывающая от `a` к `b`.
    pub normal: Vec2,
    /// Глубина проникновения (положительна при пересечении).
    pub depth: f32,
}

/// Проверяет пересечение двух мировых фигур.
pub fn intersect(a: &WorldShape, b: &WorldShape) -> Option<Contact> {
    use WorldShape::*;
    match (a, b) {
        (Circle { center: ca, radius: ra }, Circle { center: cb, radius: rb }) => {
            circle_circle(*ca, *ra, *cb, *rb)
        }
        (Convex { points }, Convex { points: other }) => sat(points, other),
        (Convex { points }, Circle { center, radius }) => circle_convex(*center, *radius, points)
            .map(|c| Contact { normal: -c.normal, depth: c.depth }),
        (Circle { center, radius }, Convex { points }) => circle_convex(*center, *radius, points),
        (Capsule { a, b, radius }, Circle { center, radius: r }) => {
            let (closest, _) = closest_point_on_segment(*center, *a, *b);
            circle_circle(closest, *radius, *center, *r)
                .map(|c| Contact { normal: -c.normal, depth: c.depth })
        }
        (Circle { center, radius: r }, Capsule { a, b, radius }) => {
            let (closest, _) = closest_point_on_segment(*center, *a, *b);
            circle_circle(*center, *r, closest, *radius)
        }
        (Capsule { a: a1, b: b1, radius: r1 }, Capsule { a: a2, b: b2, radius: r2 }) => {
            capsule_capsule(*a1, *b1, *r1, *a2, *b2, *r2)
        }
        (Capsule { a, b, radius }, Convex { points }) => capsule_convex(*a, *b, *radius, points)
            .map(|c| Contact { normal: -c.normal, depth: c.depth }),
        (Convex { points }, Capsule { a, b, radius }) => capsule_convex(*a, *b, *radius, points),
    }
}

fn circle_circle(ca: Vec2, ra: f32, cb: Vec2, rb: f32) -> Option<Contact> {
    let d = cb - ca;
    let dist = d.length();
    let sum = ra + rb;
    if dist >= sum {
        return None;
    }
    let normal = if dist > f32::EPSILON {
        d * (1.0 / dist)
    } else {
        Vec2::new(1.0, 0.0)
    };
    Some(Contact {
        normal,
        depth: sum - dist,
    })
}

/// Круг против выпуклого многоугольника. Нормаль указывает от круга к многоугольнику.
fn circle_convex(center: Vec2, radius: f32, poly: &[Vec2]) -> Option<Contact> {
    let mut best: Option<Contact> = None;
    let mut inside = true;
    let n = poly.len();
    for i in 0..n {
        let p0 = poly[i];
        let p1 = poly[(i + 1) % n];
        let edge = p1 - p0;
        // Внешняя нормаль для обхода против часовой стрелки (в математической системе).
        let axis = Vec2::new(edge.y, -edge.x).normalized();
        let s = (center - p0).dot(axis);
        if s > 0.0 {
            inside = false;
        }
        let (closest, _) = closest_point_on_segment(center, p0, p1);
        let dist = center.distance(closest);
        if dist < radius {
            let depth = radius - dist;
            let normal = if dist > f32::EPSILON {
                (closest - center) * (1.0 / dist)
            } else {
                -axis
            };
            if best.map_or(true, |b| depth > b.depth) {
                best = Some(Contact { normal, depth });
            }
        }
    }
    if inside {
        // Центр внутри многоугольника: выталкиваем через ближайшую грань.
        // Расстояние от центра до ближайшей грани — это `dist_to_edge`,
        // круг выходит за грань на `radius + dist_to_edge`.
        let mut min_dist = f32::INFINITY;
        let mut exit_axis = Vec2::ZERO;
        for i in 0..n {
            let p0 = poly[i];
            let p1 = poly[(i + 1) % n];
            let edge = p1 - p0;
            let axis = Vec2::new(edge.y, -edge.x).normalized();
            // Внутри многоугольника эта величина неотрицательна.
            let dist_to_edge = (p0 - center).dot(axis);
            if dist_to_edge < min_dist {
                min_dist = dist_to_edge;
                exit_axis = axis;
            }
        }
        return Some(Contact {
            normal: exit_axis,
            depth: radius + min_dist,
        });
    }
    best
}

/// Метод разделяющих осей для двух выпуклых многоугольников.
fn sat(a: &[Vec2], b: &[Vec2]) -> Option<Contact> {
    let mut best_depth = f32::INFINITY;
    let mut best_normal = Vec2::ZERO;
    for poly in [a, b] {
        let n = poly.len();
        for i in 0..n {
            let edge = poly[(i + 1) % n] - poly[i];
            let axis = Vec2::new(edge.y, -edge.x).normalized();
            let (min_a, max_a) = project(a, axis);
            let (min_b, max_b) = project(b, axis);
            let overlap = max_a.min(max_b) - min_a.max(min_b);
            if overlap <= 0.0 {
                return None;
            }
            if overlap < best_depth {
                best_depth = overlap;
                // Направляем нормаль от a к b.
                let center_a = centroid(a);
                let center_b = centroid(b);
                best_normal = if (center_b - center_a).dot(axis) >= 0.0 {
                    axis
                } else {
                    -axis
                };
            }
        }
    }
    if best_depth.is_finite() {
        Some(Contact {
            normal: best_normal,
            depth: best_depth,
        })
    } else {
        None
    }
}

fn project(points: &[Vec2], axis: Vec2) -> (f32, f32) {
    points
        .iter()
        .map(|p| p.dot(axis))
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        })
}

fn centroid(points: &[Vec2]) -> Vec2 {
    let n = points.len().max(1) as f32;
    points.iter().fold(Vec2::ZERO, |acc, &p| acc + p) * (1.0 / n)
}

/// Ближайшая точка отрезка `a..b` к `p` и параметр `t` вдоль отрезка.
pub fn closest_point_on_segment(p: Vec2, a: Vec2, b: Vec2) -> (Vec2, f32) {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq <= f32::EPSILON {
        return (a, 0.0);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    (a + ab * t, t)
}

fn capsule_capsule(
    a1: Vec2,
    b1: Vec2,
    r1: f32,
    a2: Vec2,
    b2: Vec2,
    r2: f32,
) -> Option<Contact> {
    // Грубое приближение: ближайшие точки на отрезках, затем круг-круг.
    let (p1, p2) = closest_points_segments(a1, b1, a2, b2);
    circle_circle(p1, r1, p2, r2)
}

fn capsule_convex(a: Vec2, b: Vec2, radius: f32, poly: &[Vec2]) -> Option<Contact> {
    // Капсула пересекает многоугольник, если хотя бы один из двух
    // эквивалентных кругов по отрезку его пересекает. Берём точку отрезка
    // с наибольшей глубиной.
    let steps = 8;
    let mut best: Option<Contact> = None;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let c = a + (b - a) * t;
        if let Some(contact) = circle_convex(c, radius, poly) {
            if best.map_or(true, |b| contact.depth > b.depth) {
                best = Some(contact);
            }
        }
    }
    best
}

/// Ближайшие точки двух отрезков (упрощённая версия для коллизий).
fn closest_points_segments(a1: Vec2, b1: Vec2, a2: Vec2, b2: Vec2) -> (Vec2, Vec2) {
    let samples = 8;
    let mut best = (a1, a2);
    let mut best_d = f32::INFINITY;
    for i in 0..=samples {
        let t = i as f32 / samples as f32;
        let p = a1 + (b1 - a1) * t;
        let (q, _) = closest_point_on_segment(p, a2, b2);
        let d = p.distance(q);
        if d < best_d {
            best_d = d;
            best = (p, q);
        }
    }
    best
}

#[cfg(test)]
#[path = "intersect_tests.rs"]
mod tests;
