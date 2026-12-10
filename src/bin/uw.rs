//! Командная утилита UW Engine.
//!
//!   uw new-demo <файл.json>        — записать демо-проект
//!   uw validate <файл.json>        — проверить проект
//!   uw run <файл.json>             — прогнать симуляцию без окна и вывести итог
//!   uw build <файл.json> <игра.exe> — собрать самостоятельную игру
//!   uw play <файл.json>            — открыть окно с игрой (Пробел — пауза, H — хитбоксы, Esc — выход)
//!   uw snapshot <файл.json> <кадр.png> [секунды] [--hitboxes] — сохранить кадр
//!
//! Если исполняемый файл сам является собранной игрой, он запускает встроенный проект.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use uw_engine::package;
use uw_engine::render::{draw_scene, Assets, Canvas, Hud, View};
use uw_engine::geometry::Vec2;
use uw_engine::project::{demo_project, storage, ProjectDef};
use uw_engine::sim::Status;

const DT: f32 = 1.0 / 60.0;
const MAX_SECONDS: u32 = 60 * 600;

fn main() -> ExitCode {
    // Режим игрока: этот файл — собранная игра.
    if let Ok(exe) = env::current_exe() {
        if let Ok(bytes) = fs::read(&exe) {
            if let Some(json) = package::extract(&bytes) {
                return play_embedded(json);
            }
        }
    }

    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("new-demo") if args.len() == 2 => cmd_new_demo(Path::new(&args[1])),
        Some("validate") if args.len() == 2 => cmd_validate(Path::new(&args[1])),
        Some("run") if args.len() == 2 => cmd_run(Path::new(&args[1])),
        Some("build") if args.len() == 3 => cmd_build(Path::new(&args[1]), Path::new(&args[2])),
        Some("snapshot") if args.len() >= 3 => cmd_snapshot(&args[1..]),
        Some("play") if args.len() == 2 => cmd_play(Path::new(&args[1])),
        _ => {
            eprintln!("{}", USAGE);
            ExitCode::from(2)
        }
    }
}

const USAGE: &str = "Использование:
  uw new-demo <файл.json>
  uw validate <файл.json>
  uw run <файл.json>
  uw build <файл.json> <игра.exe>
  uw snapshot <файл.json> <кадр.png> [секунды] [--hitboxes]
  uw play <файл.json>";

