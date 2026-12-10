//! Тесты модели редактора: правила размещения, отмена и повтор, проверка значений.

use uw_engine::editor::{EditError, Editor};
use uw_engine::geometry::Vec2;
use uw_engine::project::{demo_project, AttackDef, CoinDef, EconomyDef, Placement, UnitTypeDef, WaveDef};
use uw_engine::sim::content::{EnemyDef, SpeedRule};
use uw_engine::sim::components::DamageKind;

fn editor() -> Editor {
    Editor::new(demo_project())
}

#[test]
fn cannot_place_unit_on_path() {
    let mut e = editor();
    // Дорожка проходит через центр ряда 2 (y = 2.5). Клетка (1, 2) лежит на ней.
    assert_eq!(e.place_unit("Лучник", 1, 2), Err(EditError::OnPath));
}

#[test]
fn on_path_type_needs_a_path_cell() {
    let mut e = editor();
    // Тип «только на дорожке» (блокер): на свободной клетке отказ с причиной.
    let mut blocker = new_type("Блокер");
    blocker.placement = Placement::OnPath;
    e.add_unit_type(blocker).unwrap();
    assert_eq!(e.place_unit("Блокер", 0, 0), Err(EditError::NotOnPath));
    assert!(e.place_unit("Блокер", 1, 2).is_ok());
}

#[test]
fn can_place_on_free_cell_and_not_twice() {
    let mut e = editor();
    let before = e.project().units.len();
    e.place_unit("Лучник", 0, 0).unwrap();
    assert_eq!(e.project().units.len(), before + 1);
    assert_eq!(e.place_unit("Лучник", 0, 0), Err(EditError::Occupied));
}

#[test]
fn out_of_grid_is_rejected() {
    let mut e = editor();
    assert_eq!(e.place_unit("Лучник", 99, 0), Err(EditError::OutOfBounds));
}

#[test]
fn undo_and_redo_restore_state() {
    let mut e = editor();
    let original = e.project().clone();
    e.place_unit("Лучник", 0, 0).unwrap();
    assert!(e.can_undo());
    assert!(e.undo());
    assert_eq!(e.project(), &original);
    assert!(e.redo());
    assert_eq!(e.project().units.len(), original.units.len() + 1);
}

#[test]
fn new_edit_clears_redo_history() {
    let mut e = editor();
    e.place_unit("Лучник", 0, 0).unwrap();
    e.undo();
    assert!(e.can_redo());
    e.place_unit("Лучник", 0, 1).unwrap();
    assert!(!e.can_redo());
}

#[test]
fn rejected_edit_changes_nothing_and_adds_no_history() {
    let mut e = editor();
    let before = e.project().clone();
    let undo_before = e.can_undo();
    assert!(e.set_lives(0).is_err());
    assert_eq!(e.project(), &before);
    assert_eq!(e.can_undo(), undo_before);
}

fn type_index(e: &Editor, name: &str) -> usize {
    e.project().unit_types.iter().position(|t| t.name == name).expect("тип есть в демо")
}

fn new_type(name: &str) -> UnitTypeDef {
    UnitTypeDef {
        name: name.into(),
        cost: 30,
        placement: Placement::Anywhere,
        health: 20.0,
        spin: std::f32::consts::TAU,
        sprite: None,
        attack: AttackDef::Direct { damage: 4.0, range: 5.0, interval: 1.0, per_turn: false, pierce: 0 },
    }
}

#[test]
fn renaming_type_moves_its_units() {
    let mut e = editor();
    let idx = type_index(&e, "Лучник");
    let mut t = e.project().unit_types[idx].clone();
    t.name = "Стрелок".into();
    e.set_unit_type(idx, t).unwrap();
    assert!(e.project().units.iter().any(|u| u.ty == "Стрелок"));
    assert!(e.project().units.iter().all(|u| u.ty != "Лучник"));
    assert!(e.problems().is_empty(), "{:?}", e.problems());
}

