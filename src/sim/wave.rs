//! Волны противников: расписание появления, случайный выбор типа и завершение.

use crate::sim::components::Enemy;
use serde::{Deserialize, Serialize};
use crate::sim::content::{spawn_enemy, EnemyDef};
use crate::sim::rng::Rng;
use crate::sim::{Event, Events, World};
use crate::sim::components::Path;

/// Описание одной волны.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WaveSpec {
    /// Пауза перед стартом волны, секунды.
    pub delay: f32,
    /// Сколько противников появится в волне.
    pub count: u32,
    /// Интервал между появлениями, секунды. Значение 0 — все сразу.
    pub interval: f32,
    /// Типы противников и их веса вероятности выбора.
    pub entries: Vec<(EnemyDef, f32)>,
}

/// Состояние контроллера волн.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WavePhase {
    /// Ожидание перед волной с индексом `index`.
    Waiting,
    /// Волна идёт: часть противников уже появилась.
    Active,
    /// Все волны пройдены.
    Finished,
}

#[derive(Debug, Clone)]
pub struct WaveController {
    pub waves: Vec<WaveSpec>,
    pub path: Path,
    pub index: usize,
    pub phase: WavePhase,
    timer: f32,
    spawned: u32,
}

impl WaveController {
    pub fn new(waves: Vec<WaveSpec>, path: Path) -> Self {
        let mut c = Self {
            waves,
            path,
            index: 0,
            phase: WavePhase::Waiting,
            timer: 0.0,
            spawned: 0,
        };
        c.phase = if c.waves.is_empty() {
            WavePhase::Finished
        } else {
            WavePhase::Waiting
        };
        c.timer = c.waves.first().map(|w| w.delay).unwrap_or(0.0);
        c
    }

    /// Один шаг контроллера. Возвращает `true`, если на этом шаге появился противник.
    pub fn step(
        &mut self,
        world: &mut World,
        events: &mut Events,
        rng: &mut Rng,
        dt: f32,
    ) -> bool {
        let mut spawned_any = false;
        match self.phase {
            WavePhase::Finished => {}
            WavePhase::Waiting => {
                self.timer -= dt;
                if self.timer <= 0.0 {
                    self.phase = WavePhase::Active;
                    self.spawned = 0;
                    self.timer = 0.0;
                    events.push(Event::WaveStarted {
                        wave: self.index as u32 + 1,
                    });
                }
            }
            WavePhase::Active => {
                let spec = self.waves[self.index].clone();
                if self.spawned < spec.count {
                    self.timer -= dt;
                    if self.timer <= 0.0 {
                        let weights: Vec<f32> = spec.entries.iter().map(|(_, w)| *w).collect();
                        if let Some(i) = rng.weighted_index(&weights) {
                            let e = spawn_enemy(world, &spec.entries[i].0, &self.path, rng);
                            events.push(Event::EnemySpawned { entity: e });
                            spawned_any = true;
                        }
                        self.spawned += 1;
                        self.timer += spec.interval;
                    }
                } else if world.with::<Enemy>().is_empty() {
                    events.push(Event::WaveCompleted {
                        wave: self.index as u32 + 1,
                    });
                    self.index += 1;
                    if self.index >= self.waves.len() {
                        self.phase = WavePhase::Finished;
                    } else {
                        self.phase = WavePhase::Waiting;
                        self.timer = self.waves[self.index].delay;
                    }
                }
            }
        }
        spawned_any
    }

    pub fn is_finished(&self) -> bool {
        self.phase == WavePhase::Finished
    }
}
