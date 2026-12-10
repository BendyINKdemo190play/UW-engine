//! Боевые системы: вращение, стрельба, снаряды, контактный урон и время жизни.
//!
//! Лучник и мечник — не отдельные классы. Это обычные сущности с компонентами
//! `Spin`, `Attack` и `ContactAttack`. Разница только в данных.

use std::f32::consts::TAU;

use crate::geometry::{Shape, Vec2};
use crate::sim::collision::{first_contact, world_parts};
use crate::sim::components::{
    Attack, ColliderPart, Colliders, ContactAttack, FireTrigger, Health, Lifetime, Projectile,
    Spin, Transform,
};
use crate::sim::damage::apply_damage;
use crate::sim::{Entity, Event, Events, World};

/// Радиус коллайдера снаряда.
const PROJECTILE_RADIUS: f32 = 0.15;

/// Постоянное вращение: поворачивает каждую сущность со `Spin`.
pub fn rotation_system(world: &mut World, dt: f32) {
    for e in world.with::<Spin>() {
        let speed = world.get::<Spin>(e).map(|s| s.speed).unwrap_or(0.0);
        if let Some(t) = world.get_mut::<Transform>(e) {
            t.rotation = t.rotation.add(speed * dt);
        }
    }
}

/// Стрельба. Срабатывание зависит от `FireTrigger`.
///
/// Для `OncePerTurn` выстрел происходит ровно один раз за каждый полный оборот:
/// пройденный угол копится в доле оборота, и при переходе через целое значение
/// срабатывает выстрел. Вращение должно быть задано компонентом `Spin`.
pub fn attack_system(world: &mut World, events: &mut Events, dt: f32) {
    for e in world.with::<Attack>() {
        let spin = world.get::<Spin>(e).map(|s| s.speed);
        let Some(attack) = world.get_mut::<Attack>(e) else {
            continue;
        };
        let fire = match attack.trigger {
            FireTrigger::Cooldown { cooldown } => {
                attack.timer -= dt;
                if attack.timer <= 0.0 {
                    attack.timer = cooldown.max(f32::EPSILON);
                    true
                } else {
                    false
                }
            }
            FireTrigger::OncePerTurn => match spin {
                Some(speed) if speed != 0.0 => {
                    attack.turns += speed.abs() * dt / TAU;
                    if attack.turns >= 1.0 {
                        attack.turns -= 1.0;
                        true
                    } else {
                        false
                    }
                }
                _ => false,
            },
        };
        if fire {
            let attack = attack.clone();
            spawn_projectile(world, events, e, &attack);
        }
    }
}

/// Создаёт снаряд у точки выстрела. Направление — поворот сущности на момент выстрела.
fn spawn_projectile(world: &mut World, events: &mut Events, owner: Entity, attack: &Attack) {
    let Some(t) = world.get::<Transform>(owner).copied() else {
        return;
    };
    let forward = Vec2::new(1.0, 0.0).rotated(t.rotation.radians());
    let muzzle = t.position + forward * attack.muzzle_offset;
    let velocity = forward * attack.projectile_speed;

    let p = world.spawn();
    world.insert(
        p,
        Transform {
            position: muzzle,
            rotation: t.rotation,
        },
    );
    world.insert(
        p,
        Colliders {
            parts: vec![ColliderPart {
                shape: Shape::Circle {
                    radius: PROJECTILE_RADIUS,
                },
                offset: Vec2::ZERO,
                layer: attack.projectile_layer,
                mask: attack.projectile_mask,
            }],
        },
    );
    world.insert(
        p,
        Projectile {
            velocity,
            damage: attack.damage,
            kind: attack.kind,
            pierce: attack.pierce,
            hit: Vec::new(),
        },
    );
    world.insert(
        p,
        Lifetime {
            remaining: attack.projectile_lifetime,
        },
    );
    events.push(Event::ProjectileSpawned { entity: p });
}

/// Движение снарядов и попадания. Снаряд летит строго по прямой со скоростью,
/// заданной при выстреле.
pub fn projectile_system(world: &mut World, events: &mut Events, dt: f32) {
    for p in world.with::<Projectile>() {
        if !world.is_alive(p) {
            continue;
        }
        let Some(velocity) = world.get::<Projectile>(p).map(|pr| pr.velocity) else {
            continue;
        };
        if let Some(t) = world.get_mut::<Transform>(p) {
            t.position += velocity * dt;
        }

        let my_parts = world_parts(world, p);
        let already: Vec<Entity> = world
            .get::<Projectile>(p)
            .map(|pr| pr.hit.clone())
            .unwrap_or_default();

        for target in world.with::<Health>() {
            if target == p || already.contains(&target) || !world.is_alive(target) {
                continue;
            }
            let target_parts = world_parts(world, target);
            if target_parts.is_empty() {
                continue;
            }
            if first_contact(&my_parts, &target_parts).is_none() {
                continue;
            }
            let Some((damage, kind)) = world
                .get::<Projectile>(p)
                .map(|pr| (pr.damage, pr.kind))
            else {
                break;
            };
            apply_damage(world, events, target, damage, kind);
            events.push(Event::ProjectileHit {
                projectile: p,
                target,
            });
            let (hits, pierce) = {
                let pr = world.get_mut::<Projectile>(p).expect("снаряд существует");
                pr.hit.push(target);
                (pr.hit.len() as u32, pr.pierce)
            };
            // Снаряд с pierce = N пробивает N целей и исчезает на следующей.
            if hits > pierce {
                world.despawn(p);
                break;
            }
        }
    }
}

/// Контактная атака: все сущности с `ContactAttack` бьют цели, с которыми
/// касаются своими коллайдерами, с заданным интервалом.
pub fn contact_attack_system(world: &mut World, events: &mut Events, dt: f32) {
    for e in world.with::<ContactAttack>() {
        if !world.is_alive(e) {
            continue;
        }
        let attacker_parts = world_parts(world, e);
        let Some(contact) = world.get::<ContactAttack>(e).cloned() else {
            continue;
        };
        let mut timer = contact.timer - dt;

        let mut touching: Vec<Entity> = Vec::new();
        if !attacker_parts.is_empty() {
            for target in world.with::<Health>() {
                if target == e || !world.is_alive(target) {
                    continue;
                }
                let parts = world_parts(world, target);
                if first_contact(&attacker_parts, &parts).is_some() {
                    touching.push(target);
                }
            }
        }

        if !touching.is_empty() && timer <= 0.0 {
            for target in touching {
                apply_damage(world, events, target, contact.damage, contact.kind);
            }
            timer = contact.interval;
        } else if touching.is_empty() {
            // Без контакта следующий удар наносится сразу при касании.
            timer = 0.0;
        }

        if let Some(c) = world.get_mut::<ContactAttack>(e) {
            c.timer = timer;
        }
    }
}

/// Таймеры: время жизни снарядов и эффектов, неуязвимость.
pub fn timers_system(world: &mut World, dt: f32) {
    for e in world.with::<Lifetime>() {
        let expired = match world.get_mut::<Lifetime>(e) {
            Some(l) => {
                l.remaining -= dt;
                l.remaining <= 0.0
            }
            None => false,
        };
        if expired {
            world.despawn(e);
        }
    }
    for e in world.with::<Health>() {
        if let Some(h) = world.get_mut::<Health>(e) {
            h.invulnerable = (h.invulnerable - dt).max(0.0);
        }
    }
}

