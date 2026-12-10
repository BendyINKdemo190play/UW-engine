//! Компоненты игровых сущностей. Это только данные; логика — в `systems`.

use std::collections::BTreeMap;

use crate::geometry::{Angle, Shape, Vec2};
use serde::{Deserialize, Serialize};

/// Позиция и базовый поворот объекта в мире.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub position: Vec2,
    pub rotation: Angle,
}

/// Постоянное вращение. Скорость в радианах в секунду, знак задаёт направление.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spin {
    pub speed: f32,
}

/// Набор коллайдеров сущности. Каждый задаёт форму и смещение от центра.
#[derive(Debug, Clone, PartialEq)]
pub struct Colliders {
    pub parts: Vec<ColliderPart>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColliderPart {
    pub shape: Shape,
    /// Смещение относительно центра сущности, в локальных координатах.
    pub offset: Vec2,
    /// Слой, которому принадлежит коллайдер.
    pub layer: u32,
    /// Слои, с которыми коллайдер сталкивается.
    pub mask: u32,
}

/// Здоровье и защита.
#[derive(Debug, Clone, PartialEq)]
pub struct Health {
    pub current: f32,
    pub max: f32,
    /// Защита: снижает входящий урон на указанное значение (не ниже нуля).
    pub armor: f32,
    /// Оставшееся время неуязвимости, секунды.
    pub invulnerable: f32,
}

impl Health {
    pub fn new(max: f32) -> Self {
        Self {
            current: max,
            max,
            armor: 0.0,
            invulnerable: 0.0,
        }
    }

    pub fn is_dead(&self) -> bool {
        self.current <= 0.0
    }
}

/// Тип урона: может модифицироваться защитой и мультипликаторами.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DamageKind {
    Physical,
    Fire,
    Poison,
}

/// Снаряд: летит по прямой с постоянной скоростью до попадания или истечения времени.
#[derive(Debug, Clone, PartialEq)]
pub struct Projectile {
    pub velocity: Vec2,
    pub damage: f32,
    pub kind: DamageKind,
    /// Сколько целей может пробить снаряд, прежде чем исчезнуть.
    pub pierce: u32,
    /// Сущности, которые уже получили урон от этого снаряда.
    pub hit: Vec<crate::sim::Entity>,
}

/// Время жизни сущности, секунды. По истечении сущность удаляется.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lifetime {
    pub remaining: f32,
}

/// Политика стрельбы: когда оружие срабатывает.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum FireTrigger {
    /// Срабатывает раз в `cooldown` секунд.
    Cooldown { cooldown: f32 },
    /// Срабатывает один раз за каждый полный оборот вокруг своей оси.
    OncePerTurn,
}

/// Оружие: что выпускать и когда. Снаряд летит в направлении `aim`
/// (поворот сущности на момент выстрела).
#[derive(Debug, Clone, PartialEq)]
pub struct Attack {
    pub trigger: FireTrigger,
    pub damage: f32,
    pub kind: DamageKind,
    pub projectile_speed: f32,
    pub projectile_lifetime: f32,
    pub pierce: u32,
    /// Смещение точки выстрела от центра сущности.
    pub muzzle_offset: f32,
    /// Слой, которым помечается снаряд.
    pub projectile_layer: u32,
    /// Слои, по которым снаряд наносит урон.
    pub projectile_mask: u32,
    /// Накопитель для `Cooldown` и `OncePerTurn`.
    pub timer: f32,
    /// Сколько полных оборотов уже пройдено (для `OncePerTurn`).
    pub turns: f32,
}

/// Контактная атака: урон целям, с которыми касаются коллайдеры сущности.
/// Какие слои бьются — решают маски коллайдеров, а не отдельное поле здесь.
#[derive(Debug, Clone, PartialEq)]
pub struct ContactAttack {
    pub damage: f32,
    pub kind: DamageKind,
    /// Интервал между ударами, секунды.
    pub interval: f32,
    pub timer: f32,
}

/// Игровая единица, стоящая на клетке поля.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unit {
    pub cell_col: u32,
    pub cell_row: u32,
    /// Индекс типа юнита в `unit_types` (для цвета на кадре).
    pub kind: usize,
}

