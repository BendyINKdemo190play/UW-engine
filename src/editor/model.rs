//! Модель редактора: правки проекта с отменой и повтором.
//!
//! Все изменения проходят через `Editor::apply`. Он сохраняет снимок до правки,
//! откатывает проект при ошибке и добавляет шаг в историю. Поэтому интерфейс
//! может не думать об отмене, а тесты проверяют правила проекта напрямую.

use std::path::{Path, PathBuf};

use crate::core::{Cell, CellRule, Grid};
use crate::geometry::Vec2;
use crate::project::{storage, CoinDef, EconomyDef, GridDef, LogicGraph, Link, Node, NodeKind, Placement, ProjectDef, SoundsDef, UnitDef, UnitTypeDef, ValidationError, VisualsDef, WaveDef};
use crate::sim::components::SpriteDef;
use crate::sim::content::EnemyDef;

/// Сколько шагов отмены хранить.
const HISTORY_LIMIT: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub enum EditError {
    OutOfBounds,
    /// Клетка лежит на дорожке: юниты туда не ставятся.
    OnPath,
    /// Клетка уже занята солидным юнитом.
    Occupied,
    /// Тип юнита ставится только на дорожку, а клетка не дорожка.
    NotOnPath,
    NoSuchItem,
    /// Значение не проходит проверку; текст объясняет почему.
    Invalid(String),
}

pub struct Editor {
    project: ProjectDef,
    undo: Vec<ProjectDef>,
    redo: Vec<ProjectDef>,
    file: Option<PathBuf>,
    dirty: bool,
}

impl Editor {
    pub fn new(project: ProjectDef) -> Self {
        Self {
            project,
            undo: Vec::new(),
            redo: Vec::new(),
            file: None,
            dirty: false,
        }
    }

    /// Открывает файл. Если основной файл повреждён, восстанавливает автосохранение
    /// и помечает проект как изменённый, чтобы его не потерять.
    pub fn open(path: &Path) -> Result<Self, storage::StorageError> {
        let (project, recovered) = storage::load_with_recovery(path)?;
        let mut e = Self::new(project);
        e.file = Some(path.to_path_buf());
        e.dirty = recovered;
        Ok(e)
    }

    pub fn project(&self) -> &ProjectDef {
        &self.project
    }

    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn problems(&self) -> Vec<ValidationError> {
        self.project.validate()
    }

