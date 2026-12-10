//! Навесные орудия: выбор ближайшей цели, перезарядка, радиус взрыва и дальность.

use std::f32::consts::TAU;

use uw_engine::geometry::Vec2;
use uw_engine::project::{AttackDef, Placement, UnitTypeDef};
use uw_engine::sim::artillery::{artillery_system, lob_system};
use uw_engine::sim::components::{DamageKind, Health, LobShell, Path, Transform};
use uw_engine::sim::content::{spawn_enemy, spawn_unit, EnemyDef, SpeedRule};
use uw_engine::sim::rng::Rng;
use uw_engine::sim::{Entity, Event, Events, World};

const DT: f32 = 1.0 / 60.0;

/// Миномёт: навесной удар по области, радиус 1.2, дальность 10, перезарядка 2 с, полёт 1 с.
fn mortar_type() -> UnitTypeDef {
    UnitTypeDef {
        name: "Миномёт".into(),
        cost: 60,
        placement: Placement::OffPath,
        health: 30.0,
        spin: TAU,
        sprite: None,
        attack: AttackDef::Lob { damage: 10.0, radius: 1.2, range: 10.0, interval: 2.0, flight_time: 1.0 },
    }
}

fn foe_def() -> EnemyDef {
    EnemyDef {
        health: 100.0,
        speed: SpeedRule::Fixed(0.0),
        damage: 1.0,
        damage_kind: DamageKind::Physical,
        attack_interval: 1.0,
        radius: 0.3,
        sprite: None,
        ram: false,
    }
}

fn foe_path() -> Path {
    Path { points: vec![Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0)] }
}

fn spawn_mortar(w: &mut World, at: Vec2) -> Entity {
    spawn_unit(w, &mortar_type(), at, TAU)
}

/// Противник, который стоит на месте в точке `at` (скорость нулевая, движение не запускаем).
fn spawn_foe(w: &mut World, at: Vec2) -> Entity {
    let mut rng = Rng::new(1);
    let e = spawn_enemy(w, &foe_def(), &foe_path(), &mut rng);
    w.get_mut::<Transform>(e).unwrap().position = at;
    e
}

fn hp(w: &World, e: Entity) -> f32 {
    w.get::<Health>(e).map_or(0.0, |h| h.current)
}

/// Один шаг орудий и снарядов. Возвращает, сколько выстрелов произошло за шаг.
fn step(w: &mut World, ev: &mut Events) -> usize {
    artillery_system(w, ev, DT);
    lob_system(w, ev, DT);
    w.flush();
    ev.drain()
        .iter()
        .filter(|e| matches!(e, Event::ProjectileSpawned { .. }))
        .count()
}

#[test]
fn shell_splashes_everyone_inside_radius_and_not_beyond() {
    let mut w = World::new();
    let mut ev = Events::default();
    spawn_mortar(&mut w, Vec2::ZERO);
    let target = spawn_foe(&mut w, Vec2::new(3.0, 0.0));
    let close = spawn_foe(&mut w, Vec2::new(3.0, 0.5));
    let far = spawn_foe(&mut w, Vec2::new(3.0, 3.0));
    // Выстрел сразу, полёт 1 с; берём запас по времени.
    for _ in 0..70 {
        step(&mut w, &mut ev);
    }
    assert_eq!(hp(&w, target), 90.0, "цель получает урон");
    assert_eq!(hp(&w, close), 90.0, "противник в радиусе взрыва получает урон");
    assert_eq!(hp(&w, far), 100.0, "противник за радиусом не задет");
}

#[test]
fn artillery_waits_for_reload_between_shots() {
    let mut w = World::new();
    let mut ev = Events::default();
    spawn_mortar(&mut w, Vec2::ZERO);
    spawn_foe(&mut w, Vec2::new(3.0, 0.0));
    // 3 с при перезарядке 2 с: выстрелы в момент 0 и около 2 с, третий позже.
    let shots: usize = (0..3 * 60).map(|_| step(&mut w, &mut ev)).sum();
    assert_eq!(shots, 2);
}

#[test]
fn artillery_ignores_targets_out_of_range() {
    let mut w = World::new();
    let mut ev = Events::default();
    spawn_mortar(&mut w, Vec2::ZERO);
    let foe = spawn_foe(&mut w, Vec2::new(20.0, 0.0));
    let shots: usize = (0..120).map(|_| step(&mut w, &mut ev)).sum();
    assert_eq!(shots, 0, "за дальностью орудие молчит");
    assert_eq!(hp(&w, foe), 100.0);
    w.get_mut::<Transform>(foe).unwrap().position = Vec2::new(5.0, 0.0);
    assert_eq!(step(&mut w, &mut ev), 1, "как только цель вошла в дальность, орудие стреляет");
}

#[test]
fn artillery_aims_at_nearest_enemy() {
    let mut w = World::new();
    let mut ev = Events::default();
    spawn_mortar(&mut w, Vec2::ZERO);
    spawn_foe(&mut w, Vec2::new(6.0, 0.0));
    spawn_foe(&mut w, Vec2::new(3.0, 0.0));
    artillery_system(&mut w, &mut ev, DT);
    lob_system(&mut w, &mut ev, DT);
    let shell = ev
        .drain()
        .iter()
        .find_map(|e| match e {
            Event::ProjectileSpawned { entity } => Some(*entity),
            _ => None,
        })
        .expect("выстрел произошёл");
    let lob = w.get::<LobShell>(shell).expect("снаряд летит");
    assert_eq!(lob.target, Vec2::new(3.0, 0.0), "цель — ближайший противник");
}
