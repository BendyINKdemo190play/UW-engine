//! Логика игры: граф из блоков.
//!
//! Блок-событие запускает цепочку. Блоки-действия делают эффекты и передают цепочку дальше.
//! Блок-проверка ветвит цепочку: выход 0 — «да», выход 1 — «нет». Связь соединяет выход
//! одного блока со входом другого. Цепочка не может замыкаться сама на себя.

use serde::{Deserialize, Serialize};

use crate::project::Sfx;
use crate::sim::events::Event;

/// Игровое событие, с которого начинается цепочка.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trigger {
    /// Лучник выпустил стрелу.
    ShotFired,
    /// Противник погиб.
    EnemyDied,
    /// Юнит погиб.
    UnitDied,
    /// Игрок собрал монету.
    CoinCollected,
    /// Началась волна.
    WaveStarted,
    /// Волна пройдена.
    WaveCompleted,
}

impl Trigger {
    pub const ALL: [Trigger; 6] = [
        Trigger::ShotFired,
        Trigger::EnemyDied,
        Trigger::UnitDied,
        Trigger::CoinCollected,
        Trigger::WaveStarted,
        Trigger::WaveCompleted,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Trigger::ShotFired => "Выстрел лучника",
            Trigger::EnemyDied => "Гибель противника",
            Trigger::UnitDied => "Гибель юнита",
            Trigger::CoinCollected => "Сбор монеты",
            Trigger::WaveStarted => "Начало волны",
            Trigger::WaveCompleted => "Волна пройдена",
        }
    }
}

/// Что проверяет блок «если».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quantity {
    Gold,
    Lives,
}

impl Quantity {
    pub const ALL: [Quantity; 2] = [Quantity::Gold, Quantity::Lives];

    pub fn label(self) -> &'static str {
        match self {
            Quantity::Gold => "золото",
            Quantity::Lives => "жизни",
        }
    }
}

/// Сравнение в блоке «если».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Compare {
    /// Не меньше.
    AtLeast,
    /// Не больше.
    AtMost,
}

impl Compare {
    pub const ALL: [Compare; 2] = [Compare::AtLeast, Compare::AtMost];

    pub fn label(self) -> &'static str {
        match self {
            Compare::AtLeast => "не меньше",
            Compare::AtMost => "не больше",
        }
    }

    pub fn holds(self, value: i64, limit: i64) -> bool {
        match self {
            Compare::AtLeast => value >= limit,
            Compare::AtMost => value <= limit,
        }
    }
}

/// Что делает блок.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NodeKind {
    /// Начало цепочки: происходит игровое событие.
    Trigger(Trigger),
    /// Проверка: выход 0 — «да», выход 1 — «нет».
    Check { what: Quantity, op: Compare, value: i64 },
    /// Проиграть звук.
    PlaySound(Sfx),
    /// Выдать золото (отрицательное число — списать, если хватает).
    AddGold(i64),
    /// Показать надпись по центру экрана на `seconds` секунд.
    ShowMessage { text: String, seconds: f32 },
}

impl NodeKind {
    /// Сколько выходов у блока.
    pub fn outputs(&self) -> u8 {
        match self {
            NodeKind::Check { .. } => 2,
            _ => 1,
        }
    }

    /// Есть ли у блока вход. Событие начинает цепочку, входа у него нет.
    pub fn has_input(&self) -> bool {
        !matches!(self, NodeKind::Trigger(_))
    }

    /// Что не так с настройками блока; `None`, если всё в порядке.
    pub fn problem(&self) -> Option<&'static str> {
        if let NodeKind::ShowMessage { text, seconds } = self {
            if text.trim().is_empty() {
                return Some("надпись не может быть пустой");
            }
            if !(seconds.is_finite() && *seconds > 0.0) {
                return Some("надпись должна показываться больше нуля секунд");
            }
        }
        None
    }
}

/// Блок на поле редактора. `x`, `y` — положение в окне редактора логики.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub kind: NodeKind,
}

/// Связь: выход `port` блока `from` ведёт ко входу блока `to`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub from: u32,
    pub port: u8,
    pub to: u32,
}

/// Граф логики проекта.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LogicGraph {
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub links: Vec<Link>,
}

impl LogicGraph {
    pub fn node(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// Блок, который идёт за выходом `port` блока `from`.
    pub fn next(&self, from: u32, port: u8) -> Option<u32> {
        self.links.iter().find(|l| l.from == from && l.port == port).map(|l| l.to)
    }

    /// Ошибки структуры: без них граф нельзя выполнить. Пустой список — граф годен.
    pub fn structure_problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (i, n) in self.nodes.iter().enumerate() {
            if self.nodes[..i].iter().any(|o| o.id == n.id) {
                out.push(format!("блок с номером {} повторяется", n.id));
            }
        }
        for l in &self.links {
            match self.node(l.from) {
                None => out.push(format!("связь начинается у несуществующего блока {}", l.from)),
                Some(n) if l.port >= n.kind.outputs() => {
                    out.push(format!("у блока {} нет выхода {}", l.from, l.port + 1))
                }
                Some(_) => {}
            }
            match self.node(l.to) {
                None => out.push(format!("связь ведёт к несуществующему блоку {}", l.to)),
                Some(n) if !n.kind.has_input() => {
                    out.push(format!("к событию (блок {}) нельзя подключить вход", l.to))
                }
                Some(_) => {}
            }
            let same_port = self.links.iter().filter(|o| o.from == l.from && o.port == l.port).count();
            if same_port > 1 {
                out.push(format!("из выхода {} блока {} выходит больше одной связи", l.port + 1, l.from));
            }
        }
        if self.has_cycle() {
            out.push("цепочка замыкается сама на себя".into());
        }
        out
    }

