//! Определения контента: противники, лучник, мечник.
//!
//! Это данные, а не отдельные классы. В редакторе они будут храниться в файлах
//! проекта; здесь — типы, которыми их описывают, и функции, которые собирают
//! из них сущности.

use crate::geometry::{Shape, Vec2};
use serde::{Deserialize, Serialize};
use crate::project::unit_types::{AttackDef, UnitTypeDef};
use crate::sim::components::{
    Artillery, Attack, ColliderPart, Colliders, ContactAttack, DamageKind, Enemy, FireTrigger, Health, Path,
    Ram, Spin, SpriteDef, SpriteRef, Transform, Unit,
};
use crate::sim::layers::{ENEMY, PROJECTILE, UNIT};
use crate::sim::rng::Rng;
use crate::sim::{Entity, World};
use crate::geometry::Angle;

/// Правило выбора скорости противника.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SpeedRule {
    Fixed(f32),
    /// Случайное значение из диапазона.
    Range { min: f32, max: f32 },
    /// Случайный элемент из списка.
    List(Vec<f32>),
    /// Элемент списка с весом вероятности.
    Weighted(Vec<(f32, f32)>),
}

impl SpeedRule {
    pub fn pick(&self, rng: &mut Rng) -> f32 {
        match self {
            SpeedRule::Fixed(v) => *v,
            SpeedRule::Range { min, max } => rng.range_f32(*min, *max),
            SpeedRule::List(values) => {
                if values.is_empty() {
                    0.0
                } else {
                    let i = (rng.next_u64() % values.len() as u64) as usize;
                    values[i]
                }
            }
            SpeedRule::Weighted(pairs) => {
                let weights: Vec<f32> = pairs.iter().map(|(_, w)| *w).collect();
                match rng.weighted_index(&weights) {
                    Some(i) => pairs[i].0,
                    None => 0.0,
                }
            }
        }
    }
}

impl SpeedRule {
    /// Что не так с правилом; `None`, если правило годно. Скорость обязана быть
    /// конечной и больше нуля, иначе противник не дойдёт до конца и волна не кончится.
    pub fn problem(&self) -> Option<&'static str> {
        let good = |v: f32| v.is_finite() && v > 0.0;
        match self {
            SpeedRule::Fixed(v) => (!good(*v)).then_some("скорость должна быть больше нуля"),
            SpeedRule::Range { min, max } => {
                if !good(*min) || !max.is_finite() {
                    Some("минимум диапазона должен быть больше нуля")
                } else if max < min {
                    Some("максимум диапазона не может быть меньше минимума")
                } else {
                    None
                }
            }
            SpeedRule::List(values) => {
                if values.is_empty() {
                    Some("список скоростей пуст")
                } else if values.iter().any(|v| !good(*v)) {
                    Some("каждая скорость в списке должна быть больше нуля")
                } else {
                    None
                }
            }
            SpeedRule::Weighted(pairs) => {
                if pairs.is_empty() {
                    Some("список с весами пуст")
                } else if pairs.iter().any(|(v, _)| !good(*v)) {
                    Some("каждая скорость в списке должна быть больше нуля")
                } else if pairs.iter().any(|(_, w)| !w.is_finite() || *w < 0.0) {
                    Some("веса не могут быть отрицательными")
                } else if pairs.iter().all(|(_, w)| *w == 0.0) {
                    Some("хотя бы один вес должен быть больше нуля")
                } else {
                    None
                }
            }
        }
    }
}

/// Описание типа противника.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnemyDef {
    pub health: f32,
    pub speed: SpeedRule,
    /// Урон по блокирующему юниту.
    pub damage: f32,
    pub damage_kind: DamageKind,
    /// Интервал между ударами по юниту, секунды.
    pub attack_interval: f32,
    pub radius: f32,
    /// Спрайт противника. Без него рисуется цветной круг.
    #[serde(default)]
    pub sprite: Option<SpriteDef>,
    /// Таран (машина): не останавливается перед юнитами, а сбивает их.
    /// Урон и интервал — те же `damage` и `attack_interval`.
    #[serde(default)]
    pub ram: bool,
}

