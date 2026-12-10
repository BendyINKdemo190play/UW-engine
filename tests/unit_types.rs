//! Типы юнитов из файла проекта: проверка и совместимость со старым форматом.

use std::f32::consts::TAU;

use uw_engine::project::{demo_project, AttackDef, Placement, UnitTypeDef, ValidationError};

fn turret(name: &str) -> UnitTypeDef {
    UnitTypeDef {
        name: name.into(),
        cost: 50,
        placement: Placement::OffPath,
        health: 30.0,
        spin: TAU,
        sprite: None,
        attack: AttackDef::Lob { damage: 8.0, radius: 1.2, range: 6.0, interval: 2.0, flight_time: 1.0 },
    }
}

#[test]
fn project_without_unit_types_still_loads_and_validates() {
    // Файл без unit_types и units (только поля, которые были раньше) загружается,
    // поле unit_types берёт пустое значение по умолчанию, и проект проходит проверку.
    let mut v = serde_json::to_value(demo_project()).unwrap();
    let obj = v.as_object_mut().unwrap();
    obj.remove("unit_types");
    obj.insert("units".into(), serde_json::Value::Array(Vec::new()));
    let p: uw_engine::project::ProjectDef = serde_json::from_value(v).unwrap();
    assert!(p.unit_types.is_empty());
    assert!(p.validate().is_empty(), "{:?}", p.validate());
}

#[test]
fn custom_types_are_validated() {
    let mut p = demo_project();
    p.unit_types = vec![turret("Миномёт"), turret("Миномёт")];
    let errs = p.validate();
    assert!(errs.iter().any(|e| matches!(e, ValidationError::DuplicateUnitType { name } if name == "Миномёт")));

    let mut bad = turret("Пушка");
    bad.attack = AttackDef::Contact { damage: 0.0, interval: 1.0 };
    p.unit_types = vec![bad];
    assert!(p.validate().iter().any(|e| matches!(e, ValidationError::BadUnitType { index: 0, .. })));
}

#[test]
fn custom_types_survive_save_and_load() {
    let mut p = demo_project();
    p.unit_types = vec![turret("Миномёт")];
    let json = serde_json::to_string_pretty(&p).unwrap();
    let back: uw_engine::project::ProjectDef = serde_json::from_str(&json).unwrap();
    assert_eq!(back.unit_types, p.unit_types);
}
