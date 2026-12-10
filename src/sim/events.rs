//! Очередь игровых событий. Системы пишут события, логика и редактор их читают.

use crate::project::Sfx;
use crate::sim::components::{CurrencyId, DamageKind};
use crate::sim::Entity;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    UnitPlaced { entity: Entity },
    UnitRemoved { entity: Entity },
    EnemySpawned { entity: Entity },
    EnemyDied { entity: Entity },
    UnitDamaged { entity: Entity, amount: f32, kind: DamageKind },
    UnitDied { entity: Entity },
    ProjectileSpawned { entity: Entity },
    ProjectileHit { projectile: Entity, target: Entity },
    CoinCollected { entity: Entity, currency: CurrencyId, value: i64 },
    CurrencyChanged { currency: CurrencyId, balance: i64 },
    WaveStarted { wave: u32 },
    WaveCompleted { wave: u32 },
    /// Правило логики требует звук.
    PlaySound { sfx: Sfx },
}

/// Очередь событий кадра. Читается и очищается потребителем.
#[derive(Debug, Default)]
pub struct Events {
    queue: Vec<Event>,
}

impl Events {
    pub fn push(&mut self, e: Event) {
        self.queue.push(e);
    }

    /// Забирает все накопленные события.
    pub fn drain(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.queue)
    }

    /// Сколько событий накоплено.
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    /// События, начиная с позиции `start` (без изъятия из очереди).
    pub fn since(&self, start: usize) -> &[Event] {
        &self.queue[start.min(self.queue.len())..]
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drain_empties_queue() {
        let mut ev = Events::default();
        ev.push(Event::WaveStarted { wave: 1 });
        assert_eq!(ev.drain().len(), 1);
        assert!(ev.is_empty());
    }
}
