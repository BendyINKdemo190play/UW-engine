//! Урон и смерть. Единственная точка, через которую проходит любой урон.

use crate::sim::components::{DamageKind, Enemy, Health};
use crate::sim::{Entity, Event, Events, World};

/// Наносит урон сущности с учётом защиты и неуязвимости.
/// Возвращает фактически нанесённый урон (0, если цель неуязвима или не имеет здоровья).
pub fn apply_damage(
    world: &mut World,
    events: &mut Events,
    target: Entity,
    amount: f32,
    kind: DamageKind,
) -> f32 {
    let Some(health) = world.get_mut::<Health>(target) else {
        return 0.0;
    };
    if health.is_dead() || health.invulnerable > 0.0 || amount <= 0.0 {
        return 0.0;
    }
    let dealt = (amount - health.armor).max(0.0);
    health.current = (health.current - dealt).max(0.0);
    let died = health.is_dead();
    events.push(Event::UnitDamaged {
        entity: target,
        amount: dealt,
        kind,
    });
    if died {
        if world.has::<Enemy>(target) {
            events.push(Event::EnemyDied { entity: target });
        } else {
            events.push(Event::UnitDied { entity: target });
        }
        world.despawn(target);
    }
    dealt
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(max: f32, armor: f32) -> (World, Events, Entity) {
        let mut w = World::new();
        let mut h = Health::new(max);
        h.armor = armor;
        let e = w.spawn();
        w.insert(e, h);
        (w, Events::default(), e)
    }

    #[test]
    fn armor_reduces_damage() {
        let (mut w, mut ev, e) = setup(10.0, 2.0);
        let dealt = apply_damage(&mut w, &mut ev, e, 5.0, DamageKind::Physical);
        assert_eq!(dealt, 3.0);
        assert_eq!(w.get::<Health>(e).unwrap().current, 7.0);
    }

    #[test]
    fn invulnerable_takes_no_damage() {
        let (mut w, mut ev, e) = setup(10.0, 0.0);
        w.get_mut::<Health>(e).unwrap().invulnerable = 1.0;
        assert_eq!(apply_damage(&mut w, &mut ev, e, 5.0, DamageKind::Fire), 0.0);
        assert_eq!(w.get::<Health>(e).unwrap().current, 10.0);
    }

    #[test]
    fn death_emits_event_and_despawns_on_flush() {
        let (mut w, mut ev, e) = setup(3.0, 0.0);
        apply_damage(&mut w, &mut ev, e, 5.0, DamageKind::Physical);
        let events = ev.drain();
        assert!(events.iter().any(|x| matches!(x, Event::UnitDied { .. })));
        w.flush();
        assert!(!w.is_alive(e));
    }
}
