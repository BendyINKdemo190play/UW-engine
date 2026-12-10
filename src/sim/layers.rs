//! Стандартные слои коллизий. Пользовательские слои задаются в проекте битами 0..32.

pub const UNIT: u32 = 1 << 0;
pub const ENEMY: u32 = 1 << 1;
pub const PROJECTILE: u32 = 1 << 2;
pub const COIN: u32 = 1 << 3;
pub const COLLECTOR: u32 = 1 << 4;
