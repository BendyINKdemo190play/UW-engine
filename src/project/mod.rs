//! Проект игры: описание в данных (JSON), сохранение и сборка симуляции.
//!
//! Файл проекта — единственный источник правды для игры. Редактор и сборка
//! читают и пишут именно его, поэтому игра не зависит от редактора при запуске.

pub mod logic;
pub mod sounds;
pub mod storage;
pub mod unit_types;
pub mod visuals;

pub use logic::{Compare, Link, LogicGraph, Node, NodeKind, Quantity, Trigger};
pub use sounds::{Sfx, SoundsDef};
pub use unit_types::{AttackDef, Placement, UnitTypeDef};
pub use visuals::{scene_bounds, DecorDef, RectDef, VisualsDef};

use crate::geometry::Vec2;
use crate::core::{Cell, CellRule, Grid};
use crate::sim::components::{CoinSpawner, Spin};
use crate::sim::economy::GOLD;
use crate::sim::content::EnemyDef;
use crate::sim::components::SpriteDef;
use crate::sim::wave::{WaveController, WaveSpec};
use crate::sim::Simulation;
use crate::sim::components::Path;

use serde::{Deserialize, Serialize};

/// Текущая версия формата файла. Растёт при несовместимых изменениях.
pub const FORMAT_VERSION: u32 = 3;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectDef {
    pub format_version: u32,
    pub name: String,
    pub seed: u64,
    pub lives: i32,
    pub grid: GridDef,
    pub path: Vec<Vec2>,
    pub units: Vec<UnitDef>,
    pub enemies: Vec<EnemyDef>,
    pub waves: Vec<WaveDef>,
    /// Экономика: стартовое золото и цены юнитов. Если не указана, берутся значения по умолчанию.
    #[serde(default)]
    pub economy: EconomyDef,
    /// Падающие монеты. Если не указаны, монет на поле нет.
    #[serde(default)]
    pub coins: Option<CoinDef>,
    /// Звуки игровых событий и громкость.
    #[serde(default)]
    pub sounds: SoundsDef,
    /// Логика: граф из блоков (события, проверки, действия и связи между ними).
    #[serde(default)]
    pub logic: LogicGraph,
    /// Типы юнитов, созданные пользователем: их имена, цены, атаки и картинки.
    #[serde(default)]
    pub unit_types: Vec<UnitTypeDef>,
    /// Оформление: фон, картинки клеток и украшения. Пусто — цвета по умолчанию.
    #[serde(default, skip_serializing_if = "VisualsDef::is_empty")]
    pub visuals: VisualsDef,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EconomyDef {
    pub starting_gold: i64,
}

impl Default for EconomyDef {
    fn default() -> Self {
        Self { starting_gold: 0 }
    }
}

/// Монеты, которые падают сверху. Золото за монету начисляется при сборе курсором.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CoinDef {
    pub interval: f32,
    pub value: i64,
    pub fall_speed: f32,
    pub x_min: f32,
    pub x_max: f32,
    pub spawn_y: f32,
    pub despawn_y: f32,
}

/// Волна в файле проекта. Противники ссылаются на `enemies` по индексу,
/// поэтому правка типа противника сразу действует во всех волнах.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WaveDef {
    pub delay: f32,
    pub count: u32,
    pub interval: f32,
    /// Пары (индекс в `enemies`, вес вероятности).
    pub entries: Vec<(usize, f32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GridDef {
    pub cols: u32,
    pub rows: u32,
    pub cell_size: f32,
    pub origin: Vec2,
}

/// Юнит, размещённый на клетке. Поведение задаёт тип, на который он ссылается по имени.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnitDef {
    /// Имя типа из `unit_types`.
    pub ty: String,
    pub col: u32,
    pub row: u32,
    /// Скорость вращения этого юнита, радиан в секунду.
    pub spin: f32,
}

