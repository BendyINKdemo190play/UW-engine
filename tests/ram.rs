//! Таран: машина не останавливается перед юнитом, а сбивает его; обычный противник стоит у юнита.

use std::f32::consts::TAU;

use uw_engine::geometry::Vec2;
use uw_engine::project::{AttackDef, Placement, UnitTypeDef};
use uw_engine::sim::combat::contact_attack_system;
use uw_engine::sim::components::{DamageKind, Enemy, Health, Path, Transform};
use uw_engine::sim::content::{spawn_enemy, spawn_unit, EnemyDef, SpeedRule};
use uw_engine::sim::movement::{blocking_system, movement_system};
use uw_engine::sim::ram::ram_system;
use uw_engine::sim::rng::Rng;
use uw_engine::sim::{Entity, Events, World};

const DT: f32 = 1.0 / 60.0;

fn wall_type() -> UnitTypeDef {
    UnitTypeDef {
        name: "Стена".into(),
        cost: 0,
        placement: Placement::Anywhere,
        health: 50.0,
        spin: TAU,
        sprite: None,
        // Атака почти не срабатывает: тест проверяет таран, а не выстрелы стены.
        attack: AttackDef::Direct { damage: 1.0, range: 0.1, interval: 1000.0, per_turn: false, pierce: 0 },
    }
}

fn car_def(ram: bool) -> EnemyDef {
    EnemyDef {
        health: 100.0,
        speed: SpeedRule::Fixed(2.0),
        damage: 10.0,
        damage_kind: DamageKind::Physical,
        attack_interval: 0.5,
        radius: 0.3,
        sprite: None,
        ram,
    }
}

fn path() -> Path {
    Path { points: vec![Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0)] }
}

fn tick(w: &mut World, ev: &mut Events) {
    blocking_system(w);
    movement_system(w, DT);
    contact_attack_system(w, ev, DT);
    ram_system(w, ev, DT);
    w.flush();
}

#[test]
fn ram_enemy_drives_through_unit_and_damages_it() {
    let mut w = World::new();
    let mut ev = Events::default();
    let mut rng = Rng::new(3);
    let wall = spawn_unit(&mut w, &wall_type(), Vec2::new(5.0, 0.0), 0.0);
    let car = spawn_enemy(&mut w, &car_def(true), &path(), &mut rng);
    let mut max_x = f32::MIN;
    for _ in 0..240 {
        tick(&mut w, &mut ev);
        if let Some(t) = w.get::<Transform>(car) {
            max_x = max_x.max(t.position.x);
        }
    }
    assert!(max_x > 6.0, "машина проехала дальше стены, max_x = {max_x}");
    assert!(w.is_alive(wall), "стена выдержала таран");
    let hp = w.get::<Health>(wall).unwrap().current;
    assert!(hp < 50.0, "стена получила удары тарана, hp = {hp}");
}

#[test]
fn normal_enemy_stops_at_unit() {
    let mut w = World::new();
    let mut ev = Events::default();
    let mut rng = Rng::new(3);
    spawn_unit(&mut w, &wall_type(), Vec2::new(5.0, 0.0), 0.0);
    let foe = spawn_enemy(&mut w, &car_def(false), &path(), &mut rng);
    for _ in 0..240 {
        tick(&mut w, &mut ev);
    }
    let x = w.get::<Transform>(foe).unwrap().position.x;
    assert!(x < 5.0, "обычный противник стоит перед юнитом, x = {x}");
    assert!(w.get::<Enemy>(foe).unwrap().blocked_by.is_some());
}

#[test]
fn ram_enemy_is_never_blocked() {
    let mut w = World::new();
    let mut rng = Rng::new(3);
    spawn_unit(&mut w, &wall_type(), Vec2::new(5.0, 0.0), 0.0);
    let car: Entity = spawn_enemy(&mut w, &car_def(true), &path(), &mut rng);
    w.get_mut::<Transform>(car).unwrap().position = Vec2::new(4.8, 0.0);
    blocking_system(&mut w);
    assert!(w.get::<Enemy>(car).unwrap().blocked_by.is_none());
}
