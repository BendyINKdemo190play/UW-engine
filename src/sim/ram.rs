//! Таран: машины-противники сбивают юнитов на пути и едут дальше.

use crate::sim::components::{Health, Ram, Unit};
use crate::sim::damage::apply_damage;
use crate::sim::events::Events;
use crate::sim::movement::touches;
use crate::sim::{Entity, World};

/// Таран наносит урон первому живому юниту, который касается, и ждёт интервал до следующего удара.
/// Если касаться некого, таймер сбрасывается: следующий юнит на пути получает удар сразу.
pub fn ram_system(world: &mut World, events: &mut Events, dt: f32) {
    let units: Vec<Entity> = world.with::<Unit>();
    for e in world.with::<Ram>() {
        if !world.is_alive(e) {
            continue;
        }
        let Some(mut r) = world.get::<Ram>(e).copied() else { continue };
        r.timer -= dt;
        if r.timer > 0.0 {
            if let Some(slot) = world.get_mut::<Ram>(e) {
                *slot = r;
            }
            continue;
        }
        let victim = units.iter().copied().find(|&u| {
            world.is_alive(u)
                && world.get::<Health>(u).map_or(false, |h| !h.is_dead())
                && touches(world, e, u)
        });
        match victim {
            Some(u) => {
                apply_damage(world, events, u, r.damage, r.kind);
                r.timer = r.interval;
            }
            None => r.timer = 0.0,
        }
        if let Some(slot) = world.get_mut::<Ram>(e) {
            *slot = r;
        }
    }
}