/// Противник, идущий по дорожке.
#[derive(Debug, Clone, PartialEq)]
pub struct Enemy {
    pub speed: f32,
    /// Индекс следующей точки маршрута.
    pub waypoint: usize,
    /// Сущность, которую противник сейчас блокирует (если есть).
    pub blocked_by: Option<crate::sim::Entity>,
}

/// Маршрут: точки, по которым идёт противник.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Path {
    pub points: Vec<Vec2>,
}

/// Отрезок кадров для одного состояния (покой, ходьба, атака): кадры `first..first + count`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub first: u32,
    pub count: u32,
    pub fps: f32,
}

/// Спрайт-лист: PNG, разрезанный сеткой `cols × rows`. Кадры идут слева направо, сверху вниз.
/// Кадр выбирается по времени симуляции, поэтому анимация не зависит от частоты кадров окна.
/// `clips` — необязательные отрезки по состояниям: `idle` (юнит), `walk` и `attack` (противник).
/// Состояние без отрезка показывает весь лист по `frames` и `fps`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpriteDef {
    /// Путь к PNG относительно папки проекта.
    pub file: String,
    pub cols: u32,
    pub rows: u32,
    /// Сколько кадров использовать (первые по порядку); анимация зацикливается.
    pub frames: u32,
    /// Кадров в секунду.
    pub fps: f32,
    /// Размер на поле, в клетках.
    pub size: f32,
    /// Отрезки кадров по состояниям. Необязательное поле.
    #[serde(default)]
    pub clips: BTreeMap<String, Clip>,
}

/// Сущность, которую нужно нарисовать спрайтом.
#[derive(Debug, Clone, PartialEq)]
pub struct SpriteRef {
    pub def: SpriteDef,
}

/// Монета: падает вниз и может быть собрана один раз.
#[derive(Debug, Clone, PartialEq)]
pub struct Coin {
    pub currency: CurrencyId,
    pub value: i64,
    pub fall_speed: f32,
    pub collected: bool,
    /// Монета удаляется, когда её Y превышает это значение.
    pub despawn_y: f32,
}

/// Идентификатор типа валюты.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CurrencyId(pub u32);

/// Сборщик: сущность, которая собирает монеты при касании (например, курсор игрока).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Collector {
    pub layer: u32,
    pub radius: f32,
}

/// Спавнер монет: через заданный интервал падает новая монета сверху.
#[derive(Debug, Clone, PartialEq)]
pub struct CoinSpawner {
    pub interval: f32,
    pub timer: f32,
    pub currency: CurrencyId,
    pub value: i64,
    pub fall_speed: f32,
    /// Диапазон X, где появляются монеты.
    pub x_min: f32,
    pub x_max: f32,
    /// Y, на котором появляются монеты (обычно над верхним краем поля).
    pub spawn_y: f32,
    /// Y, ниже которого монета удаляется.
    pub despawn_y: f32,
}

/// Навесное орудие: раз в `interval` секунд выбирает ближайшего противника в `range`
/// и выпускает снаряд по параболе. `timer` — время до следующего выстрела.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Artillery {
    pub damage: f32,
    pub radius: f32,
    pub range: f32,
    pub interval: f32,
    pub flight_time: f32,
    pub timer: f32,
}

/// Снаряд по параболе: летит от `start` к `target` за `duration` секунд.
/// Сама позиция в мире идёт по прямой на землю; `height` — высота дуги для отрисовки.
/// По прибытии взрывается и бьёт всех противников в радиусе `radius` вокруг `target`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LobShell {
    pub start: crate::geometry::Vec2,
    pub target: crate::geometry::Vec2,
    pub elapsed: f32,
    pub duration: f32,
    pub damage: f32,
    pub radius: f32,
    pub height: f32,
}

/// Таран: противник не останавливается перед юнитами, а сбивает их. Урон и интервал
/// берутся из описания противника; `timer` — время до следующего удара.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ram {
    pub damage: f32,
    pub kind: DamageKind,
    pub interval: f32,
    pub timer: f32,
}
