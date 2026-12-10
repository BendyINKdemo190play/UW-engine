//! Угол в радианах с нормализацией в диапазон [-π, π).

use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
pub struct Angle(f32);

impl Angle {
    pub const ZERO: Angle = Angle(0.0);

    pub fn from_radians(r: f32) -> Self {
        Angle(wrap(r))
    }

    pub fn from_degrees(d: f32) -> Self {
        Self::from_radians(d.to_radians())
    }

    pub fn radians(self) -> f32 {
        self.0
    }

    pub fn degrees(self) -> f32 {
        self.0.to_degrees()
    }

    pub fn add(self, delta: f32) -> Self {
        Self::from_radians(self.0 + delta)
    }

    pub fn sin_cos(self) -> (f32, f32) {
        self.0.sin_cos()
    }
}

/// Приводит угол к диапазону [-π, π).
pub fn wrap(r: f32) -> f32 {
    let mut a = (r + PI).rem_euclid(TAU) - PI;
    if a >= PI {
        a -= TAU;
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_large_angles() {
        let a = Angle::from_radians(3.0 * TAU + 0.5);
        assert!((a.radians() - 0.5).abs() < 1e-4);
    }

    #[test]
    fn wraps_negative_angles() {
        let a = Angle::from_radians(-TAU - 0.25);
        assert!((a.radians() + 0.25).abs() < 1e-4);
    }

    #[test]
    fn degrees_roundtrip() {
        let a = Angle::from_degrees(90.0);
        assert!((a.degrees() - 90.0).abs() < 1e-3);
    }
}