/// Создаёт противника на первой точке маршрута.
pub fn spawn_enemy(world: &mut World, def: &EnemyDef, path: &Path, rng: &mut Rng) -> Entity {
    let start = path.points.first().copied().unwrap_or(Vec2::ZERO);
    let e = world.spawn();
    world.insert(
        e,
        Transform {
            position: start,
            rotation: Angle::ZERO,
        },
    );
    world.insert(e, path.clone());
    if let Some(s) = &def.sprite {
        world.insert(e, SpriteRef { def: s.clone() });
    }
    world.insert(e, Health::new(def.health));
    world.insert(
        e,
        Enemy {
            speed: def.speed.pick(rng),
            waypoint: 1,
            blocked_by: None,
        },
    );
    if def.ram {
        world.insert(
            e,
            Ram {
                damage: def.damage,
                kind: def.damage_kind,
                interval: def.attack_interval,
                timer: 0.0,
            },
        );
    }
    world.insert(
        e,
        Colliders {
            parts: vec![ColliderPart {
                shape: Shape::Circle { radius: def.radius },
                offset: Vec2::ZERO,
                layer: ENEMY,
                mask: UNIT,
            }],
        },
    );
    world.insert(
        e,
        ContactAttack {
            damage: def.damage,
            kind: def.damage_kind,
            interval: def.attack_interval,
            timer: 0.0,
        },
    );
    e
}

/// Собирает юнит по описанию типа. Поведение атаки зависит только от `ty.attack`.
pub fn spawn_unit(world: &mut World, ty: &UnitTypeDef, position: Vec2, spin: f32) -> Entity {
    let e = world.spawn();
    world.insert(e, Transform { position, rotation: Angle::ZERO });
    world.insert(e, Spin { speed: spin });
    world.insert(e, Health::new(ty.health));
    world.insert(e, Unit { cell_col: 0, cell_row: 0, kind: 0 });
    let mut parts = vec![ColliderPart {
        shape: Shape::Circle { radius: 0.4 },
        offset: Vec2::ZERO,
        layer: UNIT,
        mask: 0,
    }];
    match &ty.attack {
        AttackDef::Direct { damage, range, interval, per_turn, pierce } => {
            let trigger = if *per_turn {
                FireTrigger::OncePerTurn
            } else {
                FireTrigger::Cooldown { cooldown: *interval }
            };
            world.insert(
                e,
                Attack {
                    trigger,
                    damage: *damage,
                    kind: DamageKind::Physical,
                    projectile_speed: PROJECTILE_SPEED,
                    projectile_lifetime: range / PROJECTILE_SPEED,
                    pierce: *pierce,
                    muzzle_offset: 1.0,
                    projectile_layer: PROJECTILE,
                    projectile_mask: ENEMY,
                    timer: 0.0,
                    turns: 0.0,
                },
            );
        }
        AttackDef::Lob { damage, radius, range, interval, flight_time } => {
            world.insert(
                e,
                Artillery {
                    damage: *damage,
                    radius: *radius,
                    range: *range,
                    interval: *interval,
                    flight_time: *flight_time,
                    timer: 0.0,
                },
            );
        }
        AttackDef::Contact { damage, interval } => {
            // Меч: маска ENEMY — наносит урон противникам; layer UNIT — блокирует их движение.
            parts.push(ColliderPart {
                shape: Shape::Rect { half_width: 0.9, half_height: 0.12 },
                offset: Vec2::new(0.9, 0.0),
                layer: UNIT,
                mask: ENEMY,
            });
            world.insert(
                e,
                ContactAttack { damage: *damage, kind: DamageKind::Physical, interval: *interval, timer: 0.0 },
            );
        }
    }
    world.insert(e, Colliders { parts });
    e
}

/// Скорость снаряда прямого выстрела, клеток в секунду.
const PROJECTILE_SPEED: f32 = 8.0;
