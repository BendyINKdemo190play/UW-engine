//! Сохранение и загрузка проекта.
//!
//! Запись атомарная: сначала во временный файл, затем переименование.
//! Так авария во время записи не портит существующий проект.
//! Автосохранение пишет рядом файл `<имя>.autosave.json`; при восстановлении
//! после сбоя он используется, если основной файл повреждён.

use super::ProjectDef;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum StorageError {
    Io(io::Error),
    Parse(String),
    Invalid(Vec<super::ValidationError>),
}

impl From<io::Error> for StorageError {
    fn from(e: io::Error) -> Self {
        StorageError::Io(e)
    }
}

/// Путь к файлу автосохранения рядом с основным файлом.
pub fn autosave_path(project_path: &Path) -> PathBuf {
    let mut name = project_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project".to_string());
    name.push_str(".autosave.json");
    project_path.with_file_name(name)
}

/// Атомарная запись: временный файл, затем переименование поверх целевого.
pub fn write_atomic(path: &Path, contents: &str) -> io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, contents)?;
    fs::rename(&tmp, path)
}

pub fn save(project: &ProjectDef, path: &Path) -> Result<(), StorageError> {
    let text = serde_json::to_string_pretty(project)
        .map_err(|e| StorageError::Parse(e.to_string()))?;
    write_atomic(path, &text)?;
    Ok(())
}

/// Автосохранение: пишет в отдельный файл, не трогая основной.
pub fn autosave(project: &ProjectDef, project_path: &Path) -> Result<PathBuf, StorageError> {
    let target = autosave_path(project_path);
    let text = serde_json::to_string_pretty(project)
        .map_err(|e| StorageError::Parse(e.to_string()))?;
    write_atomic(&target, &text)?;
    Ok(target)
}

/// Загрузка и разбор файла. Проверка смысла (`validate`) выполняется отдельно.
pub fn load(path: &Path) -> Result<ProjectDef, StorageError> {
    let text = fs::read_to_string(path)?;
    serde_json::from_str(&text).map_err(|e| StorageError::Parse(e.to_string()))
}

/// Загрузка с восстановлением: если основной файл не читается, пробует автосохранение.
/// Возвращает проект и флаг, восстановлен ли он из автосохранения.
pub fn load_with_recovery(path: &Path) -> Result<(ProjectDef, bool), StorageError> {
    match load(path) {
        Ok(p) => Ok((p, false)),
        Err(main_err) => {
            let auto = autosave_path(path);
            if auto.exists() {
                if let Ok(p) = load(&auto) {
                    return Ok((p, true));
                }
            }
            Err(main_err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::demo_project;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("uw-test-{tag}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn save_then_load_roundtrip() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("demo.json");
        let p = demo_project();
        save(&p, &path).unwrap();
        assert_eq!(load(&path).unwrap(), p);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupted_main_file_recovers_from_autosave() {
        let dir = temp_dir("recovery");
        let path = dir.join("demo.json");
        let p = demo_project();
        save(&p, &path).unwrap();
        autosave(&p, &path).unwrap();
        fs::write(&path, "{ это не json").unwrap();
        let (loaded, recovered) = load_with_recovery(&path).unwrap();
        assert!(recovered);
        assert_eq!(loaded, p);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn autosave_does_not_touch_main_file() {
        let dir = temp_dir("autosave");
        let path = dir.join("demo.json");
        let p = demo_project();
        save(&p, &path).unwrap();
        let before = fs::read_to_string(&path).unwrap();
        let mut changed = p.clone();
        changed.name = "Другое".into();
        autosave(&changed, &path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        let _ = fs::remove_dir_all(dir);
    }
}