    /// Единая точка правок. Откат при ошибке, история при успехе.
    pub fn apply<T>(
        &mut self,
        edit: impl FnOnce(&mut ProjectDef) -> Result<T, EditError>,
    ) -> Result<T, EditError> {
        let before = self.project.clone();
        match edit(&mut self.project) {
            Ok(value) => {
                self.undo.push(before);
                if self.undo.len() > HISTORY_LIMIT {
                    self.undo.remove(0);
                }
                self.redo.clear();
                self.dirty = true;
                Ok(value)
            }
            Err(e) => {
                self.project = before;
                Err(e)
            }
        }
    }

    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(prev) => {
                let current = std::mem::replace(&mut self.project, prev);
                self.redo.push(current);
                self.dirty = true;
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(next) => {
                let current = std::mem::replace(&mut self.project, next);
                self.undo.push(current);
                self.dirty = true;
                true
            }
            None => false,
        }
    }

    pub fn save(&mut self, path: &Path) -> Result<(), storage::StorageError> {
        storage::save(&self.project, path)?;
        self.file = Some(path.to_path_buf());
        self.dirty = false;
        Ok(())
    }

    /// Автосохранение рядом с файлом. Без файла ничего не делает.
    pub fn autosave(&self) -> Result<Option<PathBuf>, storage::StorageError> {
        match &self.file {
            Some(f) if self.dirty => storage::autosave(&self.project, f).map(Some),
            _ => Ok(None),
        }
    }

    // ----- Поле и размещение юнитов -----

    /// Поле с правилами: клетки у дорожки закрыты, занятые юнитами отмечены.
    pub fn grid(&self) -> Grid {
        let mut grid = self.project.terrain_grid();
        for (i, u) in self.project.units.iter().enumerate() {
            let (col, row) = unit_cell(u);
            let _ = grid.place(i as u64, Cell { col, row }, true);
        }
        grid
    }

    /// Тип юнита по имени.
    pub fn unit_type(&self, name: &str) -> Option<&UnitTypeDef> {
        self.project.unit_types.iter().find(|t| t.name == name)
    }

    /// Можно ли поставить юнит данного типа в клетку. Не меняет проект.
    /// Правило берётся из типа: вне дорожки, только на дорожке или где угодно.
    pub fn can_place_unit(&self, ty: &str, col: u32, row: u32) -> Result<(), EditError> {
        let def = self
            .unit_type(ty)
            .ok_or_else(|| EditError::Invalid(format!("нет типа юнита «{ty}»")))?;
        let g = &self.project.grid;
        if col >= g.cols || row >= g.rows {
            return Err(EditError::OutOfBounds);
        }
        let cell = Cell { col, row };
        let grid = self.grid();
        let on_path = grid.rule(cell) == Some(CellRule::Path);
        if def.placement == Placement::OnPath && !on_path {
            return Err(EditError::NotOnPath);
        }
        let allow_path = def.placement != Placement::OffPath;
        grid.can_place_as(u64::MAX, cell, true, allow_path)
            .map_err(|e| match e {
                crate::core::PlaceError::OutOfBounds => EditError::OutOfBounds,
                crate::core::PlaceError::NotBuildable => EditError::OnPath,
                crate::core::PlaceError::Occupied => EditError::Occupied,
            })
    }

    /// Ставит юнит типа `ty`. Вращение берётся из типа.
    pub fn place_unit(&mut self, ty: &str, col: u32, row: u32) -> Result<usize, EditError> {
        self.can_place_unit(ty, col, row)?;
        let ty = ty.to_string();
        self.apply(|p| {
            let spin = p
                .unit_types
                .iter()
                .find(|t| t.name == ty)
                .map_or(std::f32::consts::TAU, |t| t.spin);
            p.units.push(UnitDef { ty: ty.clone(), col, row, spin });
            Ok(p.units.len() - 1)
        })
    }

    /// Индекс юнита в клетке, если там есть юнит.
    pub fn unit_at(&self, col: u32, row: u32) -> Option<usize> {
        self.project
            .units
            .iter()
            .position(|u| unit_cell(u) == (col, row))
    }

    pub fn remove_unit(&mut self, index: usize) -> Result<(), EditError> {
        self.apply(|p| {
            if index >= p.units.len() {
                return Err(EditError::NoSuchItem);
            }
            p.units.remove(index);
            Ok(())
        })
    }

    /// Перемещает юнит на другую клетку с теми же проверками, что и при размещении.
    pub fn move_unit(&mut self, index: usize, col: u32, row: u32) -> Result<(), EditError> {
        let Some(current) = self.project.units.get(index) else {
            return Err(EditError::NoSuchItem);
        };
        if unit_cell(current) != (col, row) {
            let ty = current.ty.clone();
            self.can_place_unit(&ty, col, row)?;
        }
        self.apply(|p| {
            set_unit_cell(&mut p.units[index], col, row);
            Ok(())
        })
    }

    pub fn set_unit_spin(&mut self, index: usize, spin: f32) -> Result<(), EditError> {
        check_finite(spin, "скорость вращения")?;
        self.apply(|p| {
            let u = p.units.get_mut(index).ok_or(EditError::NoSuchItem)?;
            u.spin = spin;
            Ok(())
        })
    }

    // ----- Типы юнитов -----

    /// Добавляет тип юнита. Имя должно быть уникальным.
    pub fn add_unit_type(&mut self, def: UnitTypeDef) -> Result<usize, EditError> {
        check_unit_type(&def)?;
        self.apply(|p| {
            if p.unit_types.iter().any(|t| t.name == def.name) {
                return Err(EditError::Invalid(format!("тип «{}» уже есть", def.name)));
            }
            p.unit_types.push(def.clone());
            Ok(p.unit_types.len() - 1)
        })
    }

    /// Меняет тип юнита целиком. Новое имя переносится на все юниты этого типа.
    pub fn set_unit_type(&mut self, index: usize, def: UnitTypeDef) -> Result<(), EditError> {
        check_unit_type(&def)?;
        self.apply(|p| {
            let old = p.unit_types.get(index).ok_or(EditError::NoSuchItem)?.name.clone();
            if p.unit_types.iter().enumerate().any(|(i, t)| i != index && t.name == def.name) {
                return Err(EditError::Invalid(format!("тип «{}» уже есть", def.name)));
            }
            for u in p.units.iter_mut().filter(|u| u.ty == old) {
                u.ty = def.name.clone();
            }
            p.unit_types[index] = def.clone();
            Ok(())
        })
    }

    /// Удаляет тип юнита. Отказ, пока на поле стоят юниты этого типа.
    pub fn remove_unit_type(&mut self, index: usize) -> Result<(), EditError> {
        self.apply(|p| {
            let name = p.unit_types.get(index).ok_or(EditError::NoSuchItem)?.name.clone();
            let used = p.units.iter().filter(|u| u.ty == name).count();
            if used > 0 {
                return Err(EditError::Invalid(format!(
                    "тип «{name}» нельзя удалить: на поле стоит юнитов: {used}. Сначала уберите их"
                )));
            }
            p.unit_types.remove(index);
            Ok(())
        })
    }

    // ----- Дорожка -----

    pub fn set_path_point(&mut self, index: usize, point: Vec2) -> Result<(), EditError> {
        check_finite(point.x, "координата X")?;
        check_finite(point.y, "координата Y")?;
        self.apply(|p| {
            let slot = p.path.get_mut(index).ok_or(EditError::NoSuchItem)?;
            *slot = point;
            Ok(())
        })
    }

    pub fn add_path_point(&mut self, point: Vec2) -> Result<usize, EditError> {
        check_finite(point.x, "координата X")?;
        check_finite(point.y, "координата Y")?;
        self.apply(|p| {
            p.path.push(point);
            Ok(p.path.len() - 1)
        })
    }

    /// Дорожка короче двух точек не проходит проверку; здесь правка разрешена,
    /// чтобы её можно было перестроить по шагам. Проверка — в `problems`.
    pub fn remove_path_point(&mut self, index: usize) -> Result<(), EditError> {
        self.apply(|p| {
            if index >= p.path.len() {
                return Err(EditError::NoSuchItem);
            }
            p.path.remove(index);
            Ok(())
        })
    }

    // ----- Противники -----

    pub fn add_enemy(&mut self, def: EnemyDef) -> Result<usize, EditError> {
        check_enemy(&def)?;
        self.apply(|p| {
            p.enemies.push(def);
            Ok(p.enemies.len() - 1)
        })
    }

    pub fn set_enemy(&mut self, index: usize, def: EnemyDef) -> Result<(), EditError> {
        check_enemy(&def)?;
        self.apply(|p| {
            let slot = p.enemies.get_mut(index).ok_or(EditError::NoSuchItem)?;
            *slot = def;
            Ok(())
        })
    }

    /// Граф логики (только для чтения: правки идут через функции ниже).
    pub fn logic(&self) -> &LogicGraph {
        &self.project.logic
    }

    /// Записывает граф, если в нём нет ошибок структуры (связи, циклы, повторы).
    /// Настройки блоков здесь не проверяются: во время правки они могут быть неполными,
    /// а проверка проекта покажет их при сохранении и запуске.
    fn commit_logic(&mut self, graph: LogicGraph) -> Result<(), EditError> {
        if let Some(reason) = graph.structure_problems().into_iter().next() {
            return Err(EditError::Invalid(reason));
        }
        self.apply(|p| {
            p.logic = graph.clone();
            Ok(())
        })
    }

    /// Добавляет блок в точку (`x`, `y`). Возвращает его номер.
    pub fn add_logic_node(&mut self, kind: NodeKind, x: f32, y: f32) -> Result<u32, EditError> {
        let mut g = self.project.logic.clone();
        let id = g.nodes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
        g.nodes.push(Node { id, x, y, kind });
        self.commit_logic(g)?;
        Ok(id)
    }

    /// Удаляет блок и все его связи.
    pub fn remove_logic_node(&mut self, id: u32) -> Result<(), EditError> {
        let mut g = self.project.logic.clone();
        if !g.nodes.iter().any(|n| n.id == id) {
            return Err(EditError::NoSuchItem);
        }
        g.nodes.retain(|n| n.id != id);
        g.links.retain(|l| l.from != id && l.to != id);
        self.commit_logic(g)
    }

    /// Меняет настройки блока; вид блока (событие, проверка, действие) остаётся прежним.
    pub fn set_logic_kind(&mut self, id: u32, kind: NodeKind) -> Result<(), EditError> {
        let mut g = self.project.logic.clone();
        let node = g.nodes.iter_mut().find(|n| n.id == id).ok_or(EditError::NoSuchItem)?;
        node.kind = kind;
        self.commit_logic(g)
    }

    /// Сдвигает блок. Для перетаскивания мышью редактор сам собирает движение
    /// и вызывает эту функцию один раз, когда кнопка отпущена.
    pub fn move_logic_node(&mut self, id: u32, x: f32, y: f32) -> Result<(), EditError> {
        let mut g = self.project.logic.clone();
        let node = g.nodes.iter_mut().find(|n| n.id == id).ok_or(EditError::NoSuchItem)?;
        node.x = x;
        node.y = y;
        self.commit_logic(g)
    }

    /// Соединяет выход `port` блока `from` со входом блока `to`. Старая связь с того же выхода заменяется.
    pub fn link_logic(&mut self, from: u32, port: u8, to: u32) -> Result<(), EditError> {
        let mut g = self.project.logic.clone();
        g.links.retain(|l| !(l.from == from && l.port == port));
        g.links.push(Link { from, port, to });
        self.commit_logic(g)
    }

    /// Убирает связь с выхода `port` блока `from`.
    pub fn unlink_logic(&mut self, from: u32, port: u8) -> Result<(), EditError> {
        let mut g = self.project.logic.clone();
        let before = g.links.len();
        g.links.retain(|l| !(l.from == from && l.port == port));
        if g.links.len() == before {
            return Err(EditError::NoSuchItem);
        }
        self.commit_logic(g)
    }

    /// Где используется файл проекта (пусто — нигде).
    pub fn asset_uses(&self, path: &str) -> Vec<String> {
        self.project.asset_uses(path)
    }

    /// Переименовывает файл в папке `assets` и все ссылки на него.
    /// Переименование не отменяется: история правок очищается, проект помечается изменённым.
    pub fn rename_asset(&mut self, from: &str, to: &str) -> Result<(), EditError> {
        let dir = self.asset_dir()?;
        let to = to.trim();
        if to.is_empty() || to.contains(['/', '\\']) || to.starts_with('.') {
            return Err(EditError::Invalid("имя файла не может быть пустым, содержать / или начинаться с точки".into()));
        }
        let to_rel = format!("assets/{to}");
        if to_rel == from {
            return Ok(());
        }
        if dir.join(&to_rel).exists() {
            return Err(EditError::Invalid("файл с таким именем уже есть".into()));
        }
        std::fs::rename(dir.join(from), dir.join(&to_rel))
            .map_err(|e| EditError::Invalid(format!("не удалось переименовать файл: {e}")))?;
        self.project.rename_asset(from, &to_rel);
        self.undo.clear();
        self.redo.clear();
        self.dirty = true;
        Ok(())
    }

    /// Удаляет файл из `assets`, если ни одна часть проекта на него не ссылается.
    pub fn delete_asset(&mut self, path: &str) -> Result<(), EditError> {
        if !self.project.asset_uses(path).is_empty() {
            return Err(EditError::Invalid("файл используется в проекте, сначала уберите ссылку".into()));
        }
        let dir = self.asset_dir()?;
        std::fs::remove_file(dir.join(path))
            .map_err(|e| EditError::Invalid(format!("не удалось удалить файл: {e}")))
    }

    /// Папка проекта; без сохранённого файла переименовывать и удалять нечего.
    fn asset_dir(&self) -> Result<PathBuf, EditError> {
        self.file
            .as_deref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
            .ok_or_else(|| EditError::Invalid("сначала сохраните проект: ресурсы лежат рядом с ним".into()))
    }

    /// Звуки: файлы для событий и громкость.
    pub fn set_sounds(&mut self, sounds: SoundsDef) -> Result<(), EditError> {
        if !(0.0..=1.0).contains(&sounds.volume) {
            return Err(EditError::Invalid("громкость звуков должна быть от 0 до 1".into()));
        }
        if sounds.files().any(|f| f.trim().is_empty()) {
            return Err(EditError::Invalid("не указано имя файла звука".into()));
        }
        self.apply(|p| {
            p.sounds = sounds.clone();
            Ok(())
        })
    }

    /// Оформление поля целиком: фон, картинки клеток и украшения.
    /// Пустая строка у картинки означает «не задано».
    pub fn set_visuals(&mut self, visuals: VisualsDef) -> Result<(), EditError> {
        let mut v = visuals;
        for slot in [&mut v.background, &mut v.cell_even, &mut v.cell_odd] {
            if slot.as_deref().is_some_and(|f| f.trim().is_empty()) {
                *slot = None;
            }
        }
        if let Some(reason) = v.problem() {
            return Err(EditError::Invalid(reason));
        }
        self.apply(|p| {
            p.visuals = v.clone();
            Ok(())
        })
    }

    /// Картинка противника (`None` — рисуется фигура).
    pub fn set_enemy_sprite(&mut self, index: usize, sprite: Option<SpriteDef>) -> Result<(), EditError> {
        if let Some(s) = &sprite {
            check_sprite(s)?;
        }
        self.apply(|p| {
            let slot = p.enemies.get_mut(index).ok_or(EditError::NoSuchItem)?;
            slot.sprite = sprite.clone();
            Ok(())
        })
    }

    /// Удаляет тип противника. Ссылки в волнах сдвигаются, чтобы не указывать
    /// на чужих противников. Если волна после этого останется без противников,
    /// удаление отклоняется: молча потерять волну хуже, чем получить отказ с причиной.
    pub fn remove_enemy(&mut self, index: usize) -> Result<(), EditError> {
        self.apply(|p| {
            if index >= p.enemies.len() {
                return Err(EditError::NoSuchItem);
            }
            let mut waves = p.waves.clone();
            for wave in &mut waves {
                wave.entries = wave
                    .entries
                    .iter()
                    .filter(|(i, _)| *i != index)
                    .map(|&(i, w)| (if i > index { i - 1 } else { i }, w))
                    .collect();
            }
            if let Some(n) = waves
                .iter()
                .position(|w| w.count > 0 && w.entries.is_empty())
            {
                return Err(EditError::Invalid(format!(
                    "тип нельзя удалить: в волне {} не останется противников. Сначала поменяйте её состав",
                    n + 1
                )));
            }
            p.enemies.remove(index);
            p.waves = waves;
            Ok(())
        })
    }

    // ----- Волны -----

    pub fn add_wave(&mut self, wave: WaveDef) -> Result<usize, EditError> {
        check_wave(&wave)?;
        self.apply(|p| {
            p.waves.push(wave);
            Ok(p.waves.len() - 1)
        })
    }

    pub fn set_wave(&mut self, index: usize, wave: WaveDef) -> Result<(), EditError> {
        check_wave(&wave)?;
        self.apply(|p| {
            let slot = p.waves.get_mut(index).ok_or(EditError::NoSuchItem)?;
            *slot = wave;
            Ok(())
        })
    }

    pub fn remove_wave(&mut self, index: usize) -> Result<(), EditError> {
        self.apply(|p| {
            if index >= p.waves.len() {
                return Err(EditError::NoSuchItem);
            }
            p.waves.remove(index);
            Ok(())
        })
    }

    // ----- Экономика -----

    pub fn set_economy(&mut self, economy: EconomyDef) -> Result<(), EditError> {
        if economy.starting_gold < 0 {
            return Err(EditError::Invalid("стартовое золото не может быть отрицательным".into()));
        }
        self.apply(|p| {
            p.economy = economy;
            Ok(())
        })
    }

    /// Падающие монеты: `None` выключает их.
    pub fn set_coins(&mut self, coins: Option<CoinDef>) -> Result<(), EditError> {
        if let Some(c) = coins {
            positive(c.interval, "интервал появления монет")?;
            positive(c.fall_speed, "скорость падения")?;
            if c.value <= 0 {
                return Err(EditError::Invalid("стоимость монеты должна быть больше нуля".into()));
            }
            if c.x_min >= c.x_max {
                return Err(EditError::Invalid("правая граница появления монет должна быть правее левой".into()));
            }
            if c.despawn_y <= c.spawn_y {
                return Err(EditError::Invalid("монеты должны падать вниз: точка исчезновения ниже точки появления".into()));
            }
        }
        self.apply(|p| {
            p.coins = coins;
            Ok(())
        })
    }

    // ----- Общие настройки -----

    pub fn set_name(&mut self, name: String) -> Result<(), EditError> {
        self.apply(|p| {
            p.name = name;
            Ok(())
        })
    }

    pub fn set_lives(&mut self, lives: i32) -> Result<(), EditError> {
        if lives <= 0 {
            return Err(EditError::Invalid("жизней должно быть больше нуля".into()));
        }
        self.apply(|p| {
            p.lives = lives;
            Ok(())
        })
    }

    pub fn set_seed(&mut self, seed: u64) -> Result<(), EditError> {
        self.apply(|p| {
            p.seed = seed;
            Ok(())
        })
    }

    /// Меняет размер поля. Нельзя, если юнит окажется за его пределами.
    pub fn set_grid(&mut self, grid: GridDef) -> Result<(), EditError> {
        if grid.cols == 0 || grid.rows == 0 {
            return Err(EditError::Invalid("поле должно иметь хотя бы одну клетку".into()));
        }
        positive(grid.cell_size, "размер клетки")?;
        self.apply(|p| {
            let outside = p.units.iter().any(|u| {
                let (c, r) = unit_cell(u);
                c >= grid.cols || r >= grid.rows
            });
            if outside {
                return Err(EditError::Invalid(
                    "на уменьшенном поле остались юниты за его пределами".into(),
                ));
            }
            p.grid = grid;
            Ok(())
        })
    }
}

