//! Интеграционные тесты игровых механик из ТЗ: лучник, мечник, блокировка,
//! монеты, волны. Проверяют поведение системы целиком, а не отдельные функции.

use std::f32::consts::TAU;

use uw_engine::geometry::{Angle, Shape, Vec2, WorldShape};
use uw_engine::sim::collision::world_parts;
use uw_engine::sim::combat::{attack_system, projectile_system, rotation_system};
use uw_engine::sim::components::*;
use uw_engine::project::{AttackDef, Placement, UnitTypeDef};
use uw_engine::sim::content::{spawn_enemy, spawn_unit, EnemyDef, SpeedRule};
use uw_engine::sim::economy::Wallet;
use uw_engine::sim::layers::{COIN, COLLECTOR, ENEMY, UNIT};
use uw_engine::sim::movement::{blocking_system, movement_system};
use uw_engine::sim::pickup::{coin_collect_system, coin_fall_system};
use uw_engine::sim::rng::Rng;
use uw_engine::sim::wave::{WaveController, WaveSpec};
use uw_engine::sim::{Event, Events, Simulation, Status, World};

const DT: f32 = 1.0 / 60.0;

fn enemy_def(health: f32, speed: f32) -> EnemyDef {
    EnemyDef {
        health,
        speed: SpeedRule::Fixed(speed),
        damage: 2.0,
        damage_kind: DamageKind::Physical,
        attack_interval: 0.5,
        radius: 0.3,
        sprite: None,
        ram: false,
    }
}

fn straight_path() -> Path {
    Path {
        points: vec![Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0)],
    }
}

/// Один шаг систем без волн и монет: блокировка, движение, контакт, снаряды, удаление.
fn tick(w: &mut World, ev: &mut Events, dt: f32) {
    blocking_system(w);
    movement_system(w, dt);
    uw_engine::sim::combat::contact_attack_system(w, ev, dt);
    projectile_system(w, ev, dt);
    uw_engine::sim::combat::timers_system(w, dt);
    w.flush();
}

fn count_events(ev: &mut Events, pred: impl Fn(&Event) -> bool) -> usize {
    ev.drain().iter().filter(|e| pred(e)).count()
}

// ---------- Лучник ----------

/// Лучник как в демо: стреляет раз в полный оборот прямым выстрелом.
fn spawn_test_archer(w: &mut World, pos: Vec2, spin: f32) -> uw_engine::sim::Entity {
    let def = UnitTypeDef {
        name: "Лучник".into(),
        cost: 0,
        placement: Placement::OffPath,
        health: 30.0,
        spin,
        sprite: None,
        attack: AttackDef::Direct { damage: 6.0, range: 8.0, interval: 1.0, per_turn: true, pierce: 0 },
    };
    spawn_unit(w, &def, pos, spin)
}

/// Мечник как в демо: контактный удар с заданным интервалом.
fn spawn_test_swordsman(w: &mut World, pos: Vec2, spin: f32, interval: f32) -> uw_engine::sim::Entity {
    let def = UnitTypeDef {
        name: "Мечник".into(),
        cost: 0,
        placement: Placement::OnPath,
        health: 30.0,
        spin,
        sprite: None,
        attack: AttackDef::Contact { damage: 8.0, interval },
    };
    spawn_unit(w, &def, pos, spin)
}

#[test]
fn archer_fires_exactly_once_per_full_turn() {
    // dt = 1/8 и скорость 1 оборот в секунду: один шаг = ровно 1/8 оборота.
    // Ошибок округления нет, поэтому выстрелов должно быть ровно 10 на 80 шагов.
    let mut w = World::new();
    let mut ev = Events::default();
    let archer = spawn_test_archer(&mut w, Vec2::ZERO, TAU);
    let dt = 0.125;
    let mut shots = 0;
    for _ in 0..80 {
        rotation_system(&mut w, dt);
        attack_system(&mut w, &mut ev, dt);
        shots += count_events(&mut ev, |e| matches!(e, Event::ProjectileSpawned { .. }));
    }
    assert!(w.is_alive(archer));
    assert_eq!(shots, 10);
}

#[test]
fn archer_fires_about_once_per_turn_with_real_timestep() {
    let mut w = World::new();
    let mut ev = Events::default();
    spawn_test_archer(&mut w, Vec2::ZERO, TAU); // 1 оборот в секунду
    let mut shots = 0;
    let steps = 60 * 10; // 10 оборотов
    for _ in 0..steps {
        rotation_system(&mut w, DT);
        attack_system(&mut w, &mut ev, DT);
        shots += count_events(&mut ev, |e| matches!(e, Event::ProjectileSpawned { .. }));
    }
    assert!((9..=11).contains(&shots), "выстрелов: {shots}");
}

