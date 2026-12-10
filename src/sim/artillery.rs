//! Навесная стрельба: орудие выбирает ближайшего противника и выпускает снаряд
//! по параболе; снаряд взрывается по области в точке падения.

use crate::geometry::{Angle, Vec2};
use crate::sim::components::{Artillery, DamageKind, Enemy, LobShell, Transform};
use crate::sim::damage::apply_damage;
use crate::sim::events::{Event, Events};
use crate::sim::World;

/// Высота дуги снаряда над серединой полёта, в клетках.
pub const ARC_HEIGHT: f32 = 1.5;

/// Ближайший живой противник в радиусе `range` от `origin`.
fn nearest_enemy(world: &World, origin: Vec2, range: f32) -> Option<crate::sim::Entity> {
    let mut best: Option<(f32, crate::sim::Entity)> = None;
    for e in world.with::<Enemy>() {
        let Some(p) = world.get::<Transform>(e).map(|t| t.position) else { continue };
        let d = p.distance(origin);
        if d <= range && best.map_or(true, |(bd, _)| d < bd) {
            best = Some((d, e));
        }
    }
    best.map(|(_, e)| e)
}

/// Запускает навесные орудия: ждут перезарядку, затем стреляют по ближайшему противнику.
pub fn artillery_system(world: &mut World, events: &mut Events, dt: f32) {
    for e in world.with::<Artillery>() {
        let (Some(origin), Some(art)) = (
            world.get::<Transform>(e).map(|t| t.position),
            world.get::<Artillery>(e).copied(),
        ) else {
            continue;
        };
        let timer = art.timer - dt;
        if timer > 0.0 {
            if let Some(a) = world.get_mut::<Artillery>(e) {
                a.timer = timer;
            }
            continue;
        }
        let next = match nearest_enemy(world, origin, art.range) {
            Some(target) => {
                let target_pos = world.get::<Transform>(target).map(|t| t.position).unwrap_or(origin);
                let shell = world.spawn();
                world.insert(shell, Transform { position: origin, rotation: Angle::ZERO });
                world.insert(
                    shell,
                    LobShell {
                        start: origin,
                        target: target_pos,
                        elapsed: 0.0,
                        duration: art.flight_time,
                        damage: art.damage,
                        radius: art.radius,
                        height: ARC_HEIGHT,
                    },
                );
                events.push(Event::ProjectileSpawned { entity: shell });
                art.interval
            }
            // Цели нет: орудие готово и проверяет снова в следующем шаге.
            None => 0.0,
        };
        if let Some(a) = world.get_mut::<Artillery>(e) {
            a.timer = next;
        }
    }
}

/// Двигает снаряды по параболе и взрывает по прибытии.
pub fn lob_system(world: &mut World, events: &mut Events, dt: f32) {
    for shell in world.with::<LobShell>() {
        let Some(mut s) = world.get::<LobShell>(shell).copied() else { continue };
        s.elapsed += dt;
        let t = (s.elapsed / s.duration).clamp(0.0, 1.0);
        if let Some(tr) = world.get_mut::<Transform>(shell) {
            tr.position = s.start + (s.target - s.start) * t;
        }
        if t < 1.0 {
            if let Some(slot) = world.get_mut::<LobShell>(shell) {
                *slot = s;
            }
            continue;
        }
        for enemy in world.with::<Enemy>() {
            if !world.is_alive(enemy) {
                continue;
            }
            let Some(p) = world.get::<Transform>(enemy).map(|t| t.position) else { continue };
            if p.distance(s.target) <= s.radius {
                apply_damage(world, events, enemy, s.damage, DamageKind::Physical);
            }
        }
        world.despawn(shell);
    }
}