/// Ошибки проверки проекта перед сборкой.
#[derive(Debug, Clone, PartialEq)]
pub enum ValidationError {
    UnsupportedVersion(u32),
    EmptyName,
    EmptyPath,
    PathTooShort,
    NoEnemies,
    NoWaves,
    ZeroGrid,
    UnitOutOfGrid { index: usize },
    /// Юнит нельзя поставить: клетка занята другим юнитом или лежит на дорожке.
    UnitBlocked { index: usize },
    /// В волне указан несуществующий тип противника.
    UnknownEnemyType { wave: usize, enemy: usize },
    NonPositiveLives,
    WaveWithoutEntries { index: usize },
    NonPositiveHealth { index: usize },
    /// Громкость звуков вне диапазона от 0 до 1.
    BadVolume,
    /// Юнит ссылается на тип, которого нет в `unit_types`.
    UnknownUnitType { index: usize, name: String },
    /// Тип юнита не годен; `reason` объясняет почему.
    BadUnitType { index: usize, reason: String },
    /// Два типа юнитов с одним именем.
    DuplicateUnitType { name: String },
    /// Правило логики не годно; `reason` объясняет почему.
    BadLogic { reason: String },
    /// Скорость противника не годна; `reason` объясняет почему.
    BadSpeed { index: usize, reason: String },
    /// Оформление не годно; `reason` объясняет почему.
    BadVisuals { reason: String },
}