#[test]
fn projectile_flies_straight_in_aim_direction() {
    let mut w = World::new();
    let mut ev = Events::default();
    let archer = w.spawn();
    w.insert(
        archer,
        Transform {
            position: Vec2::ZERO,
            rotation: Angle::from_radians(0.5),
        },
    );
    w.insert(
        archer,
        Attack {
            trigger: FireTrigger::Cooldown { cooldown: 100.0 },
            damage: 1.0,
            kind: DamageKind::Physical,
            projectile_speed: 10.0,
            projectile_lifetime: 5.0,
            pierce: 0,
            muzzle_offset: 0.0,
            projectile_layer: uw_engine::sim::layers::PROJECTILE,
            projectile_mask: ENEMY,
            timer: 0.0,
            turns: 0.0,
        },
    );
    attack_system(&mut w, &mut ev, DT);
    let p = w.with::<Projectile>()[0];
    let start = w.get::<Transform>(p).unwrap().position;
    for _ in 0..30 {
        projectile_system(&mut w, &mut ev, DT);
    }
    let end = w.get::<Transform>(p).unwrap().position;
    let travelled = end - start;
    let angle = travelled.y.atan2(travelled.x);
    assert!((angle - 0.5).abs() < 1e-4, "угол полёта {angle}");
}

#[test]
fn projectile_damages_enemy_and_disappears() {
    let mut w = World::new();
    let mut ev = Events::default();
    let mut rng = Rng::new(1);
    let enemy = spawn_enemy(&mut w, &enemy_def(100.0, 0.0), &straight_path(), &mut rng);
    w.get_mut::<Transform>(enemy).unwrap().position = Vec2::new(5.0, 0.0);
    let p = w.spawn();
    w.insert(p, Transform { position: Vec2::new(0.0, 0.0), rotation: Angle::ZERO });
    w.insert(
        p,
        Colliders {
            parts: vec![ColliderPart {
                shape: Shape::Circle { radius: 0.15 },
                offset: Vec2::ZERO,
                layer: uw_engine::sim::layers::PROJECTILE,
                mask: ENEMY,
            }],
        },
    );
    w.insert(
        p,
        Projectile {
            velocity: Vec2::new(20.0, 0.0),
            damage: 7.0,
            kind: DamageKind::Physical,
            pierce: 0,
            hit: vec![],
        },
    );
    w.insert(p, Lifetime { remaining: 5.0 });
    for _ in 0..30 {
        projectile_system(&mut w, &mut ev, DT);
        w.flush();
    }
    assert_eq!(w.get::<Health>(enemy).unwrap().current, 93.0);
    assert!(!w.is_alive(p), "снаряд должен исчезнуть после попадания");
}

// ---------- Блокировка и мечник ----------

#[test]
fn enemy_stops_at_unit_and_attacks_it_periodically() {
    let mut w = World::new();
    let mut ev = Events::default();
    let mut rng = Rng::new(2);

    let unit = w.spawn();
    w.insert(unit, Transform { position: Vec2::new(3.0, 0.0), rotation: Angle::ZERO });
    w.insert(unit, Health::new(10.0));
    w.insert(unit, uw_engine::sim::components::Unit { cell_col: 0, cell_row: 0, kind: 0 });
    w.insert(
        unit,
        Colliders {
            parts: vec![ColliderPart {
                shape: Shape::Circle { radius: 0.5 },
                offset: Vec2::ZERO,
                layer: UNIT,
                mask: 0,
            }],
        },
    );

    let enemy = spawn_enemy(&mut w, &enemy_def(100.0, 2.0), &straight_path(), &mut rng);

    // Идём 3 секунды: противник должен остановиться у юнита.
    for _ in 0..(60 * 3) {
        tick(&mut w, &mut ev, DT);
    }
    let x = w.get::<Transform>(enemy).unwrap().position.x;
    assert!(x > 1.5 && x < 2.3, "противник должен стоять у юнита, x = {x}");
    assert_eq!(w.get::<Enemy>(enemy).unwrap().blocked_by, Some(unit));

    // Юнит получил урон, и урон повторялся, а не один раз.
    let hp = w.get::<Health>(unit).unwrap().current;
    assert!(hp < 10.0 && hp > 0.0, "юнит должен получать урон периодически, hp = {hp}");
}

