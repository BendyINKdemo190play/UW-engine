//! Демо-проект: должен проходить проверку, собираться и выигрываться детерминированно.

use uw_engine::project::{demo_project, ProjectDef, ValidationError};
use uw_engine::sim::Status;

const DT: f32 = 1.0 / 60.0;

#[test]
fn demo_project_is_valid() {
    assert!(demo_project().validate().is_empty());
}

#[test]
fn demo_project_is_won_deterministically() {
    let run = || {
        let mut sim = demo_project().build().expect("проект собирается");
        sim.run(60 * 120, DT);
        (sim.status, sim.lives, sim.wallet.balance(uw_engine::sim::components::CurrencyId(0)))
    };
    let first = run();
    assert_eq!(first, run(), "две сборки с одним seed должны совпадать");
    assert_eq!(first.0, Status::Won, "результат: {first:?}");
}

#[test]
fn validation_reports_all_problems_at_once() {
    let mut p: ProjectDef = demo_project();
    p.name = "  ".into();
    p.lives = 0;
    p.enemies.clear();
    p.units.push(uw_engine::project::UnitDef {
        ty: "Лучник".into(),
        col: 99,
        row: 0,
        spin: 1.0,
    });
    let errs = p.validate();
    assert!(errs.contains(&ValidationError::EmptyName));
    assert!(errs.contains(&ValidationError::NonPositiveLives));
    assert!(errs.contains(&ValidationError::NoEnemies));
    assert!(errs.iter().any(|e| matches!(e, ValidationError::UnitOutOfGrid { .. })));
    assert!(p.build().is_err());
}

#[test]
fn wave_pointing_to_missing_enemy_is_reported() {
    use uw_engine::project::WaveDef;
    let mut p = demo_project();
    p.waves.push(WaveDef { delay: 0.0, count: 1, interval: 1.0, entries: vec![(42, 1.0)] });
    assert!(p.validate().iter().any(|e| matches!(e, ValidationError::UnknownEnemyType { enemy: 42, .. })));
}