impl ProjectDef {
    /// Проверяет проект и возвращает все найденные ошибки, а не только первую.
    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errs = Vec::new();
        if self.format_version != FORMAT_VERSION {
            errs.push(ValidationError::UnsupportedVersion(self.format_version));
        }
        if self.name.trim().is_empty() {
            errs.push(ValidationError::EmptyName);
        }
        if self.grid.cols == 0 || self.grid.rows == 0 || self.grid.cell_size <= 0.0 {
            errs.push(ValidationError::ZeroGrid);
        }
        if self.path.is_empty() {
            errs.push(ValidationError::EmptyPath);
        } else if self.path.len() < 2 {
            errs.push(ValidationError::PathTooShort);
        }
        if self.lives <= 0 {
            errs.push(ValidationError::NonPositiveLives);
        }
        if self.enemies.is_empty() {
            errs.push(ValidationError::NoEnemies);
        }
        for (i, e) in self.enemies.iter().enumerate() {
            if e.health <= 0.0 {
                errs.push(ValidationError::NonPositiveHealth { index: i });
            }
            if let Some(reason) = e.speed.problem() {
                errs.push(ValidationError::BadSpeed { index: i, reason: reason.into() });
            }
        }
        if !(0.0..=1.0).contains(&self.sounds.volume) {
            errs.push(ValidationError::BadVolume);
        }
        for (i, t) in self.unit_types.iter().enumerate() {
            if let Some(reason) = t.problem() {
                errs.push(ValidationError::BadUnitType { index: i, reason: reason.into() });
            }
            if self.unit_types[..i].iter().any(|o| o.name == t.name) {
                errs.push(ValidationError::DuplicateUnitType { name: t.name.clone() });
            }
        }
        for reason in self.logic.problems() {
            errs.push(ValidationError::BadLogic { reason });
        }
        if let Some(reason) = self.visuals.problem() {
            errs.push(ValidationError::BadVisuals { reason });
        }
        if self.waves.is_empty() {
            errs.push(ValidationError::NoWaves);
        }
        for (i, w) in self.waves.iter().enumerate() {
            if w.count > 0 && w.entries.is_empty() {
                errs.push(ValidationError::WaveWithoutEntries { index: i });
            }
            for &(enemy, _) in &w.entries {
                if enemy >= self.enemies.len() {
                    errs.push(ValidationError::UnknownEnemyType { wave: i, enemy });
                }
            }
        }
        for (i, u) in self.units.iter().enumerate() {
            if u.col >= self.grid.cols || u.row >= self.grid.rows {
                errs.push(ValidationError::UnitOutOfGrid { index: i });
            }
            if !self.unit_types.iter().any(|t| t.name == u.ty) {
                errs.push(ValidationError::UnknownUnitType { index: i, name: u.ty.clone() });
            }
        }
        // Проверка размещения тем же правилом, что и при сборке и в редакторе.
        if self.grid.cols > 0 && self.grid.rows > 0 {
            let mut grid = self.terrain_grid();
            for (i, u) in self.units.iter().enumerate() {
                let Some(ty) = self.unit_types.iter().find(|t| t.name == u.ty) else { continue };
                if u.col >= self.grid.cols || u.row >= self.grid.rows {
                    continue;
                }
                let cell = Cell { col: u.col, row: u.row };
                let on_path = grid.rule(cell) == Some(CellRule::Path);
                let wrong_ground = ty.placement == Placement::OnPath && !on_path;
                let allow_path = ty.placement != Placement::OffPath;
                if wrong_ground || grid.place_as(i as u64, cell, true, allow_path).is_err() {
                    errs.push(ValidationError::UnitBlocked { index: i });
                }
            }
        }
        errs
    }

    /// Волны в виде, который понимает симуляция: типы противников подставлены.
    fn resolved_waves(&self) -> Vec<WaveSpec> {
        self.waves
            .iter()
            .map(|w| WaveSpec {
                delay: w.delay,
                count: w.count,
                interval: w.interval,
                entries: w
                    .entries
                    .iter()
                    .filter_map(|&(i, weight)| self.enemies.get(i).map(|e| (e.clone(), weight)))
                    .collect(),
            })
            .collect()
    }

    /// Поле без юнитов: клетки у дорожки закрыты для постановки.
    pub fn terrain_grid(&self) -> Grid {
        let g = &self.grid;
        let mut grid = Grid::new(g.cols, g.rows, g.cell_size, g.origin);
        for row in 0..g.rows {
            for col in 0..g.cols {
                let c = Cell { col, row };
                if cell_touches_path(self, c) {
                    grid.set_rule(c, CellRule::Path);
                }
            }
        }
        grid
    }

    /// Собирает симуляцию из проекта. Проект должен пройти `validate`.
    pub fn build(&self) -> Result<Simulation, Vec<ValidationError>> {
        let errs = self.validate();
        if !errs.is_empty() {
            return Err(errs);
        }
        let path = Path {
            points: self.path.clone(),
        };
        let waves = WaveController::new(self.resolved_waves(), path);
        let mut sim = Simulation::new(waves, self.lives, self.seed);
        sim.grid = self.terrain_grid();
        sim.unit_types = self.unit_types.clone();
        sim.wallet.set(GOLD, self.economy.starting_gold);
        sim.logic = self.logic.clone();
        for (index, u) in self.units.iter().enumerate() {
            let ty = self
                .unit_types
                .iter()
                .position(|t| t.name == u.ty)
                .ok_or_else(|| vec![ValidationError::UnknownUnitType { index, name: u.ty.clone() }])?;
            // Стартовые юниты ставятся через ту же проверку, что и покупка, но без оплаты.
            let e = sim
                .place_unit_at(ty, u.col, u.row, false)
                .map_err(|_| vec![ValidationError::UnitBlocked { index }])?;
            if let Some(spin) = sim.world.get_mut::<Spin>(e) {
                spin.speed = u.spin;
            }
        }
        if let Some(c) = self.coins {
            let s = sim.world.spawn();
            sim.world.insert(
                s,
                CoinSpawner {
                    interval: c.interval,
                    timer: c.interval,
                    currency: GOLD,
                    value: c.value,
                    fall_speed: c.fall_speed,
                    x_min: c.x_min,
                    x_max: c.x_max,
                    spawn_y: c.spawn_y,
                    despawn_y: c.despawn_y,
                },
            );
        }
        Ok(sim)
    }
}

