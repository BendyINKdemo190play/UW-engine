//! Звуки игры: файл для каждого игрового события и общая громкость.

use serde::{Deserialize, Serialize};

/// Игровое событие, к которому привязан звук.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Sfx {
    /// Выстрел лучника.
    Shot,
    /// Удар по юниту или противнику.
    Hit,
    /// Гибель противника.
    EnemyDied,
    /// Покупка или постановка юнита.
    UnitPlaced,
    /// Сбор монеты.
    Coin,
    /// Начало волны.
    WaveStarted,
    /// Победа.
    Victory,
    /// Поражение.
    Defeat,
}

impl Sfx {
    pub const ALL: [Sfx; 8] = [
        Sfx::Shot,
        Sfx::Hit,
        Sfx::EnemyDied,
        Sfx::UnitPlaced,
        Sfx::Coin,
        Sfx::WaveStarted,
        Sfx::Victory,
        Sfx::Defeat,
    ];

    /// Название для редактора.
    pub fn label(self) -> &'static str {
        match self {
            Sfx::Shot => "Выстрел лучника",
            Sfx::Hit => "Удар",
            Sfx::EnemyDied => "Гибель противника",
            Sfx::UnitPlaced => "Постановка юнита",
            Sfx::Coin => "Сбор монеты",
            Sfx::WaveStarted => "Начало волны",
            Sfx::Victory => "Победа",
            Sfx::Defeat => "Поражение",
        }
    }
}

/// Звуки проекта. Пустое поле — звука для события нет.
/// Файлы лежат относительно папки проекта, как картинки.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundsDef {
    /// Общая громкость от 0 до 1.
    #[serde(default = "full_volume")]
    pub volume: f32,
    #[serde(default)]
    pub shot: Option<String>,
    #[serde(default)]
    pub hit: Option<String>,
    #[serde(default)]
    pub enemy_died: Option<String>,
    #[serde(default)]
    pub unit_placed: Option<String>,
    #[serde(default)]
    pub coin: Option<String>,
    #[serde(default)]
    pub wave_started: Option<String>,
    #[serde(default)]
    pub victory: Option<String>,
    #[serde(default)]
    pub defeat: Option<String>,
}

fn full_volume() -> f32 {
    1.0
}

impl Default for SoundsDef {
    fn default() -> Self {
        Self {
            volume: 1.0,
            shot: None,
            hit: None,
            enemy_died: None,
            unit_placed: None,
            coin: None,
            wave_started: None,
            victory: None,
            defeat: None,
        }
    }
}

impl SoundsDef {
    /// Файл для события; `None`, если звука нет.
    pub fn file(&self, sfx: Sfx) -> Option<&str> {
        self.slot(sfx).as_deref()
    }

    /// Поле для события (для редактора).
    pub fn slot_mut(&mut self, sfx: Sfx) -> &mut Option<String> {
        match sfx {
            Sfx::Shot => &mut self.shot,
            Sfx::Hit => &mut self.hit,
            Sfx::EnemyDied => &mut self.enemy_died,
            Sfx::UnitPlaced => &mut self.unit_placed,
            Sfx::Coin => &mut self.coin,
            Sfx::WaveStarted => &mut self.wave_started,
            Sfx::Victory => &mut self.victory,
            Sfx::Defeat => &mut self.defeat,
        }
    }

    fn slot(&self, sfx: Sfx) -> &Option<String> {
        match sfx {
            Sfx::Shot => &self.shot,
            Sfx::Hit => &self.hit,
            Sfx::EnemyDied => &self.enemy_died,
            Sfx::UnitPlaced => &self.unit_placed,
            Sfx::Coin => &self.coin,
            Sfx::WaveStarted => &self.wave_started,
            Sfx::Victory => &self.victory,
            Sfx::Defeat => &self.defeat,
        }
    }

    /// Все файлы, на которые ссылаются звуки (их копирует сборка).
    pub fn files(&self) -> impl Iterator<Item = &str> + '_ {
        Sfx::ALL.into_iter().filter_map(move |s| self.file(s))
    }
}
