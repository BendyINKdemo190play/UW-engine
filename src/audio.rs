//! Звуки: проигрывание эффектов по игровым событиям.
//!
//! Если звукового устройства нет (сервер без звука, виртуальная машина), игра идёт
//! без звука и не падает: причина печатается в stderr один раз при открытии.
//! Файлы читаются при старте, декодер создаётся на каждый проигрыш: эффекты короткие.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

use rodio::{DeviceSinkBuilder, MixerDeviceSink, Source};

use crate::project::{Sfx, SoundsDef};
use crate::sim::events::Event;

pub struct Audio {
    device: Option<MixerDeviceSink>,
    clips: HashMap<Sfx, Arc<[u8]>>,
    volume: f32,
}

impl Audio {
    /// Без звука: все вызовы ничего не делают.
    pub fn silent() -> Self {
        Self { device: None, clips: HashMap::new(), volume: 0.0 }
    }

    /// Открывает устройство и загружает звуки проекта из папки `root`.
    /// Звук, который не читается или не декодируется, пропускается с сообщением.
    pub fn open(sounds: &SoundsDef, root: &Path) -> Self {
        let device = match DeviceSinkBuilder::open_default_sink() {
            Ok(d) => Some(d),
            Err(e) => {
                eprintln!("Звук отключён: нет звукового устройства ({e}).");
                None
            }
        };
        let mut clips = HashMap::new();
        for sfx in Sfx::ALL {
            let Some(file) = sounds.file(sfx) else { continue };
            let path = root.join(file);
            let bytes: Arc<[u8]> = match std::fs::read(&path) {
                Ok(b) => b.into(),
                Err(e) => {
                    eprintln!("Не удалось прочитать звук {}: {e}", path.display());
                    continue;
                }
            };
            if let Err(e) = rodio::Decoder::new(Cursor::new(Arc::clone(&bytes))) {
                eprintln!("Звук {} не декодируется: {e}", path.display());
                continue;
            }
            clips.insert(sfx, bytes);
        }
        Self { device, clips, volume: sounds.volume }
    }

    /// Проигрывает эффект. Ничего не делает, если звука или устройства нет.
    pub fn play(&self, sfx: Sfx) {
        let (Some(device), Some(bytes)) = (&self.device, self.clips.get(&sfx)) else {
            return;
        };
        if let Ok(source) = rodio::Decoder::new(Cursor::new(Arc::clone(bytes))) {
            device.mixer().add(source.amplify(self.volume));
        }
    }

    /// Проигрывает звук, если событие симуляции его требует.
    pub fn handle(&self, event: &Event) {
        if let Some(sfx) = sfx_for(event) {
            self.play(sfx);
        }
    }
}

/// Какой звук нужен для события симуляции. Остальные события звука не имеют.
pub fn sfx_for(event: &Event) -> Option<Sfx> {
    match event {
        Event::ProjectileSpawned { .. } => Some(Sfx::Shot),
        Event::UnitDamaged { .. } => Some(Sfx::Hit),
        Event::EnemyDied { .. } => Some(Sfx::EnemyDied),
        Event::UnitPlaced { .. } => Some(Sfx::UnitPlaced),
        Event::CoinCollected { .. } => Some(Sfx::Coin),
        Event::WaveStarted { .. } => Some(Sfx::WaveStarted),
        Event::PlaySound { sfx } => Some(*sfx),
        _ => None,
    }
}