/// Клетка считается дорожкой, если её центр близок к какому-либо отрезку маршрута.
fn cell_touches_path(p: &ProjectDef, c: Cell) -> bool {
    let center = cell_center(&p.grid, c.col, c.row);
    let reach = p.grid.cell_size * 0.5;
    p.path
        .windows(2)
        .any(|w| crate::geometry::intersect::closest_point_on_segment(center, w[0], w[1]).0.distance(center) <= reach)
}

/// Центр клетки в мировых координатах.
pub fn cell_center(grid: &GridDef, col: u32, row: u32) -> Vec2 {
    grid.origin
        + Vec2::new(
            (col as f32 + 0.5) * grid.cell_size,
            (row as f32 + 0.5) * grid.cell_size,
        )
}

/// Типы юнитов демо-проекта: лучник стреляет раз в оборот, мечник бьёт вблизи,
/// миномёт бьёт навесом по области. Миномёт есть в магазине, на поле его нет.
fn demo_unit_types() -> Vec<UnitTypeDef> {
    vec![
        UnitTypeDef {
            name: "Лучник".into(),
            cost: 40,
            placement: Placement::OffPath,
            health: 30.0,
            spin: std::f32::consts::TAU,
            sprite: Some(SpriteDef {
                clips: Default::default(),
                file: "assets/archer.png".into(),
                cols: 2,
                rows: 1,
                frames: 2,
                fps: 4.0,
                size: 0.9,
            }),
            attack: AttackDef::Direct { damage: 6.0, range: 24.0, interval: 1.0, per_turn: true, pierce: 0 },
        },
        UnitTypeDef {
            name: "Мечник".into(),
            cost: 30,
            placement: Placement::Anywhere,
            health: 40.0,
            spin: std::f32::consts::TAU,
            sprite: Some(SpriteDef {
                clips: Default::default(),
                file: "assets/swordsman.png".into(),
                cols: 2,
                rows: 1,
                frames: 2,
                fps: 3.0,
                size: 1.0,
            }),
            attack: AttackDef::Contact { damage: 8.0, interval: 0.4 },
        },
        UnitTypeDef {
            name: "Миномёт".into(),
            cost: 60,
            placement: Placement::OffPath,
            health: 25.0,
            spin: std::f32::consts::TAU,
            sprite: None,
            attack: AttackDef::Lob { damage: 12.0, radius: 1.2, range: 14.0, interval: 2.5, flight_time: 1.0 },
        },
    ]
}

/// Звуки демо-проекта. Файлы записывает `uw new-demo` в папку `assets` рядом с проектом.
fn demo_sounds() -> SoundsDef {
    SoundsDef {
        volume: 0.5,
        shot: Some("assets/shot.wav".into()),
        hit: Some("assets/hit.wav".into()),
        enemy_died: Some("assets/enemy_died.wav".into()),
        unit_placed: Some("assets/unit_placed.wav".into()),
        coin: Some("assets/coin.wav".into()),
        wave_started: Some("assets/wave_started.wav".into()),
        victory: Some("assets/victory.wav".into()),
        defeat: Some("assets/defeat.wav".into()),
    }
}

fn demo_enemy_sprite() -> SpriteDef {
    SpriteDef {
        clips: Default::default(),
        file: "assets/enemy.png".into(),
        cols: 4,
        rows: 1,
        frames: 4,
        fps: 8.0,
        size: 0.8,
    }
}

