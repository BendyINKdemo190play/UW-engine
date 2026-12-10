//! Симуляция: мир сущностей, компоненты, события, экономика, коллизии, урон и бой.

pub mod collision;
pub mod combat;
pub mod artillery;
pub mod components;
pub mod damage;
pub mod economy;
pub mod events;
pub mod layers;
pub mod movement;
pub mod pickup;
pub mod ram;
pub mod content;
pub mod rng;
pub mod simulation;
pub mod wave;
pub mod world;

pub use events::{Event, Events};
pub use simulation::{BuyError, Message, Simulation, Status};
pub use world::{Entity, World};
