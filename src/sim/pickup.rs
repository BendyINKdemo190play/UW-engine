//! Пикапы: монеты, которые падают сверху и собираются сборщиком.

use crate::sim::collision::{first_contact, world_parts};
use crate::sim::components::{Coin, CoinSpawner, Collector, Transform};
use crate::sim::layers::COIN;
use crate::sim::rng::Rng;
use crate::sim::{Entity, Event, Events, World};
use crate::geometry::{Angle, Shape, Vec2};
use crate::sim::components::{ColliderPart, Colliders};
use crate::sim::economy::Wallet;

/// Радиус коллайдера монеты.
const COIN_RADIUS: f32 = 0.4;

/// Спавнеры создают монеты по таймеру в случайной точке диапазона по X.
pub fn coin_spawn_system(world: &mut World, rng: &mut Rng, dt: f32) -> Vec<Entity> {
    let mut spawned = Vec::new();
    for s in world.with::<CoinSpawner>() {
        let Some(sp) = world.get_mut::<CoinSpawner>(s) else {
            continue;
        };
        sp.timer -= dt;
        if sp.timer > 0.0 {
            continue;
        }
        sp.timer += sp.interval;
        let x = rng.range_f32(sp.x_min, sp.x_max);
        let spec = sp.clone();
        let coin = world.spawn();
        world.insert(
            coin,
            Transform {
                position: Vec2::new(x, spec.spawn_y),
                rotation: Angle::ZERO,
            },
        );
        world.insert(
            coin,
            Colliders {
                parts: vec![ColliderPart {
                    shape: Shape::Circle {
                        radius: COIN_RADIUS,
                    },
                    offset: Vec2::ZERO,
                    layer: COIN,
                    mask: 0,
                }],
            },
        );
        world.insert(
            coin,
            Coin {
                currency: spec.currency,
                value: spec.value,
                fall_speed: spec.fall_speed,
                collected: false,
                despawn_y: spec.despawn_y,
            },
        );
        spawned.push(coin);
    }
    spawned
}

/// Монеты падают. Монеты, упавшие ниже границы, удаляются.
pub fn coin_fall_system(world: &mut World, dt: f32) {
    for c in world.with::<Coin>() {
        let Some(coin) = world.get::<Coin>(c).cloned() else {
            continue;
        };
        let mut below = false;
        if let Some(t) = world.get_mut::<Transform>(c) {
            t.position.y += coin.fall_speed * dt;
            below = t.position.y > coin.despawn_y;
        }
        if below {
            world.despawn(c);
        }
    }
}

/// Сборка: если сборщик касается монеты, монета собирается ровно один раз.
pub fn coin_collect_system(world: &mut World, events: &mut Events, wallet: &mut Wallet) {
    let collectors = world.with::<Collector>();
    for coin_e in world.with::<Coin>() {
        if !world.is_alive(coin_e) {
            continue;
        }
        if world.get::<Coin>(coin_e).map_or(true, |c| c.collected) {
            continue;
        }
        let coin_parts = world_parts(world, coin_e);
        // Сборщик помечает себя слоем COLLECTOR, монета ищет его по маске.
        let hit = collectors.iter().any(|&col| {
            let col_parts = world_parts(world, col);
            first_contact(&col_parts, &coin_parts).is_some()
        });
        if !hit {
            continue;
        }
        let Some(coin) = world.get_mut::<Coin>(coin_e) else {
            continue;
        };
        coin.collected = true;
        let (currency, value) = (coin.currency, coin.value);
        world.despawn(coin_e);
        if wallet.earn(currency, value).is_ok() {
            events.push(Event::CoinCollected {
                entity: coin_e,
                currency,
                value,
            });
            events.push(Event::CurrencyChanged {
                currency,
                balance: wallet.balance(currency),
            });
        }
    }
}
