//! Окно игры (minifb). Используется и `uw play`, и собранной игрой.
//!
//! Управление:
//!   мышь над монетой — собрать её (курсор собирает монеты, которых касается);
//!   клик по значку юнита в магазине — выбрать; клик по полю — купить выбранный юнит;
//!   1 / 2 — выбрать лучника / мечника; Пробел — пауза; H — показать хитбоксы; Esc — выход.
//!
//! Симуляция идёт с фиксированным шагом; окно только показывает состояние
//! и передаёт в симуляцию ввод игрока.

use std::time::Instant;

use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Window, WindowOptions};

use crate::core::FixedTimestep;
use crate::geometry::Vec2;
use crate::audio::Audio;
use crate::project::{scene_bounds, ProjectDef, Sfx};
use crate::render::{draw_scene, shop_slots, Assets, Canvas, Color, Hud, View};
use crate::sim::{Simulation, Status};

const WIDTH: usize = 960;
const HEIGHT: usize = 540;
/// Сколько секунд красная подсветка остаётся после неудачной покупки.
const DENIED_FLASH_SECONDS: f32 = 0.6;

/// Запускает окно для проекта. Возвращает `Err`, если проект не собирается или окно не открылось.
pub fn run_window(project: &ProjectDef, asset_root: &std::path::Path) -> Result<(), String> {
    let mut sim: Simulation = project
        .build()
        .map_err(|errs| format!("проект не проходит проверку: {} ошибок", errs.len()))?;

    let mut window = Window::new(
        &format!("{} — UW Engine", project.name),
        WIDTH,
        HEIGHT,
        WindowOptions {
            resize: false,
            ..WindowOptions::default()
        },
    )
    .map_err(|e| e.to_string())?;
    window.set_target_fps(60);

    let mut timestep = FixedTimestep::default();
    let mut canvas = Canvas::new(WIDTH as u32, HEIGHT as u32, Color::rgb(0, 0, 0));
    let mut buffer: Vec<u32> = vec![0; WIDTH * HEIGHT];
    let mut paused = false;
    let mut hitboxes = false;
    let mut selected: Option<usize> = None;
    let mut denied_until: f32 = -1.0;
    let mut mouse_was_down = false;
    let mut assets = Assets::new(asset_root);
    let audio = Audio::open(&project.sounds, asset_root);
    // События, накопленные при постановке стартовых юнитов, звуков не дают.
    sim.events.drain();
    let mut last_status = sim.status;
    let mut last = Instant::now();

    let g = project.grid;
    // Масштаб подбирается под всю сцену: поле, область фона и украшения.
    let (min, max) = scene_bounds(&g, &project.visuals);
    let scale = ((WIDTH as f32 - 40.0) / (max.x - min.x)).min((HEIGHT as f32 - 40.0) / (max.y - min.y));
    let view = View {
        scale,
        offset: Vec2::new(min.x - 20.0 / scale, min.y - 20.0 / scale),
    };

    while window.is_open() && !window.is_key_down(Key::Escape) {
        if window.is_key_pressed(Key::Space, KeyRepeat::No) {
            paused = !paused;
        }
        if window.is_key_pressed(Key::H, KeyRepeat::No) {
            hitboxes = !hitboxes;
        }
        // Клавиши 1–9 выбирают первые девять типов юнитов по порядку в проекте.
        const HOTKEYS: [Key; 9] = [Key::Key1, Key::Key2, Key::Key3, Key::Key4, Key::Key5, Key::Key6, Key::Key7, Key::Key8, Key::Key9];
        for (index, key) in HOTKEYS.iter().enumerate() {
            if index < sim.unit_types.len() && window.is_key_pressed(*key, KeyRepeat::No) {
                selected = Some(index);
            }
        }

        // Ввод игрока: курсор и покупка по нажатию кнопки мыши.
        let mouse = window.get_mouse_pos(MouseMode::Clamp);
        let mouse_down = window.get_mouse_down(MouseButton::Left);
        if let Some((mx, my)) = mouse {
            let world = Vec2::new(mx / view.scale + view.offset.x, my / view.scale + view.offset.y);
            sim.set_cursor(world);
            if mouse_down && !mouse_was_down {
                let shop_hit = shop_slots(HEIGHT as f32, sim.unit_types.len()).into_iter().find(|(_, (x0, y0, x1, y1))| {
                    mx >= *x0 && mx <= *x1 && my >= *y0 && my <= *y1
                });
                if let Some((index, _)) = shop_hit {
                    selected = Some(index);
                } else if let Some(ty) = selected {
                    let col = ((world.x - g.origin.x) / g.cell_size).floor();
                    let row = ((world.y - g.origin.y) / g.cell_size).floor();
                    if col >= 0.0 && row >= 0.0 && sim.buy_unit(ty, col as u32, row as u32).is_err() {
                        denied_until = sim.time + DENIED_FLASH_SECONDS;
                    }
                }
            }
        }
        mouse_was_down = mouse_down;

        let now = Instant::now();
        let frame = now - last;
        last = now;
        if !paused {
            for _ in 0..timestep.advance(frame) {
                sim.step(timestep.step());
            }
        }
        for event in sim.events.drain() {
            audio.handle(&event);
        }
        if sim.status != last_status {
            last_status = sim.status;
            match sim.status {
                Status::Won => audio.play(Sfx::Victory),
                Status::Lost => audio.play(Sfx::Defeat),
                Status::Playing => {}
            }
        }

        let hud = Hud {
            selected,
            denied: sim.time < denied_until,
            paused,
        };
        draw_scene(&mut canvas, &sim, &g, &project.visuals, &project.path, view, hitboxes, hud, &mut assets);
        for (dst, px) in buffer.iter_mut().zip(canvas.pixels.chunks_exact(4)) {
            *dst = ((px[0] as u32) << 16) | ((px[1] as u32) << 8) | px[2] as u32;
        }
        window
            .update_with_buffer(&buffer, WIDTH, HEIGHT)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
