//! Оркестратор: владеет миром и выполняет системы в фиксированном порядке.

use crate::sim::combat::{
    attack_system, contact_attack_system, projectile_system, rotation_system, timers_system,
};
use crate::core::{Cell, Grid, PlaceError};
use crate::geometry::{Angle, Shape, Vec2};
use crate::sim::components::{ColliderPart, Collector, Colliders, SpriteRef, Transform, Unit};
use crate::sim::content::spawn_unit;
use crate::sim::artillery::{artillery_system, lob_system};
use crate::sim::ram::ram_system;
use crate::project::unit_types::{Placement, UnitTypeDef};
use crate::core::CellRule;
use crate::sim::economy::{Wallet, GOLD};
use crate::sim::layers::{COIN, COLLECTOR};
use crate::project::{LogicGraph, NodeKind, Quantity, Trigger};
use crate::sim::events::{Event, Events};
use crate::sim::movement::{blocking_system, movement_system};
use crate::sim::pickup::{coin_collect_system, coin_fall_system, coin_spawn_system};
use crate::sim::rng::Rng;
use crate::sim::wave::WaveController;
use crate::sim::World;

/// Состояние партии.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Playing,
    Won,
    Lost,
}

/// Причина, по которой юнит нельзя поставить.
#[derive(Debug, Clone, PartialEq)]
pub enum BuyError {
    Placement(PlaceError),
    NotEnoughGold { needed: i64, have: i64 },
    /// Такого типа юнита в проекте нет.
    UnknownType,
}

/// Радиус курсора игрока для сбора монет.
const CURSOR_RADIUS: f32 = 0.35;

/// Надпись, которую показывает правило логики.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub text: String,
    /// Время симуляции, после которого надпись гаснет.
    pub until: f32,
}

pub struct Simulation {
    pub world: World,
    pub events: Events,
    pub wallet: Wallet,
    /// Поле: занятость клеток и закрытые клетки дорожки.
    pub grid: Grid,
    /// Типы юнитов проекта: по индексу из этого списка ставится и покупается юнит.
    pub unit_types: Vec<UnitTypeDef>,
    /// Спрайты юнитов, которые ставятся при покупке и в начале партии.
    /// Курсор игрока: он собирает монеты, которых касается.
    cursor: Option<crate::sim::Entity>,
    pub rng: Rng,
    pub waves: WaveController,
    pub lives: i32,
    pub status: Status,
    /// Правила логики игры (копия из проекта).
    pub logic: LogicGraph,
    /// Надписи, которые сейчас видны.
    pub messages: Vec<Message>,
    pub time: f32,
}

impl Simulation {
    pub fn new(waves: WaveController, lives: i32, seed: u64) -> Self {
        Self {
            world: World::new(),
            events: Events::default(),
            wallet: Wallet::default(),
            grid: Grid::new(1, 1, 1.0, Vec2::ZERO),
            unit_types: Vec::new(),
            cursor: None,
            rng: Rng::new(seed),
            waves,
            lives,
            status: Status::Playing,
            time: 0.0,
            logic: LogicGraph::default(),
            messages: Vec::new(),
        }
    }

    /// Один шаг симуляции фиксированной длины `dt`.
    /// Порядок систем важен: сначала вращение и стрельба, затем движение и урон,
    /// в конце — удаление мёртвых сущностей.
    pub fn step(&mut self, dt: f32) {
        if self.status != Status::Playing {
            return;
        }
        self.time += dt;
        let events_before = self.events.len();

        rotation_system(&mut self.world, dt);
        attack_system(&mut self.world, &mut self.events, dt);
        self.waves.step(&mut self.world, &mut self.events, &mut self.rng, dt);

        blocking_system(&mut self.world);
        let report = movement_system(&mut self.world, dt);
        self.lives -= report.leaked as i32;

        contact_attack_system(&mut self.world, &mut self.events, dt);
        ram_system(&mut self.world, &mut self.events, dt);
        projectile_system(&mut self.world, &mut self.events, dt);
        artillery_system(&mut self.world, &mut self.events, dt);
        lob_system(&mut self.world, &mut self.events, dt);

        coin_spawn_system(&mut self.world, &mut self.rng, dt);
        coin_fall_system(&mut self.world, dt);
        coin_collect_system(&mut self.world, &mut self.events, &mut self.wallet);

        timers_system(&mut self.world, dt);
        self.world.flush();
        self.free_dead_cells();

        self.run_logic(events_before);
        self.update_status();
    }

