//! Противники: движение по маршруту, блокировка юнитами и выход за пределы поля.

use crate::geometry::Vec2;
use crate::sim::collision::{first_contact, world_parts};
use crate::sim::components::{Enemy, Health, Path, Ram, Transform, Unit};
use crate::sim::{Entity, World};

/// Результат шага движения: сколько противников дошли до конца маршрута.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct MovementReport {
    pub leaked: u32,
}

/// Обновляет блокировку: противник блокируется первым живым юнитом, с которым
/// пересекается своими коллайдерами. Когда юнит уничтожен, блокировка снимается.
pub fn blocking_system(world: &mut World) {
    let units: Vec<Entity> = world.with::<Unit>();
    for e in world.with::<Enemy>() {
        // Таран не останавливается: блокировки у него нет.
        if world.get::<Ram>(e).is_some() {
            if let Some(en) = world.get_mut::<Enemy>(e) {
                en.blocked_by = None;
            }
            continue;
        }
        let current = world.get::<Enemy>(e).and_then(|en| en.blocked_by);
        // Сохраняем текущую блокировку, если она ещё жива и пересекается.
        let still_valid = current.filter(|&u| {
            world.is_alive(u)
                && world.get::<Health>(u).map_or(false, |h| !h.is_dead())
                && touches(world, e, u)
        });
        let new_block = match still_valid {
            Some(u) => Some(u),
            None => units
                .iter()
                .copied()
                .find(|&u| world.is_alive(u) && touches(world, e, u)),
        };
        if let Some(en) = world.get_mut::<Enemy>(e) {
            en.blocked_by = new_block;
        }
    }
}

/// Касаются ли коллайдеры противника и юнита.
pub(crate) fn touches(world: &World, enemy: Entity, unit: Entity) -> bool {
    let a = world_parts(world, enemy);
    let b = world_parts(world, unit);
    first_contact(&a, &b).is_some()
}

/// Двигает противников по маршруту. Заблокированный противник стоит на месте.
pub fn movement_system(world: &mut World, dt: f32) -> MovementReport {
    let mut report = MovementReport::default();
    let mut finished: Vec<Entity> = Vec::new();

    for e in world.with::<Enemy>() {
        let Some(enemy) = world.get::<Enemy>(e).cloned() else {
            continue;
        };
        if enemy.blocked_by.is_some() {
            continue;
        }
        let Some(path) = world.get::<Path>(e).cloned() else {
            continue;
        };
        let Some(pos) = world.get::<Transform>(e).map(|t| t.position) else {
            continue;
        };

        let mut waypoint = enemy.waypoint;
        let mut position = pos;
        let mut budget = enemy.speed * dt;
        // Проходим по точкам, пока есть «бюджет» хода.
        while budget > 0.0 {
            let Some(&target) = path.points.get(waypoint) else {
                break;
            };
            let to_target = target - position;
            let dist = to_target.length();
            if dist <= budget {
                position = target;
                budget -= dist;
                waypoint += 1;
            } else {
                position += to_target.normalized() * budget;
                budget = 0.0;
            }
        }

        if let Some(t) = world.get_mut::<Transform>(e) {
            t.position = position;
        }
        if let Some(en) = world.get_mut::<Enemy>(e) {
            en.waypoint = waypoint;
        }
        if waypoint >= path.points.len() {
            finished.push(e);
        }
    }

    for e in finished {
        report.leaked += 1;
        world.despawn(e);
    }
    report
}

/// Точка на маршруте по индексу (нужна для тестов и редактора).
pub fn waypoint(path: &Path, index: usize) -> Option<Vec2> {
    path.points.get(index).copied()
}