// ----- Вспомогательные функции -----

pub fn unit_cell(u: &UnitDef) -> (u32, u32) {
    (u.col, u.row)
}

fn set_unit_cell(u: &mut UnitDef, c: u32, r: u32) {
    u.col = c;
    u.row = r;
}

fn check_finite(v: f32, what: &str) -> Result<(), EditError> {
    if v.is_finite() {
        Ok(())
    } else {
        Err(EditError::Invalid(format!("{what} должна быть числом")))
    }
}

fn positive(v: f32, what: &str) -> Result<(), EditError> {
    check_finite(v, what)?;
    if v > 0.0 {
        Ok(())
    } else {
        Err(EditError::Invalid(format!("{what} должна быть больше нуля")))
    }
}

fn check_enemy(e: &EnemyDef) -> Result<(), EditError> {
    positive(e.health, "здоровье")?;
    positive(e.radius, "радиус")?;
    positive(e.attack_interval, "интервал атаки")?;
    check_finite(e.damage, "урон")?;
    if e.damage < 0.0 {
        return Err(EditError::Invalid("урон не может быть отрицательным".into()));
    }
    if let Some(reason) = e.speed.problem() {
        return Err(EditError::Invalid(reason.into()));
    }
    if let Some(s) = &e.sprite {
        check_sprite(s)?;
    }
    Ok(())
}