#[test]
fn enemy_resumes_after_blocker_is_destroyed() {
    let mut w = World::new();
    let mut ev = Events::default();
    let mut rng = Rng::new(3);

    let unit = w.spawn();
    w.insert(unit, Transform { position: Vec2::new(3.0, 0.0), rotation: Angle::ZERO });
    w.insert(unit, Health::new(3.0));
    w.insert(unit, uw_engine::sim::components::Unit { cell_col: 0, cell_row: 0, kind: 0 });
    w.insert(
        unit,
        Colliders {
            parts: vec![ColliderPart {
                shape: Shape::Circle { radius: 0.5 },
                offset: Vec2::ZERO,
                layer: UNIT,
                mask: 0,
            }],
        },
    );
    let enemy = spawn_enemy(&mut w, &enemy_def(100.0, 2.0), &straight_path(), &mut rng);

    // Ждём гибели юнита, но не дольше 10 секунд.
    let mut steps = 0;
    while w.is_alive(unit) && steps < 60 * 10 {
        tick(&mut w, &mut ev, DT);
        steps += 1;
    }
    assert!(!w.is_alive(unit), "юнит должен погибнуть от атак противника");
    // Сразу после гибели противник ещё на поле и не двигается дальше,
    // пока блокировка не снята (то есть в этом же шаге блокировка сброшена).
    let x_after_death = w.get::<Transform>(enemy).unwrap().position.x;
    for _ in 0..30 {
        tick(&mut w, &mut ev, DT);
    }
    // Противник должен продолжить движение и не дойти до конца за полсекунды.
    let x_later = w.get::<Transform>(enemy).unwrap().position.x;
    assert!(x_later > x_after_death + 0.5, "противник должен продолжить движение");
}

#[test]
fn swordsman_hits_enemy_on_interval() {
    let mut w = World::new();
    let mut ev = Events::default();
    let mut rng = Rng::new(4);

    // Меч мечника тянется от (0,0) до (1.8,0). Противник стоит внутри меча.
    spawn_test_swordsman(&mut w, Vec2::ZERO, 0.0, 0.5);
    let enemy = spawn_enemy(&mut w, &enemy_def(20.0, 0.0), &straight_path(), &mut rng);
    w.get_mut::<Transform>(enemy).unwrap().position = Vec2::new(1.2, 0.0);

    // Первый удар сразу при касании, далее каждые 0.5 с.
    tick(&mut w, &mut ev, DT);
    let after_first = w.get::<Health>(enemy).unwrap().current;
    assert_eq!(after_first, 12.0);

    // Внутри интервала повторного удара нет.
    for _ in 0..20 {
        tick(&mut w, &mut ev, DT);
    }
    assert_eq!(w.get::<Health>(enemy).unwrap().current, 12.0);

    // Через интервал — следующий удар.
    for _ in 0..30 {
        tick(&mut w, &mut ev, DT);
    }
    assert_eq!(w.get::<Health>(enemy).unwrap().current, 4.0);
}

// ---------- Монеты и экономика ----------

fn coin_at(w: &mut World, pos: Vec2, value: i64) -> u64 {
    let c = w.spawn();
    w.insert(c, Transform { position: pos, rotation: Angle::ZERO });
    w.insert(
        c,
        Colliders {
            parts: vec![ColliderPart {
                shape: Shape::Circle { radius: 0.4 },
                offset: Vec2::ZERO,
                layer: COIN,
                mask: 0,
            }],
        },
    );
    w.insert(
        c,
        Coin {
            currency: CurrencyId(0),
            value,
            fall_speed: 1.0,
            collected: false,
            despawn_y: 100.0,
        },
    );
    c
}

#[test]
fn coin_falls_down_over_time() {
    let mut w = World::new();
    let c = coin_at(&mut w, Vec2::new(0.0, 0.0), 1);
    for _ in 0..60 {
        coin_fall_system(&mut w, DT);
    }
    let y = w.get::<Transform>(c).unwrap().position.y;
    assert!((y - 1.0).abs() < 0.02, "y = {y}");
}