/// Пример проекта: одна дорожка, два лучника и мечник, три волны противников.
impl ProjectDef {
    /// Где в проекте используется файл (для менеджера ресурсов). Пусто — не используется.
    pub fn asset_uses(&self, path: &str) -> Vec<String> {
        let mut uses = Vec::new();
        for (i, e) in self.enemies.iter().enumerate() {
            if e.sprite.as_ref().is_some_and(|s| s.file == path) {
                uses.push(format!("картинка противника {}", i + 1));
            }
        }
        for t in &self.unit_types {
            if t.sprite.as_ref().is_some_and(|s| s.file == path) {
                uses.push(format!("картинка юнита «{}»", t.name));
            }
        }
        for sfx in Sfx::ALL {
            if self.sounds.file(sfx) == Some(path) {
                uses.push(format!("звук: {}", sfx.label().to_lowercase()));
            }
        }
        let v = &self.visuals;
        if v.background.as_deref() == Some(path) {
            uses.push("фон поля".into());
        }
        if v.cell_even.as_deref() == Some(path) {
            uses.push("клетки A (шахматка)".into());
        }
        if v.cell_odd.as_deref() == Some(path) {
            uses.push("клетки B (шахматка)".into());
        }
        for (i, d) in v.decor.iter().enumerate() {
            if d.file == path {
                uses.push(format!("украшение {}", i + 1));
            }
        }
        uses
    }

    /// Заменяет путь `from` на `to` во всех местах проекта. Возвращает число замен.
    pub fn rename_asset(&mut self, from: &str, to: &str) -> usize {
        let mut n = 0;
        for e in self.enemies.iter_mut() {
            if let Some(s) = e.sprite.as_mut().filter(|s| s.file == from) {
                s.file = to.into();
                n += 1;
            }
        }
        for t in self.unit_types.iter_mut() {
            if let Some(s) = t.sprite.as_mut().filter(|s| s.file == from) {
                s.file = to.into();
                n += 1;
            }
        }
        let v = &mut self.visuals;
        for slot in [&mut v.background, &mut v.cell_even, &mut v.cell_odd] {
            if slot.as_deref() == Some(from) {
                *slot = Some(to.into());
                n += 1;
            }
        }
        for d in v.decor.iter_mut().filter(|d| d.file == from) {
            d.file = to.into();
            n += 1;
        }
        for sfx in Sfx::ALL {
            let slot = self.sounds.slot_mut(sfx);
            if slot.as_deref() == Some(from) {
                *slot = Some(to.into());
                n += 1;
            }
        }
        n
    }
}

pub fn demo_project() -> ProjectDef {
    use crate::sim::components::DamageKind as Kind;
    use crate::sim::content::SpeedRule;
    let grid = GridDef {
        cols: 8,
        rows: 4,
        cell_size: 1.0,
        origin: Vec2::new(0.0, 0.0),
    };
    let economy = EconomyDef { starting_gold: 120 };
    let coins = CoinDef {
        interval: 2.0,
        value: 5,
        fall_speed: 0.9,
        x_min: 0.5,
        x_max: 7.5,
        spawn_y: -0.5,
        despawn_y: 4.5,
    };
    let basic = EnemyDef {
        health: 12.0,
        speed: SpeedRule::Range { min: 1.2, max: 1.8 },
        damage: 2.0,
        damage_kind: Kind::Physical,
        attack_interval: 0.8,
        radius: 0.35,
        sprite: Some(demo_enemy_sprite()),
        ram: false,
    };
    let heavy = EnemyDef {
        health: 40.0,
        speed: SpeedRule::Fixed(0.8),
        damage: 4.0,
        damage_kind: Kind::Physical,
        attack_interval: 1.0,
        radius: 0.5,
        sprite: Some(demo_enemy_sprite()),
        ram: false,
    };
    ProjectDef {
        format_version: FORMAT_VERSION,
        name: "Демо".to_string(),
        seed: 2026,
        lives: 5,
        grid,
        // Дорожка идёт через центр ряда 2 (y = 2.5), чтобы мечник на клетке (4, 2) её перекрывал.
        path: vec![
            Vec2::new(-1.0, 2.5),
            Vec2::new(8.5, 2.5),
        ],
        units: vec![
            UnitDef { ty: "Лучник".into(), col: 3, row: 1, spin: std::f32::consts::TAU },
            UnitDef { ty: "Лучник".into(), col: 5, row: 3, spin: std::f32::consts::TAU * 0.5 },
            UnitDef { ty: "Мечник".into(), col: 4, row: 2, spin: std::f32::consts::TAU * 1.5 },
            // Второй мечник: один не выдерживает три волны и гибнет первым.
            UnitDef { ty: "Мечник".into(), col: 6, row: 2, spin: std::f32::consts::TAU },
        ],
        enemies: vec![basic, heavy],
        economy,
        coins: Some(coins),
        sounds: demo_sounds(),
        unit_types: demo_unit_types(),
        visuals: VisualsDef::default(),
        logic: LogicGraph {
            nodes: vec![
                Node { id: 1, x: 40.0, y: 40.0, kind: NodeKind::Trigger(Trigger::WaveStarted) },
                Node {
                    id: 2,
                    x: 300.0,
                    y: 40.0,
                    kind: NodeKind::ShowMessage { text: "Новая волна!".into(), seconds: 2.0 },
                },
            ],
            links: vec![Link { from: 1, port: 0, to: 2 }],
        },
        waves: vec![
            WaveDef { delay: 1.0, count: 5, interval: 1.2, entries: vec![(0, 1.0)] },
            WaveDef { delay: 3.0, count: 6, interval: 1.0, entries: vec![(0, 2.0), (1, 1.0)] },
            WaveDef { delay: 3.0, count: 2, interval: 2.0, entries: vec![(1, 1.0)] },
        ],
    }
}