fn cmd_play(path: &Path) -> ExitCode {
    let Some(project) = load_or_report(path) else {
        return ExitCode::FAILURE;
    };
    match uw_engine::window::run_window(&project, &root_of(&path.to_string_lossy())) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Не удалось открыть окно: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Папка, относительно которой заданы пути спрайтов: папка файла проекта.
fn root_of(project_file: &str) -> PathBuf {
    Path::new(project_file)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Папка с исполняемым файлом: там лежат спрайты собранной игры.
fn exe_dir_or_here() -> PathBuf {
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn load_or_report(path: &Path) -> Option<ProjectDef> {
    match storage::load_with_recovery(path) {
        Ok((project, recovered)) => {
            if recovered {
                println!("Основной файл повреждён, загружено автосохранение.");
            }
            Some(project)
        }
        Err(e) => {
            eprintln!("Не удалось открыть проект: {e:?}");
            None
        }
    }
}

/// Картинки демо-проекта, встроенные в программу.
const DEMO_ASSETS: &[(&str, &[u8])] = &[
    ("enemy.png", include_bytes!("../../assets/demo/enemy.png")),
    ("archer.png", include_bytes!("../../assets/demo/archer.png")),
    ("swordsman.png", include_bytes!("../../assets/demo/swordsman.png")),
    ("shot.wav", include_bytes!("../../assets/demo/shot.wav")),
    ("hit.wav", include_bytes!("../../assets/demo/hit.wav")),
    ("enemy_died.wav", include_bytes!("../../assets/demo/enemy_died.wav")),
    ("unit_placed.wav", include_bytes!("../../assets/demo/unit_placed.wav")),
    ("coin.wav", include_bytes!("../../assets/demo/coin.wav")),
    ("wave_started.wav", include_bytes!("../../assets/demo/wave_started.wav")),
    ("victory.wav", include_bytes!("../../assets/demo/victory.wav")),
    ("defeat.wav", include_bytes!("../../assets/demo/defeat.wav")),
];

fn cmd_new_demo(path: &Path) -> ExitCode {
    let dir = root_of(&path.to_string_lossy());
    let assets_dir = dir.join("assets");
    if let Err(e) = fs::create_dir_all(&assets_dir) {
        eprintln!("Не удалось создать папку assets: {e}");
        return ExitCode::FAILURE;
    }
    for (name, bytes) in DEMO_ASSETS {
        if let Err(e) = fs::write(assets_dir.join(name), bytes) {
            eprintln!("Не удалось записать {name}: {e}");
            return ExitCode::FAILURE;
        }
    }
    match storage::save(&demo_project(), path) {
        Ok(()) => {
            println!("Демо-проект записан: {}", path.display());
            println!("Картинки записаны в: {}", assets_dir.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Ошибка записи: {e:?}");
            ExitCode::FAILURE
        }
    }
}

fn cmd_validate(path: &Path) -> ExitCode {
    let Some(project) = load_or_report(path) else {
        return ExitCode::FAILURE;
    };
    let errs = project.validate();
    if errs.is_empty() {
        println!("Проект «{}» корректен.", project.name);
        ExitCode::SUCCESS
    } else {
        println!("Найдено ошибок: {}", errs.len());
        for e in &errs {
            println!("  - {}", e.message());
        }
        ExitCode::FAILURE
    }
}

fn cmd_run(path: &Path) -> ExitCode {
    let Some(project) = load_or_report(path) else {
        return ExitCode::FAILURE;
    };
    match project.build() {
        Ok(mut sim) => {
            sim.run(MAX_SECONDS, DT);
            print_result(&sim);
            ExitCode::SUCCESS
        }
        Err(errs) => {
            println!("Проект не прошёл проверку, ошибок: {}", errs.len());
            ExitCode::FAILURE
        }
    }
}

fn cmd_build(project_path: &Path, out: &Path) -> ExitCode {
    let Some(project) = load_or_report(project_path) else {
        return ExitCode::FAILURE;
    };
    let errs = project.validate();
    if !errs.is_empty() {
        println!("Сборка остановлена: проект содержит ошибки ({}).", errs.len());
        for e in &errs {
            println!("  - {}", e.message());
        }
        return ExitCode::FAILURE;
    }
    let json = match serde_json::to_string_pretty(&project) {
        Ok(j) => j,
        Err(e) => {
            eprintln!("Не удалось сериализовать проект: {e}");
            return ExitCode::FAILURE;
        }
    };
    let engine = match env::current_exe().and_then(fs::read) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Не удалось прочитать исполняемый файл движка: {e}");
            return ExitCode::FAILURE;
        }
    };
    // Все спрайты, на которые ссылается проект, должны лежать рядом с проектом.
    let project_dir = root_of(&project_path.to_string_lossy());
    let missing: Vec<String> = referenced_files(&project)
        .into_iter()
        .filter(|f| !project_dir.join(f).is_file())
        .collect();
    if !missing.is_empty() {
        println!("Сборка остановлена: не найдены картинки:");
        for f in &missing {
            println!("  - {f}");
        }
        return ExitCode::FAILURE;
    }
    let image = package::embed(&engine, &json);
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        if let Err(e) = fs::create_dir_all(parent) {
            eprintln!("Не удалось создать папку для игры: {e}");
            return ExitCode::FAILURE;
        }
    }
    if let Err(e) = fs::write(out, &image) {
        eprintln!("Ошибка записи игры: {e}");
        return ExitCode::FAILURE;
    }
    // Картинки кладутся рядом с игрой: она читает их из своей папки.
    if let Some(out_dir) = out.parent().filter(|p| !p.as_os_str().is_empty()).or(Some(Path::new("."))) {
        for f in referenced_files(&project) {
            let target = out_dir.join(&f);
            if let Some(parent) = target.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Err(e) = fs::copy(project_dir.join(&f), &target) {
                eprintln!("Не удалось скопировать {f}: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(out, fs::Permissions::from_mode(0o755));
    }
    println!("Игра собрана: {} ({} байт)", out.display(), image.len());
    ExitCode::SUCCESS
}

/// Пути всех картинок, на которые ссылается проект (без повторов).
fn referenced_files(project: &ProjectDef) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    let mut add = |f: &str| {
        if !files.iter().any(|x| x == f) {
            files.push(f.to_string());
        }
    };
    for e in &project.enemies {
        if let Some(s) = &e.sprite {
            add(&s.file);
        }
    }
    for t in &project.unit_types {
        if let Some(s) = &t.sprite {
            add(&s.file);
        }
    }
    for f in project.sounds.files() {
        add(f);
    }
    files
}

fn play_embedded(json: &str) -> ExitCode {
    let project: ProjectDef = match serde_json::from_str(json) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Встроенный проект повреждён: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!("Игра: {}", project.name);
    if project.validate().is_empty() {
        match uw_engine::window::run_window(&project, &exe_dir_or_here()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                // Окно недоступно (например, нет дисплея): проигрываем без него.
                eprintln!("Окно не открылось ({e}), прогон без окна:");
                headless_result(&project)
            }
        }
    } else {
        eprintln!("Встроенный проект не проходит проверку.");
        ExitCode::FAILURE
    }
}

fn headless_result(project: &ProjectDef) -> ExitCode {
    match project.build() {
        Ok(mut sim) => {
            sim.run(MAX_SECONDS, DT);
            print_result(&sim);
            ExitCode::SUCCESS
        }
        Err(_) => ExitCode::FAILURE,
    }
}

fn print_result(sim: &uw_engine::sim::Simulation) {
    let text = match sim.status {
        Status::Won => "ПОБЕДА",
        Status::Lost => "ПОРАЖЕНИЕ",
        Status::Playing => "время вышло, партия не завершена",
    };
    println!("{text}. Время: {:.1} с, жизней осталось: {}.", sim.time, sim.lives.max(0));
}

fn cmd_snapshot(args: &[String]) -> ExitCode {
    let hitboxes = args.iter().any(|a| a == "--hitboxes");
    let positional: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let Some(project) = load_or_report(Path::new(positional[0])) else {
        return ExitCode::FAILURE;
    };
    let seconds: f32 = positional.get(2).and_then(|s| s.parse().ok()).unwrap_or(10.0);
    let mut sim = match project.build() {
        Ok(s) => s,
        Err(errs) => {
            println!("Проект не прошёл проверку, ошибок: {}", errs.len());
            return ExitCode::FAILURE;
        }
    };
    let steps = (seconds / DT).round() as u32;
    sim.run(steps, DT);

    // Кадр 960x540. Масштаб подбирается под поле, с отступом.
    let (w, h) = (960u32, 540u32);
    let g = &project.grid;
    let field_w = g.cols as f32 * g.cell_size;
    let field_h = g.rows as f32 * g.cell_size;
    let scale = ((w as f32 - 40.0) / field_w).min((h as f32 - 40.0) / field_h);
    let offset = Vec2::new(g.origin.x - 20.0 / scale, g.origin.y - 20.0 / scale);
    let view = View { scale, offset };
    let mut canvas = Canvas::new(w, h, uw_engine::render::Color::rgb(0, 0, 0));
    let mut assets = Assets::new(root_of(positional[0]));
    draw_scene(&mut canvas, &sim, &project.grid, &project.path, view, hitboxes, Hud::default(), &mut assets);
    let out = Path::new(positional[1]);
    match canvas.save_png(out) {
        Ok(()) => {
            println!("Кадр сохранён: {} (t = {:.1} с)", out.display(), sim.time);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Не удалось сохранить кадр: {e}");
            ExitCode::FAILURE
        }
    }
}