#[test]
fn bad_unit_type_values_are_rejected() {
    let mut e = editor();
    let idx = type_index(&e, "Лучник");
    let good = e.project().unit_types[idx].clone();
    let mut t = good.clone();
    t.health = 0.0;
    assert!(matches!(e.set_unit_type(idx, t), Err(EditError::Invalid(_))));
    let mut t = good.clone();
    t.attack = AttackDef::Direct { damage: -1.0, range: 5.0, interval: 1.0, per_turn: false, pierce: 0 };
    assert!(matches!(e.set_unit_type(idx, t), Err(EditError::Invalid(_))));
    let mut t = good.clone();
    t.name = "Мечник".into();
    assert!(matches!(e.set_unit_type(idx, t), Err(EditError::Invalid(_))), "имя должно быть уникальным");
    assert_eq!(e.project().unit_types[idx], good, "отказ ничего не меняет");
}

#[test]
fn unit_type_can_be_added_and_removed_only_when_unused() {
    let mut e = editor();
    let idx = e.add_unit_type(new_type("Пушка")).unwrap();
    assert!(e.add_unit_type(new_type("Пушка")).is_err(), "дубль имени");
    e.place_unit("Пушка", 0, 0).unwrap();
    let used = type_index(&e, "Пушка");
    assert!(matches!(e.remove_unit_type(used), Err(EditError::Invalid(_))));
    let placed = e.unit_at(0, 0).unwrap();
    e.remove_unit(placed).unwrap();
    e.remove_unit_type(used).unwrap();
    assert!(e.project().unit_types.iter().all(|t| t.name != "Пушка"));
    assert_eq!(idx, used);
}

#[test]
fn unit_spin_is_validated() {
    let mut e = editor();
    let idx = e.place_unit("Лучник", 0, 0).unwrap();
    assert!(e.set_unit_spin(idx, 1.0).is_ok());
    assert!(matches!(e.set_unit_spin(idx, f32::NAN), Err(EditError::Invalid(_))));
}

#[test]
fn bad_numbers_are_rejected_with_reason() {
    let mut e = editor();
    assert!(matches!(e.set_lives(0), Err(EditError::Invalid(_))));
}

#[test]
fn moving_unit_respects_path_and_occupancy() {
    let mut e = editor();
    let idx = e.place_unit("Лучник", 0, 0).unwrap();
    assert_eq!(e.move_unit(idx, 1, 2), Err(EditError::OnPath));
    // Тот же юнит остаётся на месте без ошибки.
    assert!(e.move_unit(idx, 0, 0).is_ok());
    assert_eq!(e.unit_at(0, 0), Some(idx));
}

#[test]
fn shrinking_grid_below_units_is_rejected() {
    let mut e = editor();
    let mut grid = e.project().grid;
    grid.cols = 2; // юнит на колонке 5 окажется за полем
    assert!(matches!(e.set_grid(grid), Err(EditError::Invalid(_))));
}

#[test]
fn removing_enemy_used_alone_in_a_wave_is_refused() {
    let mut e = editor();
    // Волна 1 состоит только из типа 0: без него она останется пустой.
    let before = e.project().clone();
    assert!(matches!(e.remove_enemy(0), Err(EditError::Invalid(_))));
    assert_eq!(e.project(), &before);
}

#[test]
fn removing_unused_enemy_shifts_references() {
    let mut e = editor();
    // Добавляем лишний тип в начало списка и удаляем его: ссылки на остальные
    // должны остаться на своих типах.
    let extra = EnemyDef {
        health: 5.0,
        speed: SpeedRule::Fixed(1.0),
        damage: 1.0,
        damage_kind: DamageKind::Physical,
        attack_interval: 1.0,
        radius: 0.3,
        sprite: None,
        ram: false,
    };
    let idx = e.add_enemy(extra).unwrap();
    let before_waves = e.project().waves.clone();
    e.remove_enemy(idx).unwrap();
    assert_eq!(e.project().waves, before_waves);
    assert!(e.problems().is_empty());
}

