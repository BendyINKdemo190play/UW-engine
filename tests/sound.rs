//! Звуки: файлы демо декодируются, проект проверяет громкость, редактор отклоняет плохие значения,
//! а проигрыватель работает без звукового устройства (тишина, без паники).

use std::io::Cursor;
use std::path::Path;

use uw_engine::audio::{sfx_for, Audio};
use uw_engine::editor::{EditError, Editor};
use uw_engine::project::{demo_project, Sfx, SoundsDef, ValidationError};
use uw_engine::sim::Event;

const DEMO_SOUNDS: [&str; 8] = [
    "shot.wav",
    "hit.wav",
    "enemy_died.wav",
    "unit_placed.wav",
    "coin.wav",
    "wave_started.wav",
    "victory.wav",
    "defeat.wav",
];

#[test]
fn demo_sounds_decode() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/demo");
    for name in DEMO_SOUNDS {
        let bytes = std::fs::read(Path::new(dir).join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        rodio::Decoder::new(Cursor::new(bytes)).unwrap_or_else(|e| panic!("{name} не декодируется: {e}"));
    }
}

#[test]
fn demo_project_points_at_every_demo_sound() {
    let p = demo_project();
    assert!(p.validate().is_empty());
    let files: Vec<&str> = p.sounds.files().collect();
    assert_eq!(files.len(), 8);
    for f in files {
        assert!(f.starts_with("assets/"), "{f}");
    }
}

#[test]
fn events_map_to_sounds() {
    assert_eq!(sfx_for(&Event::WaveStarted { wave: 1 }), Some(Sfx::WaveStarted));
    assert_eq!(sfx_for(&Event::WaveCompleted { wave: 1 }), None);
}

#[test]
fn silent_and_missing_sounds_do_not_panic() {
    let silent = Audio::silent();
    silent.play(Sfx::Victory);
    silent.handle(&Event::WaveStarted { wave: 1 });

    // Файлов нет, устройство может отсутствовать: ошибки только в stderr.
    let opened = Audio::open(&demo_project().sounds, Path::new("/nonexistent-uw-root"));
    opened.play(Sfx::Shot);
}

#[test]
fn project_rejects_volume_outside_range() {
    let mut p = demo_project();
    p.sounds.volume = 1.5;
    assert!(p.validate().iter().any(|e| matches!(e, ValidationError::BadVolume)));
    p.sounds.volume = f32::NAN;
    assert!(p.validate().iter().any(|e| matches!(e, ValidationError::BadVolume)));
}

#[test]
fn editor_sets_and_undoes_sounds() {
    let mut e = Editor::new(demo_project());
    let before = e.project().sounds.clone();

    let bad_volume = SoundsDef { volume: 2.0, ..before.clone() };
    assert!(matches!(e.set_sounds(bad_volume), Err(EditError::Invalid(_))));
    assert_eq!(e.project().sounds, before);

    let empty_name = SoundsDef { hit: Some("  ".into()), ..before.clone() };
    assert!(matches!(e.set_sounds(empty_name), Err(EditError::Invalid(_))));

    let quiet = SoundsDef { volume: 0.2, coin: None, ..before.clone() };
    e.set_sounds(quiet.clone()).unwrap();
    assert_eq!(e.project().sounds, quiet);
    assert!(e.undo());
    assert_eq!(e.project().sounds, before);
}
