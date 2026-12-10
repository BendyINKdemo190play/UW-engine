//! Коллизии между сущностями: слои, маски и пересечение мировых фигур.
//!
//! Правило: коллайдер `a` сталкивается с коллайдером `b`, если маска `a`
//! включает слой `b`. Это позволяет одностороннее поведение (например,
//! противник блокируется юнитом, но юнит не «замечает» противника).

use crate::geometry::{intersect, Pose, Vec2, WorldShape};
use crate::sim::components::{Colliders, Transform};
use crate::sim::{Entity, World};

/// Коллайдер в мировых координатах, готовый к проверке.
#[derive(Debug, Clone)]
pub struct WorldPart {
    pub shape: WorldShape,
    pub layer: u32,
    pub mask: u32,
}

/// Переводит все коллайдеры сущности в мировые координаты с учётом её позы.
pub fn world_parts(world: &World, e: Entity) -> Vec<WorldPart> {
    let (Some(t), Some(colliders)) = (world.get::<Transform>(e), world.get::<Colliders>(e)) else {
        return Vec::new();
    };
    colliders
        .parts
        .iter()
        .map(|part| {
            let pos = t.position + part.offset.rotated(t.rotation.radians());
            let pose = Pose::new(pos, t.rotation);
            WorldPart {
                shape: part.shape.to_world(&pose),
                layer: part.layer,
                mask: part.mask,
            }
        })
        .collect()
}

/// Пересекаются ли хоть какие-то пары коллайдеров двух сущностей с учётом масок.
/// Возвращает нормаль и глубину первой найденной пары.
pub fn first_contact(a: &[WorldPart], b: &[WorldPart]) -> Option<crate::geometry::Contact> {
    for pa in a {
        for pb in b {
            if pa.mask & pb.layer == 0 {
                continue;
            }
            if let Some(c) = intersect(&pa.shape, &pb.shape) {
                return Some(c);
            }
        }
    }
    None
}

/// Есть ли пересечение, учитывающее маски. Удобная обёртка над `first_contact`.
pub fn overlaps(a: &[WorldPart], b: &[WorldPart]) -> bool {
    first_contact(a, b).is_some()
}

/// Центр сущности в мире (для грубых проверок и сортировки).
pub fn position(world: &World, e: Entity) -> Option<Vec2> {
    world.get::<Transform>(e).map(|t| t.position)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Angle, Shape};
    use crate::sim::components::{ColliderPart, Transform};

    const UNIT: u32 = 1;
    const ENEMY: u32 = 2;

    fn spawn_circle(w: &mut World, x: f32, y: f32, r: f32, layer: u32, mask: u32) -> Entity {
        let e = w.spawn();
        w.insert(
            e,
            Transform {
                position: Vec2::new(x, y),
                rotation: Angle::ZERO,
            },
        );
        w.insert(
            e,
            Colliders {
                parts: vec![ColliderPart {
                    shape: Shape::Circle { radius: r },
                    offset: Vec2::ZERO,
                    layer,
                    mask,
                }],
            },
        );
        e
    }

    #[test]
    fn mask_controls_collision() {
        let mut w = World::new();
        let enemy = spawn_circle(&mut w, 0.0, 0.0, 1.0, ENEMY, UNIT);
        let unit = spawn_circle(&mut w, 1.0, 0.0, 1.0, UNIT, 0);
        let a = world_parts(&w, enemy);
        let b = world_parts(&w, unit);
        assert!(overlaps(&a, &b));
        // Юнит не реагирует на врага: маска пуста.
        assert!(!overlaps(&b, &a));
    }

    #[test]
    fn rotated_parent_moves_offset_collider() {
        let mut w = World::new();
        let e = w.spawn();
        w.insert(
            e,
            Transform {
                position: Vec2::ZERO,
                rotation: Angle::from_radians(std::f32::consts::FRAC_PI_2),
            },
        );
        // Коллайдер смещён по оси X в локальных координатах.
        w.insert(
            e,
            Colliders {
                parts: vec![ColliderPart {
                    shape: Shape::Circle { radius: 0.5 },
                    offset: Vec2::new(3.0, 0.0),
                    layer: UNIT,
                    mask: 0,
                }],
            },
        );
        let parts = world_parts(&w, e);
        let WorldShape::Circle { center, .. } = parts[0].shape else {
            panic!("ожидался круг");
        };
        // После поворота на 90° смещение (3, 0) переходит в (0, 3).
        assert!(center.distance(Vec2::new(0.0, 3.0)) < 1e-4);
    }
}