    /// Все ошибки: структура и настройки блоков.
    pub fn problems(&self) -> Vec<String> {
        let mut out = self.structure_problems();
        for n in &self.nodes {
            if let Some(reason) = n.kind.problem() {
                out.push(format!("блок {}: {reason}", n.id));
            }
        }
        out
    }

    /// Есть ли цикл по связям (поиск в глубину с цветами: 1 — в пути, 2 — готов).
    fn has_cycle(&self) -> bool {
        fn visit(g: &LogicGraph, id: u32, state: &mut Vec<(u32, u8)>) -> bool {
            match state.iter().find(|(n, _)| *n == id).map(|(_, s)| *s) {
                Some(1) => return true,
                Some(_) => return false,
                None => {}
            }
            state.push((id, 1));
            for l in g.links.iter().filter(|l| l.from == id) {
                if visit(g, l.to, state) {
                    return true;
                }
            }
            if let Some(entry) = state.iter_mut().find(|(n, _)| *n == id) {
                entry.1 = 2;
            }
            false
        }
        let mut state = Vec::new();
        self.nodes.iter().any(|n| visit(self, n.id, &mut state))
    }
}

/// Какое событие симуляции запускает цепочку.
pub fn trigger_of(event: &Event) -> Option<Trigger> {
    match event {
        Event::ProjectileSpawned { .. } => Some(Trigger::ShotFired),
        Event::EnemyDied { .. } => Some(Trigger::EnemyDied),
        Event::UnitDied { .. } => Some(Trigger::UnitDied),
        Event::CoinCollected { .. } => Some(Trigger::CoinCollected),
        Event::WaveStarted { .. } => Some(Trigger::WaveStarted),
        Event::WaveCompleted { .. } => Some(Trigger::WaveCompleted),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: u32, kind: NodeKind) -> Node {
        Node { id, x: 0.0, y: 0.0, kind }
    }

    fn msg(text: &str) -> NodeKind {
        NodeKind::ShowMessage { text: text.into(), seconds: 1.0 }
    }

    #[test]
    fn graph_roundtrips_through_json() {
        let g = LogicGraph {
            nodes: vec![
                node(1, NodeKind::Trigger(Trigger::WaveStarted)),
                node(2, NodeKind::Check { what: Quantity::Gold, op: Compare::AtLeast, value: 10 }),
                node(3, NodeKind::AddGold(5)),
            ],
            links: vec![Link { from: 1, port: 0, to: 2 }, Link { from: 2, port: 0, to: 3 }],
        };
        let json = serde_json::to_string(&g).unwrap();
        let back: LogicGraph = serde_json::from_str(&json).unwrap();
        assert_eq!(back, g);
    }

    #[test]
    fn good_chain_has_no_problems() {
        let g = LogicGraph {
            nodes: vec![node(1, NodeKind::Trigger(Trigger::ShotFired)), node(2, msg("Ок"))],
            links: vec![Link { from: 1, port: 0, to: 2 }],
        };
        assert!(g.problems().is_empty(), "{:?}", g.problems());
    }

    #[test]
    fn cycle_and_wrong_ports_are_reported() {
        let cycle = LogicGraph {
            nodes: vec![node(1, NodeKind::AddGold(1)), node(2, NodeKind::AddGold(1))],
            links: vec![Link { from: 1, port: 0, to: 2 }, Link { from: 2, port: 0, to: 1 }],
        };
        assert!(cycle.structure_problems().iter().any(|p| p.contains("замыкается")));

        let bad_port = LogicGraph {
            nodes: vec![node(1, NodeKind::AddGold(1)), node(2, NodeKind::AddGold(1))],
            links: vec![Link { from: 1, port: 1, to: 2 }],
        };
        assert!(!bad_port.structure_problems().is_empty());

        let into_trigger = LogicGraph {
            nodes: vec![node(1, NodeKind::Trigger(Trigger::ShotFired)), node(2, NodeKind::Trigger(Trigger::EnemyDied))],
            links: vec![Link { from: 1, port: 0, to: 2 }],
        };
        assert!(!into_trigger.structure_problems().is_empty());
    }

    #[test]
    fn empty_message_is_a_node_problem() {
        let g = LogicGraph {
            nodes: vec![node(1, NodeKind::Trigger(Trigger::ShotFired)), node(2, msg("  "))],
            links: vec![Link { from: 1, port: 0, to: 2 }],
        };
        assert!(g.structure_problems().is_empty());
        assert_eq!(g.problems().len(), 1);
    }
}
