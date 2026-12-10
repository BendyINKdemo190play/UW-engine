//! Фиксированный шаг симуляции.
//!
//! Симуляция всегда шагает с постоянным `dt`, независимо от частоты кадров.
//! Реальное время накапливается, и за один кадр выполняется столько шагов,
//! сколько в нём уложилось. Остаток переносится в следующий кадр.

use std::time::Duration;

/// Постоянный шаг симуляции: 60 шагов в секунду.
pub const DEFAULT_STEP: f32 = 1.0 / 60.0;

/// Ограничение на число шагов за один кадр. Защищает от «спирали смерти»
/// после долгой паузы (например, перетаскивания окна).
const MAX_STEPS_PER_FRAME: u32 = 8;

#[derive(Debug, Clone)]
pub struct FixedTimestep {
    step: f32,
    accumulator: f32,
}

impl FixedTimestep {
    pub fn new(step: f32) -> Self {
        assert!(step > 0.0, "шаг должен быть положительным");
        Self {
            step,
            accumulator: 0.0,
        }
    }

    pub fn step(&self) -> f32 {
        self.step
    }

    /// Добавляет прошедшее время и возвращает, сколько шагов нужно выполнить.
    pub fn advance(&mut self, frame_time: Duration) -> u32 {
        self.accumulator += frame_time.as_secs_f32();
        let mut steps = 0;
        while self.accumulator >= self.step && steps < MAX_STEPS_PER_FRAME {
            self.accumulator -= self.step;
            steps += 1;
        }
        if steps == MAX_STEPS_PER_FRAME {
            // Отбрасываем накопленное отставание, чтобы не догонять его бесконечно.
            self.accumulator = self.accumulator.min(self.step);
        }
        steps
    }

    /// Доля шага, оставшаяся в накопителе. Нужна для интерполяции отрисовки.
    pub fn alpha(&self) -> f32 {
        self.accumulator / self.step
    }
}

impl Default for FixedTimestep {
    fn default() -> Self {
        Self::new(DEFAULT_STEP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_frames_produce_one_step_each() {
        let mut t = FixedTimestep::new(0.1);
        assert_eq!(t.advance(Duration::from_secs_f32(0.1)), 1);
        assert_eq!(t.advance(Duration::from_secs_f32(0.1)), 1);
    }

    #[test]
    fn fast_frames_accumulate() {
        let mut t = FixedTimestep::new(0.1);
        let total: u32 = (0..10)
            .map(|_| t.advance(Duration::from_secs_f32(0.05)))
            .sum();
        assert_eq!(total, 5);
    }

    #[test]
    fn long_pause_is_capped() {
        let mut t = FixedTimestep::new(0.01);
        let steps = t.advance(Duration::from_secs(10));
        assert_eq!(steps, MAX_STEPS_PER_FRAME);
    }
}
