//! Ядро: игровое поле и шаг симуляции.

pub mod grid;
pub mod timestep;

pub use grid::{Cell, CellRule, EntityId, Grid, PlaceError};
pub use timestep::FixedTimestep;