impl ValidationError {
    /// Текст ошибки для человека, без внутренних названий.
    pub fn message(&self) -> String {
        match self {
            ValidationError::UnsupportedVersion(v) => {
                format!("формат файла версии {v} не поддерживается")
            }
            ValidationError::EmptyName => "у игры нет названия".into(),
            ValidationError::EmptyPath => "не нарисована дорожка".into(),
            ValidationError::PathTooShort => "дорожка должна состоять минимум из двух точек".into(),
            ValidationError::NoEnemies => "нет ни одного типа противника".into(),
            ValidationError::NoWaves => "нет ни одной волны".into(),
            ValidationError::ZeroGrid => "поле пустое или у клетки нет размера".into(),
            ValidationError::UnitOutOfGrid { index } => {
                format!("юнит №{} стоит за пределами поля", index + 1)
            }
            ValidationError::UnitBlocked { index } => {
                format!("юнит №{} нельзя поставить: клетка занята или лежит на дорожке", index + 1)
            }
            ValidationError::NonPositiveLives => "жизней должно быть больше нуля".into(),
            ValidationError::WaveWithoutEntries { index } => {
                format!("в волне {} нет противников", index + 1)
            }
            ValidationError::UnknownEnemyType { wave, enemy } => {
                format!("волна {} ссылается на несуществующего противника {}", wave + 1, enemy)
            }
            ValidationError::NonPositiveHealth { index } => {
                format!("у противника {} здоровье должно быть больше нуля", index + 1)
            }
            ValidationError::BadVolume => "громкость звуков должна быть от 0 до 1".to_string(),
            ValidationError::UnknownUnitType { index, name } => {
                format!("юнит {}: нет типа «{}»", index + 1, name)
            }
            ValidationError::BadUnitType { index, reason } => {
                format!("тип юнита {}: {}", index + 1, reason)
            }
            ValidationError::DuplicateUnitType { name } => {
                format!("два типа юнита с именем «{name}»")
            }
            ValidationError::BadLogic { reason } => {
                format!("логика: {reason}")
            }
            ValidationError::BadVisuals { reason } => {
                format!("оформление: {reason}")
            }
            ValidationError::BadSpeed { index, reason } => {
                format!("у противника {} скорость: {}", index + 1, reason)
            }
        }
    }
}
