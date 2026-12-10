//! Типы юнитов, которые создаёт пользователь. В коде нет готовых видов:
//! тип задаётся в файле проекта, а поведение атаки выбирается из трёх механизмов.

use std::f32::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::sim::components::SpriteDef;

fn default_health() -> f32 {
    30.0
}

fn default_spin() -> f32 {
    TAU
}

/// Где можно поставить юнит.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Placement {
    /// Только вне дорожки.
    OffPath,
    /// Только на дорожке (как блокеры).
    OnPath,
    /// Где угодно.
    Anywhere,
}

/// Механизм атаки. Пользователь собирает из них любой тип юнита.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AttackDef {
    /// Прямой выстрел по направлению ствола: снаряд летит по прямой.
    Direct {
        damage: f32,
        /// Дальность полёта снаряда.
        range: f32,
        /// Интервал между выстрелами, секунды. При `per_turn` не используется, но обязан быть больше нуля.
        interval: f32,
        /// Стрелять раз в полный оборот вокруг своей оси, а не по интервалу.
        #[serde(default)]
        per_turn: bool,
        /// Сколько противников пробивает снаряд (0 — один).
        #[serde(default)]
        pierce: u32,
    },
    /// Навесом: выбирает ближайшего противника в дальности и бьёт по области по параболе.
    Lob {
        damage: f32,
        /// Радиус взрыва.
        radius: f32,
        /// Дальность, на которой орудие видит противника.
        range: f32,
        interval: f32,
        /// Время полёта снаряда, секунды.
        flight_time: f32,
    },
    /// Контактный: меч наносит урон тому, кого касается, с интервалом.
    Contact { damage: f32, interval: f32 },
}

impl AttackDef {
    /// Что не так с атакой; `None`, если всё годно.
    pub fn problem(&self) -> Option<&'static str> {
        let pos = |v: f32| v.is_finite() && v > 0.0;
        let ok = match self {
            AttackDef::Direct { damage, range, interval, .. } => pos(*damage) && pos(*range) && pos(*interval),
            AttackDef::Lob { damage, radius, range, interval, flight_time } => {
                pos(*damage) && pos(*radius) && pos(*range) && pos(*interval) && pos(*flight_time)
            }
            AttackDef::Contact { damage, interval } => pos(*damage) && pos(*interval),
        };
        if ok {
            None
        } else {
            Some("урон, дальность, радиус, интервал и время полёта должны быть больше нуля")
        }
    }
}

/// Тип юнита: то, что игрок покупает и ставит.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnitTypeDef {
    /// Имя; по нему юниты на поле ссылаются на тип. Уникальность проверяет проект.
    pub name: String,
    /// Цена покупки в золоте (0 — бесплатно).
    pub cost: i64,
    pub placement: Placement,
    /// Здоровье юнита.
    #[serde(default = "default_health")]
    pub health: f32,
    /// Скорость вращения вокруг своей оси, радиан в секунду. Отрицательная — в другую сторону.
    #[serde(default = "default_spin")]
    pub spin: f32,
    /// Картинка юнита (лента кадров). Без неё рисуется фигура.
    #[serde(default)]
    pub sprite: Option<SpriteDef>,
    pub attack: AttackDef,
}

impl UnitTypeDef {
    /// Что не так с типом; `None`, если он годен.
    pub fn problem(&self) -> Option<&'static str> {
        if self.name.trim().is_empty() {
            return Some("у типа юнита должно быть имя");
        }
        if self.cost < 0 {
            return Some("цена не может быть отрицательной");
        }
        if !(self.health.is_finite() && self.health > 0.0) {
            return Some("здоровье должно быть больше нуля");
        }
        if !self.spin.is_finite() {
            return Some("скорость вращения должна быть числом");
        }
        self.attack.problem()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archer() -> UnitTypeDef {
        UnitTypeDef {
            name: "Лучник".into(),
            cost: 40,
            placement: Placement::OffPath,
            health: 30.0,
            spin: TAU,
            sprite: None,
            attack: AttackDef::Direct { damage: 6.0, range: 24.0, interval: 1.0, per_turn: true, pierce: 0 },
        }
    }

    #[test]
    fn type_roundtrips_through_json() {
        let t = UnitTypeDef {
            attack: AttackDef::Lob { damage: 9.0, radius: 1.5, range: 6.0, interval: 2.0, flight_time: 1.2 },
            placement: Placement::Anywhere,
            ..archer()
        };
        let json = serde_json::to_string(&t).unwrap();
        let back: UnitTypeDef = serde_json::from_str(&json).unwrap();
        assert_eq!(back, t);
    }

    #[test]
    fn optional_fields_have_defaults() {
        let json = r#"{"name":"Мина","cost":10,"placement":"Anywhere","attack":{"Contact":{"damage":3.0,"interval":0.5}}}"#;
        let t: UnitTypeDef = serde_json::from_str(json).unwrap();
        assert_eq!(t.health, 30.0);
        assert_eq!(t.spin, TAU);
        assert!(t.sprite.is_none());
    }

    #[test]
    fn bad_values_are_reported() {
        assert!(archer().problem().is_none());
        assert!(UnitTypeDef { name: " ".into(), ..archer() }.problem().is_some());
        assert!(UnitTypeDef { cost: -1, ..archer() }.problem().is_some());
        assert!(UnitTypeDef { health: 0.0, ..archer() }.problem().is_some());
        assert!(UnitTypeDef { spin: f32::NAN, ..archer() }.problem().is_some());
        let zero_radius = UnitTypeDef {
            attack: AttackDef::Lob { damage: 1.0, radius: 0.0, range: 1.0, interval: 1.0, flight_time: 1.0 },
            ..archer()
        };
        assert!(zero_radius.problem().is_some());
        let zero_contact = UnitTypeDef { attack: AttackDef::Contact { damage: 1.0, interval: 0.0 }, ..archer() };
        assert!(zero_contact.problem().is_some());
    }
}
