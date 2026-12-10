//! Правила скорости противников: проверка в модели редактора и в проекте.

use uw_engine::editor::{EditError, Editor};
use uw_engine::project::{demo_project, ValidationError};
use uw_engine::sim::content::{EnemyDef, SpeedRule};

fn enemy_with(speed: SpeedRule) -> EnemyDef {
    let mut e = demo_project().enemies[0].clone();
    e.speed = speed;
    e
}

#[test]
fn editor_accepts_valid_rules_of_every_kind() {
    let mut e = Editor::new(demo_project());
    assert!(e.set_enemy(0, enemy_with(SpeedRule::Fixed(2.0))).is_ok());
    assert!(e.set_enemy(0, enemy_with(SpeedRule::Range { min: 1.0, max: 2.0 })).is_ok());
    assert!(e.set_enemy(0, enemy_with(SpeedRule::List(vec![1.0, 1.5]))).is_ok());
    assert!(e.set_enemy(0, enemy_with(SpeedRule::Weighted(vec![(1.0, 0.0), (2.0, 3.0)]))).is_ok());
}

#[test]
fn editor_rejects_bad_rules_and_keeps_project() {
    let mut e = Editor::new(demo_project());
    let before = e.project().enemies[0].speed.clone();
    let bad = [
        SpeedRule::Fixed(0.0),
        SpeedRule::Fixed(f32::NAN),
        SpeedRule::Range { min: 2.0, max: 1.0 },
        SpeedRule::Range { min: 0.0, max: 1.0 },
        SpeedRule::List(vec![]),
        SpeedRule::List(vec![1.0, -2.0]),
        SpeedRule::Weighted(vec![]),
        SpeedRule::Weighted(vec![(1.0, 0.0)]),
        SpeedRule::Weighted(vec![(1.0, -1.0)]),
    ];
    for rule in bad {
        let r = e.set_enemy(0, enemy_with(rule.clone()));
        assert!(matches!(r, Err(EditError::Invalid(_))), "{rule:?} gave {r:?}");
    }
    assert_eq!(e.project().enemies[0].speed, before);
}

#[test]
fn validate_reports_bad_speed_in_file() {
    let mut p = demo_project();
    p.enemies[1].speed = SpeedRule::List(vec![]);
    let errs = p.validate();
    assert!(
        errs.iter().any(|e| matches!(e, ValidationError::BadSpeed { index: 1, .. })),
        "{errs:?}"
    );
    assert!(errs.iter().any(|e| e.message().contains("список скоростей пуст")));
}

#[test]
fn demo_speeds_are_valid() {
    for e in demo_project().enemies {
        assert!(e.speed.problem().is_none(), "{:?}", e.speed);
    }
}