fn check_unit_type(t: &UnitTypeDef) -> Result<(), EditError> {
    if let Some(reason) = t.problem() {
        return Err(EditError::Invalid(reason.into()));
    }
    if let Some(s) = &t.sprite {
        check_sprite(s)?;
    }
    Ok(())
}

fn check_sprite(s: &SpriteDef) -> Result<(), EditError> {
    if s.file.trim().is_empty() {
        return Err(EditError::Invalid("не выбран файл картинки".into()));
    }
    if s.cols == 0 || s.rows == 0 {
        return Err(EditError::Invalid("картинка должна делиться хотя бы на одну клетку".into()));
    }
    let cells = s.cols.saturating_mul(s.rows);
    if s.frames == 0 || s.frames > cells {
        return Err(EditError::Invalid(format!("кадров должно быть от 1 до {cells}")));
    }
    positive(s.fps, "кадров в секунду")?;
    positive(s.size, "размер картинки")?;
    Ok(())
}

fn check_wave(w: &WaveDef) -> Result<(), EditError> {
    check_finite(w.delay, "пауза перед волной")?;
    check_finite(w.interval, "интервал появления")?;
    if w.delay < 0.0 || w.interval < 0.0 {
        return Err(EditError::Invalid("паузы не могут быть отрицательными".into()));
    }
    for (_, weight) in &w.entries {
        check_finite(*weight, "вес")?;
        if *weight < 0.0 {
            return Err(EditError::Invalid("вес не может быть отрицательным".into()));
        }
    }
    Ok(())
}
