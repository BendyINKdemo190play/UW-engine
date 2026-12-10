//! Менеджер ресурсов: где файл используется, переименование с обновлением ссылок, удаление.

use std::path::PathBuf;

use uw_engine::editor::{EditError, Editor};
use uw_engine::project::demo_project;

/// Временная папка проекта: демо сохранено как demo.json, картинки противника лежат в assets.
fn project_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("uw-assets-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    let demo_assets = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/demo");
    std::fs::copy(format!("{demo_assets}/enemy.png"), dir.join("assets/enemy.png")).unwrap();
    dir
}

fn saved_editor(dir: &PathBuf) -> Editor {
    let mut e = Editor::new(demo_project());
    e.save(&dir.join("demo.json")).unwrap();
    e
}

#[test]
fn uses_list_sprites_and_sounds() {
    let e = Editor::new(demo_project());
    assert!(!e.asset_uses("assets/enemy.png").is_empty());
    assert!(e.asset_uses("assets/nothing.png").is_empty());
    assert!(e.asset_uses("assets/shot.wav").iter().any(|u| u.starts_with("звук")));
}

#[test]
fn rename_moves_file_and_updates_references() {
    let dir = project_dir("rename");
    let mut e = saved_editor(&dir);
    e.rename_asset("assets/enemy.png", "slime.png").unwrap();
    assert!(dir.join("assets/slime.png").exists());
    assert!(!dir.join("assets/enemy.png").exists());
    assert!(e.asset_uses("assets/enemy.png").is_empty());
    assert!(!e.asset_uses("assets/slime.png").is_empty());
    assert!(e.is_dirty());
    assert!(!e.can_undo(), "переименование очищает историю, иначе отмена разойдётся с диском");
}

#[test]
fn rename_refuses_taken_or_bad_names() {
    let dir = project_dir("bad-names");
    std::fs::write(dir.join("assets/taken.png"), b"x").unwrap();
    let mut e = saved_editor(&dir);
    assert!(matches!(e.rename_asset("assets/enemy.png", "taken.png"), Err(EditError::Invalid(_))));
    assert!(matches!(e.rename_asset("assets/enemy.png", "a/b.png"), Err(EditError::Invalid(_))));
    assert!(matches!(e.rename_asset("assets/enemy.png", "  "), Err(EditError::Invalid(_))));
    assert!(dir.join("assets/enemy.png").exists(), "ошибочное переименование не трогает файл");
}

#[test]
fn delete_refuses_used_and_removes_unused() {
    let dir = project_dir("delete");
    std::fs::write(dir.join("assets/junk.png"), b"x").unwrap();
    let mut e = saved_editor(&dir);
    assert!(matches!(e.delete_asset("assets/enemy.png"), Err(EditError::Invalid(_))));
    assert!(dir.join("assets/enemy.png").exists());
    e.delete_asset("assets/junk.png").unwrap();
    assert!(!dir.join("assets/junk.png").exists());
}

#[test]
fn file_ops_need_saved_project() {
    let mut e = Editor::new(demo_project());
    assert!(matches!(e.rename_asset("assets/enemy.png", "x.png"), Err(EditError::Invalid(_))));
    assert!(matches!(e.delete_asset("assets/junk.png"), Err(EditError::Invalid(_))));
}