#[test]
fn removing_enemy_shifts_later_references_down() {
    let mut e = editor();
    // Тип 0 используется в волне 2 вместе с типом 1. Добавляем третий тип
    // и делаем так, чтобы тип 0 не был единственным в своей волне.
    let extra = EnemyDef {
        health: 5.0,
        speed: SpeedRule::Fixed(1.0),
        damage: 1.0,
        damage_kind: DamageKind::Physical,
        attack_interval: 1.0,
        radius: 0.3,
        sprite: None,
        ram: false,
    };
    e.add_enemy(extra).unwrap();
    let mut wave = e.project().waves[2].clone();
    wave.entries = vec![(1, 1.0), (2, 3.0)];
    e.set_wave(2, wave).unwrap();
    // Удаляем тип 1: тип 2 должен стать типом 1 с тем же весом.
    e.remove_enemy(1).unwrap();
    assert_eq!(e.project().waves[2].entries, vec![(1, 3.0)]);
    assert!(e.problems().is_empty(), "{:?}", e.problems());
}

#[test]
fn adding_wave_with_unknown_enemy_is_reported_by_problems() {
    let mut e = editor();
    e.add_wave(WaveDef { delay: 0.0, count: 1, interval: 1.0, entries: vec![(9, 1.0)] })
        .unwrap();
    assert!(!e.problems().is_empty());
}

#[test]
fn enemy_definition_is_validated() {
    let mut e = editor();
    let bad = EnemyDef {
        health: 0.0,
        speed: SpeedRule::Fixed(1.0),
        damage: 1.0,
        damage_kind: DamageKind::Physical,
        attack_interval: 1.0,
        radius: 0.3,
        sprite: None,
        ram: false,
    };
    assert!(matches!(e.add_enemy(bad), Err(EditError::Invalid(_))));
}

#[test]
fn path_edits_are_undoable() {
    let mut e = editor();
    let before = e.project().path.clone();
    e.set_path_point(0, Vec2::new(-2.0, 2.5)).unwrap();
    assert_ne!(e.project().path, before);
    e.undo();
    assert_eq!(e.project().path, before);
}

#[test]
fn save_and_open_roundtrip_keeps_edits() {
    let dir = std::env::temp_dir().join(format!("uw-editor-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("p.json");
    let mut e = editor();
    e.place_unit("Лучник", 0, 0).unwrap();
    e.save(&file).unwrap();
    assert!(!e.is_dirty());
    let reopened = Editor::open(&file).unwrap();
    assert_eq!(reopened.project(), e.project());
    assert!(!reopened.is_dirty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn autosave_only_when_dirty_and_file_known() {
    let dir = std::env::temp_dir().join(format!("uw-editor-auto-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("p.json");
    let mut e = editor();
    assert_eq!(e.autosave().unwrap(), None, "без файла автосохранения нет");
    e.save(&file).unwrap();
    assert_eq!(e.autosave().unwrap(), None, "без изменений автосохранения нет");
    e.place_unit("Лучник", 0, 0).unwrap();
    assert!(e.autosave().unwrap().is_some());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn economy_values_are_validated() {
    let mut e = editor();
    let ok = EconomyDef { starting_gold: 50 };
    assert!(e.set_economy(ok).is_ok());
    assert_eq!(e.project().economy, ok);
    assert!(matches!(
        e.set_economy(EconomyDef { starting_gold: -1, ..ok }),
        Err(EditError::Invalid(_))
    ));
}

#[test]
fn coin_settings_are_validated_and_can_be_switched_off() {
    let mut e = editor();
    let good = CoinDef { interval: 1.0, value: 3, fall_speed: 0.5, x_min: 0.0, x_max: 8.0, spawn_y: -0.5, despawn_y: 4.5 };
    assert!(e.set_coins(Some(good)).is_ok());
    assert!(matches!(
        e.set_coins(Some(CoinDef { x_min: 5.0, x_max: 1.0, ..good })),
        Err(EditError::Invalid(_))
    ));
    assert!(matches!(
        e.set_coins(Some(CoinDef { despawn_y: -1.0, ..good })),
        Err(EditError::Invalid(_))
    ));
    assert!(e.set_coins(None).is_ok());
    assert!(e.project().coins.is_none());
}
