//! Правила картинок в редакторе: проверка сетки кадров, отмена, картинка вида юнита.

use uw_engine::editor::{EditError, Editor};
use uw_engine::project::{demo_project, UnitTypeDef};
use uw_engine::sim::components::SpriteDef;

fn sprite(cols: u32, rows: u32, frames: u32) -> SpriteDef {
    SpriteDef {
        clips: Default::default(),
        file: "assets/test.png".into(),
        cols,
        rows,
        frames,
        fps: 6.0,
        size: 0.8,
    }
}

#[test]
fn frames_cannot_exceed_grid_cells() {
    let mut e = Editor::new(demo_project());
    let before = e.project().enemies[0].sprite.clone();
    let r = e.set_enemy_sprite(0, Some(sprite(2, 1, 3)));
    assert!(matches!(r, Err(EditError::Invalid(_))), "got {r:?}");
    assert_eq!(e.project().enemies[0].sprite, before, "rejected edit must not change the project");
}

#[test]
fn empty_file_and_zero_grid_are_rejected() {
    let mut e = Editor::new(demo_project());
    let mut s = sprite(1, 1, 1);
    s.file = "  ".into();
    assert!(e.set_enemy_sprite(0, Some(s)).is_err());
    let mut bad = unit_type(&e, "Лучник");
    bad.sprite = Some(sprite(0, 1, 1));
    assert!(e.set_unit_type(type_index(&e, "Лучник"), bad).is_err());
}

#[test]
fn enemy_sprite_can_be_set_and_undone() {
    let mut e = Editor::new(demo_project());
    let original = e.project().enemies[1].sprite.clone();
    e.set_enemy_sprite(1, None).unwrap();
    assert!(e.project().enemies[1].sprite.is_none());
    assert!(e.undo());
    assert_eq!(e.project().enemies[1].sprite, original);
}

#[test]
fn unit_type_sprite_is_per_type() {
    let mut e = Editor::new(demo_project());
    let index = type_index(&e, "Мечник");
    let other_before = unit_type(&e, "Лучник").sprite;
    let mut t = unit_type(&e, "Мечник");
    t.sprite = Some(sprite(1, 1, 1));
    e.set_unit_type(index, t).unwrap();
    assert!(unit_type(&e, "Мечник").sprite.is_some());
    assert_eq!(unit_type(&e, "Лучник").sprite, other_before, "archer sprite must not change");
    let mut t = unit_type(&e, "Мечник");
    t.sprite = None;
    e.set_unit_type(index, t).unwrap();
    assert!(unit_type(&e, "Мечник").sprite.is_none());
}

fn type_index(e: &Editor, name: &str) -> usize {
    e.project().unit_types.iter().position(|t| t.name == name).expect("тип есть в демо")
}

fn unit_type(e: &Editor, name: &str) -> UnitTypeDef {
    e.project().unit_types[type_index(e, name)].clone()
}

#[test]
fn missing_enemy_index_is_reported() {
    let mut e = Editor::new(demo_project());
    assert_eq!(e.set_enemy_sprite(99, None), Err(EditError::NoSuchItem));
}