    /// Запускает цепочки логики для событий, появившихся с позиции `start` в очереди.
    /// Каждый блок-событие идёт по связям, пока не кончатся; проверки выбирают ветку.
    /// Действия не запускают события повторно: они лишь добавляют эффекты.
    fn run_logic(&mut self, start: usize) {
        /// Защита от зацикливания на случай неверного графа (проверка его не пропускает).
        const MAX_STEPS: usize = 256;
        let now = self.time;
        self.messages.retain(|m| m.until > now);
        let triggers: Vec<Trigger> = self
            .events
            .since(start)
            .iter()
            .filter_map(crate::project::logic::trigger_of)
            .collect();
        for trigger in triggers {
            let starts: Vec<u32> = self
                .logic
                .nodes
                .iter()
                .filter(|n| n.kind == NodeKind::Trigger(trigger))
                .map(|n| n.id)
                .collect();
            for start_id in starts {
                let mut current = start_id;
                let mut port = 0u8;
                for _ in 0..MAX_STEPS {
                    let Some(next) = self.logic.next(current, port) else { break };
                    let Some(node) = self.logic.node(next).cloned() else { break };
                    port = 0;
                    match node.kind {
                        NodeKind::Trigger(_) => {}
                        NodeKind::Check { what, op, value } => {
                            let have = match what {
                                Quantity::Gold => self.wallet.balance(GOLD),
                                Quantity::Lives => i64::from(self.lives),
                            };
                            port = if op.holds(have, value) { 0 } else { 1 };
                        }
                        NodeKind::PlaySound(sfx) => self.events.push(Event::PlaySound { sfx }),
                        NodeKind::AddGold(n) => {
                            let _ = self.wallet.earn(GOLD, n);
                        }
                        NodeKind::ShowMessage { text, seconds } => {
                            self.messages.push(Message { text, until: now + seconds });
                        }
                    }
                    current = next;
                }
            }
        }
    }

    /// Освобождает клетки, на которых погибли юниты.
    fn free_dead_cells(&mut self) {
        for id in self.grid.placed_entities() {
            if !self.world.is_alive(id) {
                self.grid.remove(id);
            }
        }
    }

    /// Ставит юнит на клетку. С `charge = true` списывает стоимость из магазина.
    /// Проверяет поле: клетка должна быть свободной и не на дорожке.
    pub fn place_unit_at(
        &mut self,
        ty: usize,
        col: u32,
        row: u32,
        charge: bool,
    ) -> Result<crate::sim::Entity, BuyError> {
        let def = self.unit_types.get(ty).cloned().ok_or(BuyError::UnknownType)?;
        let cell = Cell { col, row };
        // Тип задаёт, где можно ставить: вне дорожки, только на дорожке или везде.
        let on_path = self.grid.rule(cell) == Some(CellRule::Path);
        if def.placement == Placement::OnPath && !on_path {
            return Err(BuyError::Placement(PlaceError::NotBuildable));
        }
        let allow_path = def.placement != Placement::OffPath;
        // Идентификатор-пустышка: проверяем, что клетка свободна для нового юнита.
        self.grid
            .can_place_as(u64::MAX, cell, true, allow_path)
            .map_err(BuyError::Placement)?;
        let cost = def.cost;
        if charge && !self.wallet.can_afford(GOLD, cost) {
            return Err(BuyError::NotEnoughGold {
                needed: cost,
                have: self.wallet.balance(GOLD),
            });
        }
        let pos = self.grid.cell_center(cell);
        let e = spawn_unit(&mut self.world, &def, pos, def.spin);
        self.grid
            .place_as(e, cell, true, allow_path)
            .map_err(BuyError::Placement)?;
        if let Some(u) = self.world.get_mut::<Unit>(e) {
            u.cell_col = col;
            u.cell_row = row;
            u.kind = ty;
        }
        if let Some(sprite) = def.sprite.clone() {
            self.world.insert(e, SpriteRef { def: sprite });
        }
        if charge && cost > 0 {
            // Проверено выше, поэтому списание не может не пройти.
            let _ = self.wallet.spend(GOLD, cost);
            self.events.push(Event::CurrencyChanged {
                currency: GOLD,
                balance: self.wallet.balance(GOLD),
            });
        }
        self.events.push(Event::UnitPlaced { entity: e });
        Ok(e)
    }

    /// Покупка юнита игроком.
    pub fn buy_unit(&mut self, ty: usize, col: u32, row: u32) -> Result<crate::sim::Entity, BuyError> {
        self.place_unit_at(ty, col, row, true)
    }

    /// Двигает курсор игрока. Курсор собирает монеты, которых касается.
    pub fn set_cursor(&mut self, p: Vec2) {
        let e = match self.cursor {
            Some(e) if self.world.is_alive(e) => e,
            _ => {
                let e = self.world.spawn();
                self.world.insert(e, Transform { position: p, rotation: Angle::ZERO });
                self.world.insert(
                    e,
                    Colliders {
                        parts: vec![ColliderPart {
                            shape: Shape::Circle { radius: CURSOR_RADIUS },
                            offset: Vec2::ZERO,
                            layer: COLLECTOR,
                            mask: COIN,
                        }],
                    },
                );
                self.world.insert(e, Collector { layer: COLLECTOR, radius: CURSOR_RADIUS });
                self.cursor = Some(e);
                e
            }
        };
        if let Some(t) = self.world.get_mut::<Transform>(e) {
            t.position = p;
        }
    }

    fn update_status(&mut self) {
        if self.lives <= 0 {
            self.status = Status::Lost;
        } else if self.waves.is_finished() && self.world.with::<crate::sim::components::Enemy>().is_empty() {
            self.status = Status::Won;
        }
    }

    /// Запускает `steps` шагов фиксированной длины. Удобно для тестов и повторов.
    pub fn run(&mut self, steps: u32, dt: f32) {
        for _ in 0..steps {
            self.step(dt);
            if self.status != Status::Playing {
                break;
            }
        }
    }
}
