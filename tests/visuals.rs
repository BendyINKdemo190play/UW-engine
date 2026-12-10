//! Оформление поля: фон, картинки клеток и украшения.

use uw_engine::editor::Editor;
use uw_engine::project::{demo_project, scene_bounds, DecorDef, ProjectDef, RectDef, ValidationError, VisualsDef};

fn decor(w: f32, h: f32) -> DecorDef {
    DecorDef { file: "assets/castle.png".into(), x: 10.0, y: 0.0, w, h }
}

#[test]
fn old_project_without_visuals_loads_with_defaults() {
    let json = serde_json::to_string(&demo_project()).unwrap();
    assert!(!json.contains("visuals"), "пустое оформление не пишется в файл");
    let back: ProjectDef = serde_json::from_str(&json).unwrap();
    assert!(back.visuals.is_empty());
}

#[test]
fn visuals_roundtrip_through_json() {
    let mut p = demo_project();
    p.visuals = VisualsDef {
        background: Some("assets/bg.png".into()),
        area: Some(RectDef { x: -3.0, y: -1.0, w: 14.0, h: 8.0 }),
        cell_even: Some("assets/a.png".into()),
        cell_odd: None,
        decor: vec![decor(3.0, 4.0)],
    };
    let json = serde_json::to_string(&p).unwrap();
    let back: ProjectDef = serde_json::from_str(&json).unwrap();
    assert_eq!(back.visuals, p.visuals);
}

#[test]
fn bad_decor_size_is_reported_by_validation() {
    let mut p = demo_project();
    p.visuals.decor = vec![decor(0.0, 2.0)];
    assert!(p.validate().iter().any(|e| matches!(e, ValidationError::BadVisuals { .. })));
}

#[test]
fn editor_refuses_bad_visuals_and_cleans_empty_names() {
    let mut e = Editor::new(demo_project());
    let bad = VisualsDef { decor: vec![decor(2.0, -1.0)], ..Default::default() };
    assert!(e.set_visuals(bad).is_err());
    assert!(e.project().visuals.is_empty(), "отказ не меняет проект");

    let spaces = VisualsDef { background: Some("   ".into()), ..Default::default() };
    e.set_visuals(spaces).unwrap();
    assert_eq!(e.project().visuals.background, None);
}

#[test]
fn set_visuals_can_be_undone() {
    let mut e = Editor::new(demo_project());
    let v = VisualsDef { background: Some("assets/bg.png".into()), ..Default::default() };
    e.set_visuals(v).unwrap();
    assert_eq!(e.project().visuals.background.as_deref(), Some("assets/bg.png"));
    e.undo();
    assert!(e.project().visuals.is_empty());
}

#[test]
fn scene_bounds_grow_to_include_decor_and_area() {
    let p = demo_project();
    let (min, max) = scene_bounds(&p.grid, &p.visuals);
    assert_eq!(min.x, p.grid.origin.x);
    assert_eq!(max.x, p.grid.origin.x + p.grid.cols as f32 * p.grid.cell_size);

    let mut v = VisualsDef::default();
    v.decor.push(DecorDef { file: "a.png".into(), x: 20.0, y: -5.0, w: 2.0, h: 3.0 });
    let (min, max) = scene_bounds(&p.grid, &v);
    assert_eq!(max.x, 22.0, "украшение справа расширяет сцену");
    assert_eq!(min.y, -5.0, "украшение сверху расширяет сцену");
}

#[test]
fn resource_manager_sees_visual_files() {
    let mut p = demo_project();
    p.visuals = VisualsDef {
        background: Some("assets/bg.png".into()),
        cell_odd: Some("assets/tile.png".into()),
        decor: vec![DecorDef { file: "assets/bg.png".into(), x: 0.0, y: 0.0, w: 1.0, h: 1.0 }],
        ..Default::default()
    };
    // Файл фона используется дважды: фоном и украшением.
    assert_eq!(p.asset_uses("assets/bg.png").len(), 2);
    assert_eq!(p.asset_uses("assets/tile.png").len(), 1);
    assert!(p.asset_uses("assets/unused.png").is_empty());

    let n = p.rename_asset("assets/bg.png", "assets/sky.png");
    assert_eq!(n, 2);
    assert_eq!(p.visuals.background.as_deref(), Some("assets/sky.png"));
    assert_eq!(p.visuals.decor[0].file, "assets/sky.png");
}