#[test]
fn coin_is_collected_once_and_credits_wallet() {
    let mut w = World::new();
    let mut ev = Events::default();
    let mut wallet = Wallet::default();

    let c = coin_at(&mut w, Vec2::new(5.0, 5.0), 7);
    let collector = w.spawn();
    w.insert(collector, Transform { position: Vec2::new(5.0, 5.0), rotation: Angle::ZERO });
    w.insert(collector, Collector { layer: COLLECTOR, radius: 0.5 });
    w.insert(
        collector,
        Colliders {
            parts: vec![ColliderPart {
                shape: Shape::Circle { radius: 0.5 },
                offset: Vec2::ZERO,
                layer: COLLECTOR,
                mask: COIN,
            }],
        },
    );

    coin_collect_system(&mut w, &mut ev, &mut wallet);
    w.flush();
    assert_eq!(wallet.balance(CurrencyId(0)), 7);
    assert!(!w.is_alive(c), "собранная монета должна исчезнуть");

    // Повторная проверка не начисляет ничего.
    coin_collect_system(&mut w, &mut ev, &mut wallet);
    assert_eq!(wallet.balance(CurrencyId(0)), 7);
    let collected = count_events(&mut ev, |e| matches!(e, Event::CoinCollected { .. }));
    assert_eq!(collected, 1);
}

// ---------- Волны и итог партии ----------

fn def_for_waves() -> EnemyDef {
    enemy_def(1.0, 100.0)
}

#[test]
fn empty_wave_completes_and_wins() {
    let waves = vec![WaveSpec {
        delay: 0.0,
        count: 0,
        interval: 0.0,
        entries: vec![(def_for_waves(), 1.0)],
    }];
    let mut sim = Simulation::new(WaveController::new(waves, straight_path()), 3, 9);
    sim.run(5, DT);
    assert_eq!(sim.status, Status::Won);
}

#[test]
fn leaking_enemies_cost_lives_and_lose_the_game() {
    // Очень быстрый противник доходит до конца за один шаг.
    let path = Path {
        points: vec![Vec2::new(0.0, 0.0), Vec2::new(0.1, 0.0)],
    };
    let waves = vec![WaveSpec {
        delay: 0.0,
        count: 3,
        interval: 0.1,
        entries: vec![(enemy_def(1.0, 1000.0), 1.0)],
    }];
    let mut sim = Simulation::new(WaveController::new(waves, path), 2, 5);
    sim.run(600, DT);
    assert_eq!(sim.status, Status::Lost);
    assert!(sim.lives <= 0);
}

#[test]
fn wave_spawns_requested_number_of_enemies() {
    let path = Path {
        points: vec![Vec2::new(0.0, 0.0), Vec2::new(100.0, 0.0)],
    };
    let waves = vec![WaveSpec {
        delay: 0.0,
        count: 4,
        interval: 0.1,
        entries: vec![(enemy_def(50.0, 0.0), 1.0)],
    }];
    let mut sim = Simulation::new(WaveController::new(waves, path), 10, 11);
    sim.run(60, DT);
    assert_eq!(sim.world.with::<Enemy>().len(), 4);
}

#[test]
fn same_seed_gives_identical_results() {
    fn run(seed: u64) -> Vec<f32> {
        let path = straight_path();
        let waves = vec![WaveSpec {
            delay: 0.0,
            count: 5,
            interval: 0.2,
            entries: vec![(
                EnemyDef {
                    health: 10.0,
                    speed: SpeedRule::Range { min: 1.0, max: 3.0 },
                    damage: 1.0,
                    damage_kind: DamageKind::Physical,
                    attack_interval: 1.0,
                    radius: 0.3,
                    sprite: None,
                    ram: false,
                },
                1.0,
            )],
        }];
        let mut sim = Simulation::new(WaveController::new(waves, path), 10, seed);
        sim.run(120, DT);
        let mut xs: Vec<f32> = sim
            .world
            .with::<Enemy>()
            .iter()
            .map(|&e| sim.world.get::<Transform>(e).unwrap().position.x)
            .collect();
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        xs
    }
    assert_eq!(run(123), run(123));
    assert_ne!(run(123), run(456));
}

#[test]
fn world_parts_helper_is_public_and_consistent() {
    // Сквозная проверка: общая функция коллизий видна извне крейта.
    let mut w = World::new();
    let e = w.spawn();
    w.insert(e, Transform { position: Vec2::new(1.0, 2.0), rotation: Angle::ZERO });
    w.insert(
        e,
        Colliders {
            parts: vec![ColliderPart {
                shape: Shape::Circle { radius: 1.0 },
                offset: Vec2::ZERO,
                layer: UNIT,
                mask: 0,
            }],
        },
    );
    let parts = world_parts(&w, e);
    assert!(matches!(parts[0].shape, WorldShape::Circle { .. }));
}
