//! Редактор уровней UW Engine: окно поверх модели `editor::Editor`.
//!
//! Всё, что меняет проект, идёт через модель, поэтому отмена, проверка и
//! сохранение работают одинаково независимо от интерфейса.

#[path = "uw_editor/logic_view.rs"]
mod logic_view;

use std::f32::consts::TAU;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke};
use uw_engine::core::Cell;
use uw_engine::audio::Audio;
use uw_engine::editor::{EditError, Editor};
use uw_engine::geometry::Vec2 as WorldVec;
use uw_engine::project::{demo_project, scene_bounds, AttackDef, CoinDef, Placement, RectDef, Sfx, UnitTypeDef, WaveDef};
use uw_engine::render::assets::{frame_index, load_png, state_frame};
use uw_engine::sim::components::{Clip, SpriteDef};
use uw_engine::sim::content::{EnemyDef, SpeedRule};

const GRASS_A: Color32 = Color32::from_rgb(36, 42, 52);
const GRASS_B: Color32 = Color32::from_rgb(40, 47, 58);
const PATH_COL: Color32 = Color32::from_rgb(92, 74, 52);
/// Цвета юнитов по порядку типов в проекте (типы задаёт пользователь).
const UNIT_COLS: [Color32; 6] = [
    Color32::from_rgb(70, 160, 220),
    Color32::from_rgb(200, 150, 70),
    Color32::from_rgb(160, 220, 120),
    Color32::from_rgb(200, 120, 220),
    Color32::from_rgb(120, 220, 200),
    Color32::from_rgb(230, 140, 140),
];
const HOVER_COL: Color32 = Color32::from_rgba_premultiplied(40, 40, 40, 40);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    /// Постановка юнита: индекс типа в `unit_types`.
    Unit(usize),
    Select,
    Path,
}

struct App {
    editor: Editor,
    tool: Tool,
    selected: Option<usize>,
    /// Какая точка дорожки тянется мышью.
    dragging_path_point: Option<usize>,
    /// Юнит, которого тянут на другую клетку.
    dragging_unit: Option<usize>,
    /// Картинки по пути к файлу; пустой элемент не кэшируется, чтобы не пропустить появление файла.
    sprites: HashMap<PathBuf, egui::TextureHandle>,
    /// Звук для предпрослушивания; открывается при первом проигрыше и сбрасывается при смене звуков.
    preview_audio: Option<Audio>,
    /// Новые имена файлов в менеджере ресурсов, по пути `assets/...`.
    asset_names: HashMap<String, String>,
    /// Окно «Граф логики».
    logic_ui: logic_view::LogicUi,
    status: String,
}

impl App {
    fn new() -> Self {
        Self {
            editor: Editor::new(demo_project()),
            tool: Tool::Unit(0),
            selected: None,
            dragging_path_point: None,
            dragging_unit: None,
            sprites: HashMap::new(),
            preview_audio: None,
            asset_names: HashMap::new(),
            logic_ui: logic_view::LogicUi::default(),
            status: "Выберите инструмент слева и щёлкайте по полю.".into(),
        }
    }

    /// Открывает проект, переданный первым аргументом (`uw_editor проект.json`), иначе демо.
    fn from_args() -> Self {
        let mut app = Self::new();
        // Флаг `--граф` сразу открывает окно «Граф логики» (удобно для проверки).
        let args: Vec<String> = std::env::args().skip(1).collect();
        app.logic_ui.open = args.iter().any(|a| a == "--граф");
        if let Some(arg) = args.iter().find(|a| *a != "--граф") {
            let path = PathBuf::from(arg);
            match Editor::open(&path) {
                Ok(e) => {
                    app.editor = e;
                    app.status = format!("Открыт: {}", path.display());
                }
                Err(e) => app.status = format!("Не удалось открыть {}: {e:?}", path.display()),
            }
        }
        app
    }

    /// Папка проекта; пока проект не сохранён, это текущая папка.
    fn project_dir(&self) -> PathBuf {
        self.editor
            .file()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// Текстура картинки по пути из проекта. None — файла нет или он не читается.
    fn sprite_texture(&mut self, ctx: &egui::Context, file: &str) -> Option<egui::TextureHandle> {
        let path = self.project_dir().join(file);
        if let Some(t) = self.sprites.get(&path) {
            return Some(t.clone());
        }
        let img = load_png(&path)?;
        let color = egui::ColorImage::from_rgba_unmultiplied(
            [img.width as usize, img.height as usize],
            &img.pixels,
        );
        let tex = ctx.load_texture(path.display().to_string(), color, egui::TextureOptions::NEAREST);
        self.sprites.insert(path, tex.clone());
        Some(tex)
    }

    /// Диалог выбора файла нужного вида. Файл копируется в папку `assets` рядом с проектом,
    /// чтобы проект переносился вместе с ресурсами. Возвращает путь относительно проекта.
    fn pick_asset(&mut self, filter: &str, exts: &[&str]) -> Option<String> {
        if self.editor.file().is_none() {
            self.status = "Сначала сохраните проект: файл копируется в папку рядом с ним.".into();
            return None;
        }
        let src = rfd::FileDialog::new().add_filter(filter, exts).pick_file()?;
        match import_asset(&src, &self.project_dir().join("assets")) {
            Ok(rel) => Some(rel),
            Err(e) => {
                self.status = format!("Не удалось скопировать файл: {e}");
                None
            }
        }
    }

    /// Проигрывает звук в редакторе. Устройство открывается при первом проигрыше.
    fn preview(&mut self, sfx: Sfx) {
        if self.preview_audio.is_none() {
            let root = self.project_dir();
            self.preview_audio = Some(Audio::open(&self.editor.project().sounds, &root));
        }
        if let Some(a) = &self.preview_audio {
            a.play(sfx);
        }
    }

    /// Редактор картинки: файл, сетка кадров, миниатюра, которая проигрывает анимацию.
    /// Возвращает новое значение, если оно поменялось (`Some(None)` — картинку убрали).
    fn sprite_editor(
        &mut self,
        ui: &mut egui::Ui,
        current: Option<&SpriteDef>,
        default_size: f32,
    ) -> Option<Option<SpriteDef>> {
        let ctx = ui.ctx().clone();
        match current {
            None => {
                ui.label("Картинки нет: рисуется цветная фигура.");
                if ui.button("Выбрать PNG…").clicked() {
                    if let Some(file) = self.pick_asset("PNG", &["png"]) {
                        let (cols, rows) = match self.sprite_texture(&ctx, &file) {
                            Some(t) => guess_grid(t.resolution()),
                            None => (1, 1),
                        };
                        return Some(Some(SpriteDef {
                            clips: Default::default(),
                            file,
                            cols,
                            rows,
                            frames: cols * rows,
                            fps: 8.0,
                            size: default_size,
                        }));
                    }
                }
                None
            }
            Some(current) => {
                let mut s = current.clone();
                let mut changed = false;
                let mut remove = false;
                match self.sprite_texture(&ctx, &s.file) {
                    Some(tex) => {
                        let [tw, th] = tex.resolution();
                        let cols = s.cols.max(1);
                        let rows = s.rows.max(1);
                        let cell_aspect = (th as f32 / rows as f32) / (tw as f32 / cols as f32).max(1.0);
                        let frame = frame_index(ctx.input(|i| i.time) as f32, s.fps, s.frames);
                        let uv = frame_uv(frame, cols, rows);
                        let h = 96.0;
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(h / cell_aspect.max(0.01), h), Sense::hover());
                        ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
                        ctx.request_repaint_after(Duration::from_millis(50));
                    }
                    None => {
                        ui.colored_label(
                            Color32::from_rgb(230, 120, 110),
                            format!("Файл не найден: {}", s.file),
                        );
                    }
                }
                ui.horizontal(|ui| {
                    ui.label("Колонок");
                    changed |= ui.add(egui::DragValue::new(&mut s.cols).range(1..=64)).changed();
                    ui.label("рядов");
                    changed |= ui.add(egui::DragValue::new(&mut s.rows).range(1..=64)).changed();
                });
                ui.horizontal(|ui| {
                    ui.label("Кадров");
                    changed |= ui.add(egui::DragValue::new(&mut s.frames).range(1..=4096)).changed();
                    ui.label("кадров в секунду");
                    changed |= ui.add(egui::DragValue::new(&mut s.fps).speed(0.1).range(0.5..=60.0)).changed();
                });
                ui.horizontal(|ui| {
                    ui.label("Размер, клеток");
                    changed |= ui.add(egui::DragValue::new(&mut s.size).speed(0.02).range(0.1..=4.0)).changed();
                });
                ui.label("Состояния: свой отрезок кадров (необязательно). Без отрезка — весь лист.");
                for (key, title) in [("idle", "Покой (юнит)"), ("walk", "Ходьба (противник)"), ("attack", "Атака (противник)")] {
                    let default = Clip { first: 0, count: s.frames.max(1), fps: s.fps };
                    let mut on = s.clips.contains_key(key);
                    let mut clip = s.clips.get(key).cloned().unwrap_or(default);
                    let mut clip_changed = false;
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut on, title).changed() {
                            clip_changed = true;
                        }
                        if on {
                            ui.label("с кадра");
                            clip_changed |= ui.add(egui::DragValue::new(&mut clip.first).range(0..=4095)).changed();
                            ui.label("кадров");
                            clip_changed |= ui.add(egui::DragValue::new(&mut clip.count).range(1..=4096)).changed();
                            ui.label("fps");
                            clip_changed |= ui.add(egui::DragValue::new(&mut clip.fps).speed(0.1).range(0.5..=60.0)).changed();
                        }
                    });
                    if clip_changed {
                        if on {
                            s.clips.insert(key.to_string(), clip);
                        } else {
                            s.clips.remove(key);
                        }
                        changed = true;
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("Заменить PNG…").clicked() {
                        if let Some(file) = self.pick_asset("PNG", &["png"]) {
                            s.file = file;
                            changed = true;
                        }
                    }
                    if ui.button("Убрать картинку").clicked() {
                        remove = true;
                    }
                });
                if remove {
                    Some(None)
                } else if changed {
                    Some(Some(s))
                } else {
                    None
                }
            }
        }
    }

    fn report(&mut self, result: Result<(), EditError>) {
        self.status = match result {
            Ok(()) => String::new(),
            Err(e) => error_text(&e),
        };
    }

    fn open_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Проект UW Engine", &["json"])
            .pick_file()
        else {
            return;
        };
        match Editor::open(&path) {
            Ok(e) => {
                self.editor = e;
                self.selected = None;
                self.status = format!("Открыт: {}", path.display());
            }
            Err(e) => self.status = format!("Не удалось открыть файл: {e:?}"),
        }
    }

    fn save_as_dialog(&mut self) -> bool {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Проект UW Engine", &["json"])
            .set_file_name("проект.json")
            .save_file()
        else {
            return false;
        };
        self.save_to(path)
    }

    fn save_to(&mut self, path: PathBuf) -> bool {
        match self.editor.save(&path) {
            Ok(()) => {
                self.status = format!("Сохранено: {}", path.display());
                true
            }
            Err(e) => {
                self.status = format!("Не удалось сохранить: {e:?}");
                false
            }
        }
    }

    fn save(&mut self) -> bool {
        match self.editor.file().map(|p| p.to_path_buf()) {
            Some(path) => self.save_to(path),
            None => self.save_as_dialog(),
        }
    }

    /// Сохраняет проект и запускает окно игры через CLI, который лежит рядом с редактором.
    fn play(&mut self) {
        if self.editor.is_dirty() && !self.save() {
            return;
        }
        let Some(file) = self.editor.file().map(|p| p.to_path_buf()) else {
            self.status = "Сначала сохраните проект.".into();
            return;
        };
        let uw = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join(if cfg!(windows) { "uw.exe" } else { "uw" })));
        match uw.map(|exe| Command::new(exe).arg("play").arg(&file).spawn()) {
            Some(Ok(_)) => self.status = "Игра запущена в отдельном окне.".into(),
            _ => self.status = "Не найден uw рядом с редактором. Соберите оба командой cargo build --release.".into(),
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("Новый").clicked() {
                self.editor = Editor::new(demo_project());
                self.selected = None;
                self.status = "Создан новый проект по образцу демо.".into();
            }
            if ui.button("Открыть…").clicked() {
                self.open_dialog();
            }
            if ui.button("Сохранить").clicked() {
                self.save();
            }
            if ui.button("Сохранить как…").clicked() {
                self.save_as_dialog();
            }
            ui.separator();
            if ui.add_enabled(self.editor.can_undo(), egui::Button::new("Отменить")).clicked() {
                self.editor.undo();
            }
            if ui.add_enabled(self.editor.can_redo(), egui::Button::new("Повторить")).clicked() {
                self.editor.redo();
            }
            ui.separator();
            if ui.button("▶ Играть").clicked() {
                self.play();
            }
            ui.separator();
            let name = self
                .editor
                .file()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "без файла".into());
            let mark = if self.editor.is_dirty() { " *" } else { "" };
            ui.label(format!("{name}{mark}"));
        });
    }

    fn tools(&mut self, ui: &mut egui::Ui) {
        ui.heading("Что делаем");
        ui.label("1. Выберите, что ставить: юнит, «Выбор» или «Дорожку».");
        ui.label("2. Щелчок по полю ставит юнит или двигает дорожку.");
        ui.label("3. Правый щелчок удаляет юнит или точку дорожки.");
        ui.separator();
        let types = self.editor.project().unit_types.clone();
        if types.is_empty() {
            ui.label("Типов юнитов нет: добавьте их в разделе «Типы юнитов».");
        }
        for (i, t) in types.iter().enumerate() {
            let label = format!("{} ({} зол.)", t.name, t.cost);
            if ui
                .selectable_label(self.tool == Tool::Unit(i), label)
                .on_hover_text("щелчок ставит юнит на клетку")
                .clicked()
            {
                self.tool = Tool::Unit(i);
            }
        }
        for (tool, label, hint) in [
            (Tool::Select, "Выбор и перенос", "щелчок выбирает юнит, перетаскивание переносит"),
            (Tool::Path, "Дорожка", "перетаскивание сдвигает точку маршрута"),
        ] {
            if ui
                .selectable_label(self.tool == tool, label)
                .on_hover_text(hint)
                .clicked()
            {
                self.tool = tool;
            }
        }
        ui.separator();
        let problems = self.editor.problems();
        if problems.is_empty() {
            ui.colored_label(Color32::from_rgb(120, 210, 130), "Проект корректен, можно играть.");
        } else {
            ui.colored_label(Color32::from_rgb(230, 120, 110), "Нужно исправить:");
            for p in problems {
                ui.label(format!("• {}", p.message()));
            }
        }
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let grid = self.editor.project().grid;
        let visuals = self.editor.project().visuals.clone();
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        // Масштаб подбирается под всю сцену: поле, область фона и украшения.
        let (world_min, world_max) = scene_bounds(&grid, &visuals);
        let (scene_w, scene_h) = (world_max.x - world_min.x, world_max.y - world_min.y);
        let scale = ((rect.width() - 24.0) / scene_w).min((rect.height() - 24.0) / scene_h);
        let origin = rect.min + egui::vec2(
            (rect.width() - scene_w * scale) / 2.0,
            (rect.height() - scene_h * scale) / 2.0,
        );
        let to_screen = |p: WorldVec| -> Pos2 {
            origin + egui::vec2((p.x - world_min.x) * scale, (p.y - world_min.y) * scale)
        };
        let to_world = |pos: Pos2| -> WorldVec {
            WorldVec::new(
                (pos.x - origin.x) / scale + world_min.x,
                (pos.y - origin.y) / scale + world_min.y,
            )
        };
        let cell_of = |pos: Pos2| -> Option<Cell> {
            let w = to_world(pos);
            let col = ((w.x - grid.origin.x) / grid.cell_size).floor();
            let row = ((w.y - grid.origin.y) / grid.cell_size).floor();
            (col >= 0.0 && row >= 0.0 && col < grid.cols as f32 && row < grid.rows as f32)
                .then(|| Cell { col: col as u32, row: row as u32 })
        };

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(20, 23, 30));
        let ctx = ui.ctx().clone();
        let full_uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));

        // Фон: картинка на области фона (или на всей сцене).
        if let Some(file) = visuals.background.clone() {
            let (a, b) = match visuals.area {
                Some(r) => (WorldVec::new(r.x, r.y), WorldVec::new(r.x + r.w, r.y + r.h)),
                None => (world_min, world_max),
            };
            if let Some(tex) = self.sprite_texture(&ctx, &file) {
                painter.image(tex.id(), Rect::from_min_max(to_screen(a), to_screen(b)), full_uv, Color32::WHITE);
            }
        }

        // Клетки: картинка по чётности (шахматка), иначе цвет.
        let tile_even = visuals.cell_even.clone().and_then(|f| self.sprite_texture(&ctx, &f));
        let tile_odd = visuals.cell_odd.clone().and_then(|f| self.sprite_texture(&ctx, &f));
        for row in 0..grid.rows {
            for col in 0..grid.cols {
                let a = to_screen(WorldVec::new(
                    grid.origin.x + col as f32 * grid.cell_size,
                    grid.origin.y + row as f32 * grid.cell_size,
                ));
                let b = a + egui::vec2(grid.cell_size * scale, grid.cell_size * scale);
                let cell_rect = Rect::from_min_max(a, b);
                let even = (row + col) % 2 == 0;
                match if even { &tile_even } else { &tile_odd } {
                    Some(tex) => {
                        painter.image(tex.id(), cell_rect, full_uv, Color32::WHITE);
                    }
                    None => {
                        let c = if even { GRASS_A } else { GRASS_B };
                        painter.rect_filled(cell_rect, 0.0, c);
                    }
                }
            }
        }

        // Украшения поверх фона и поля, под дорожкой и юнитами.
        for d in &visuals.decor {
            if let Some(tex) = self.sprite_texture(&ctx, &d.file) {
                let a = to_screen(WorldVec::new(d.x, d.y));
                let b = to_screen(WorldVec::new(d.x + d.w, d.y + d.h));
                painter.image(tex.id(), Rect::from_min_max(a, b), full_uv, Color32::WHITE);
            }
        }

        let path = self.editor.project().path.clone();
        for w in path.windows(2) {
            painter.line_segment(
                [to_screen(w[0]), to_screen(w[1])],
                Stroke::new(grid.cell_size * 0.9 * scale, PATH_COL),
            );
        }
        for p in path.iter() {
            let r = if self.tool == Tool::Path { 7.0 } else { 4.0 };
            painter.circle_filled(to_screen(*p), r, Color32::from_rgb(230, 200, 120));
        }

        let time = ui.input(|i| i.time) as f32;
        let units = self.editor.project().units.clone();
        let types = self.editor.project().unit_types.clone();
        for (i, u) in units.iter().enumerate() {
            let type_index = types.iter().position(|t| t.name == u.ty);
            let body = type_color(type_index.unwrap_or(0));
            let sprite = type_index.and_then(|ti| types[ti].sprite.clone());
            let (col, row) = (u.col, u.row);
            let center = to_screen(WorldVec::new(
                grid.origin.x + (col as f32 + 0.5) * grid.cell_size,
                grid.origin.y + (row as f32 + 0.5) * grid.cell_size,
            ));
            let r = grid.cell_size * 0.4 * scale;
            let drawn = match sprite.and_then(|s| self.sprite_texture(&ctx, &s.file).map(|t| (s, t))) {
                Some((s, tex)) => {
                    draw_unit_sprite(&painter, &s, &tex, center, grid.cell_size * scale, time);
                    ctx.request_repaint_after(Duration::from_millis(50));
                    true
                }
                None => false,
            };
            if !drawn {
                painter.circle_filled(center, r, body);
                // Стрелка показывает начальный угол поворота (0 — вправо). В редакторе
                // юнит стоит на месте; вращение видно только в игре.
                painter.line_segment(
                    [center, center + egui::vec2(r * 1.6, 0.0)],
                    Stroke::new(2.5, Color32::WHITE),
                );
            }
            if self.selected == Some(i) {
                painter.circle_stroke(center, r + 4.0, Stroke::new(2.0, Color32::WHITE));
            }
            let letter = u.ty.chars().next().map(|c| c.to_string()).unwrap_or_default();
            painter.text(
                center + egui::vec2(0.0, r + 10.0),
                Align2::CENTER_CENTER,
                letter,
                FontId::proportional(11.0),
                Color32::WHITE,
            );
        }

        if let Some(pos) = response.hover_pos() {
            if let Some(cell) = cell_of(pos) {
                let a = to_screen(WorldVec::new(
                    grid.origin.x + cell.col as f32 * grid.cell_size,
                    grid.origin.y + cell.row as f32 * grid.cell_size,
                ));
                let b = a + egui::vec2(grid.cell_size * scale, grid.cell_size * scale);
                painter.rect_filled(Rect::from_min_max(a, b), 0.0, HOVER_COL);
            }
        }

        self.handle_canvas_input(&response, &cell_of, &to_world, &path);
    }

    fn handle_canvas_input(
        &mut self,
        response: &egui::Response,
        cell_of: &impl Fn(Pos2) -> Option<Cell>,
        to_world: &impl Fn(Pos2) -> WorldVec,
        path: &[WorldVec],
    ) {
        let grid = self.editor.project().grid;
        let cell_center = |c: Cell| {
            WorldVec::new(
                grid.origin.x + (c.col as f32 + 0.5) * grid.cell_size,
                grid.origin.y + (c.row as f32 + 0.5) * grid.cell_size,
            )
        };
        // Ближайшая точка дорожки к указателю, если она в пределах полклетки.
        let nearest_point = |pos: Pos2| -> Option<usize> {
            let w = to_world(pos);
            path.iter()
                .enumerate()
                .map(|(i, p)| (i, p.distance(w)))
                .filter(|(_, d)| *d <= grid.cell_size * 0.5)
                .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
                .map(|(i, _)| i)
        };

        match self.tool {
            Tool::Unit(_) | Tool::Select => {
                if response.clicked() {
                    if let Some(cell) = response.interact_pointer_pos().and_then(cell_of) {
                        match self.tool {
                            Tool::Unit(i) => {
                                let name = self.editor.project().unit_types.get(i).map(|t| t.name.clone());
                                if let Some(name) = name {
                                    let r = self.editor.place_unit(&name, cell.col, cell.row).map(|_| ());
                                    self.report(r);
                                }
                            }
                            _ => self.selected = self.editor.unit_at(cell.col, cell.row),
                        }
                    }
                }
                if self.tool == Tool::Select && response.drag_started() {
                    if let Some(cell) = response.interact_pointer_pos().and_then(cell_of) {
                        self.selected = self.editor.unit_at(cell.col, cell.row);
                        self.dragging_unit = self.selected;
                    }
                }
                if response.drag_stopped() {
                    if let (Some(idx), Some(cell)) = (
                        self.dragging_unit.take(),
                        response.interact_pointer_pos().and_then(cell_of),
                    ) {
                        let r = self.editor.move_unit(idx, cell.col, cell.row);
                        self.report(r);
                    }
                }
                if response.secondary_clicked() {
                    if let Some(cell) = response.interact_pointer_pos().and_then(cell_of) {
                        if let Some(idx) = self.editor.unit_at(cell.col, cell.row) {
                            self.selected = None;
                            let r = self.editor.remove_unit(idx);
                            self.report(r);
                        }
                    }
                }
            }
            Tool::Path => {
                if response.drag_started() {
                    self.dragging_path_point = response.interact_pointer_pos().and_then(nearest_point);
                }
                if response.drag_stopped() {
                    if let (Some(i), Some(cell)) = (
                        self.dragging_path_point.take(),
                        response.interact_pointer_pos().and_then(cell_of),
                    ) {
                        let r = self.editor.set_path_point(i, cell_center(cell));
                        self.report(r);
                    }
                }
                if response.secondary_clicked() {
                    if let Some(i) = response.interact_pointer_pos().and_then(nearest_point) {
                        let r = self.editor.remove_path_point(i);
                        self.report(r);
                    }
                }
                if response.clicked() {
                    if let Some(cell) = response.interact_pointer_pos().and_then(cell_of) {
                        let r = self.editor.add_path_point(cell_center(cell)).map(|_| ());
                        self.report(r);
                    }
                }
            }
        }
    }

    fn inspector(&mut self, ui: &mut egui::Ui) {
        ui.heading("Настройки");
        let mut name = self.editor.project().name.clone();
        ui.horizontal(|ui| {
            ui.label("Название");
            if ui.text_edit_singleline(&mut name).changed() {
                let r = self.editor.set_name(name.clone());
                self.report(r);
            }
        });
        let mut lives = self.editor.project().lives;
        ui.horizontal(|ui| {
            ui.label("Жизней");
            if ui.add(egui::DragValue::new(&mut lives).range(1..=99)).changed() {
                let r = self.editor.set_lives(lives);
                self.report(r);
            }
        });
        ui.separator();

        if let Some(idx) = self.selected {
            if let Some(u) = self.editor.project().units.get(idx).cloned() {
                ui.heading(u.ty.as_str());
                ui.label(format!("Клетка: столбец {}, ряд {}", u.col + 1, u.row + 1));
                let mut turns = u.spin / TAU;
                ui.horizontal(|ui| {
                    ui.label("Оборотов в секунду");
                    if ui.add(egui::DragValue::new(&mut turns).speed(0.05)).changed() {
                        let r = self.editor.set_unit_spin(idx, turns * TAU);
                        self.report(r);
                    }
                });
                ui.label("Урон, атака и картинка задаются типом: см. «Типы юнитов».");
                if ui.button("Удалить юнит").clicked() {
                    let r = self.editor.remove_unit(idx);
                    self.selected = None;
                    self.report(r);
                }
                ui.separator();
            } else {
                self.selected = None;
            }
        }

        self.unit_types_section(ui);
        ui.separator();
        self.visuals_section(ui);
        ui.separator();
        self.economy_section(ui);
        ui.separator();
        self.enemies_section(ui);
        ui.separator();
        self.waves_section(ui);
        ui.separator();
        self.sounds_section(ui);
        ui.separator();
        self.logic_section(ui);
        ui.separator();
        self.resources_section(ui);
    }

    /// Свои типы юнитов: имя, цена, где ставится, здоровье, вращение, атака и картинка.
    fn unit_types_section(&mut self, ui: &mut egui::Ui) {
        ui.heading("Типы юнитов");
        ui.label("Юниты на поле ссылаются на тип по имени. Тип можно удалить, когда на поле не осталось его юнитов.");
        let types = self.editor.project().unit_types.clone();
        for (i, original) in types.iter().enumerate() {
            let header = format!("{} · {} зол.", original.name, original.cost);
            egui::CollapsingHeader::new(header)
                .id_salt(("unit_type", i))
                .default_open(false)
                .show(ui, |ui| {
                    let mut t = original.clone();
                    let mut delete = false;
                    ui.horizontal(|ui| {
                        ui.label("Название");
                        ui.text_edit_singleline(&mut t.name);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Цена");
                        ui.add(egui::DragValue::new(&mut t.cost).range(0..=99999));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Ставится");
                        egui::ComboBox::from_id_salt(("placement", i))
                            .selected_text(placement_name(t.placement))
                            .show_ui(ui, |ui| {
                                for p in [Placement::OffPath, Placement::OnPath, Placement::Anywhere] {
                                    ui.selectable_value(&mut t.placement, p, placement_name(p));
                                }
                            });
                    });
                    drag_row(ui, "Здоровье", &mut t.health, 1.0, 1.0..=99999.0);
                    let mut turns = t.spin / TAU;
                    if drag_row(ui, "Оборотов в секунду", &mut turns, 0.05, -20.0..=20.0) {
                        t.spin = turns * TAU;
                    }
                    ui.label("Атака:");
                    attack_editor(ui, i, &mut t.attack);
                    ui.label("Картинка:");
                    if let Some(new) = self.sprite_editor(ui, t.sprite.as_ref(), 0.9) {
                        t.sprite = new;
                    }
                    if ui.button("Удалить тип").clicked() {
                        delete = true;
                    }
                    if delete {
                        let r = self.editor.remove_unit_type(i);
                        self.report(r);
                    } else if t != *original {
                        let r = self.editor.set_unit_type(i, t);
                        self.report(r);
                    }
                });
        }
        if ui.button("+ Добавить тип юнита").clicked() {
            let def = new_unit_type(&types);
            let r = self.editor.add_unit_type(def).map(|_| ());
            self.report(r);
        }
    }

    /// Оформление поля: фон, картинки клеток и украшения. Всё берётся из картинок проекта.
    fn visuals_section(&mut self, ui: &mut egui::Ui) {
        ui.heading("Оформление поля");
        ui.weak("Картинки копируются в папку проекта. Не выбрано — рисуется цвет.");
        let grid = self.editor.project().grid;
        let v = self.editor.project().visuals.clone();
        let mut next = v.clone();

        if let Some(change) = self.image_row(ui, "Фон", v.background.as_deref()) {
            next.background = change;
        }
        let mut whole = v.area.is_none();
        if ui
            .checkbox(&mut whole, "Фон на всю сцену")
            .on_hover_text("Выключите, чтобы задать фону свой прямоугольник в клетках.")
            .changed()
        {
            next.area = if whole {
                None
            } else {
                Some(RectDef {
                    x: grid.origin.x,
                    y: grid.origin.y,
                    w: grid.cols as f32 * grid.cell_size,
                    h: grid.rows as f32 * grid.cell_size,
                })
            };
        }
        if let Some(a) = next.area.as_mut() {
            ui.horizontal(|ui| {
                for (label, val) in [("x", &mut a.x), ("y", &mut a.y), ("ширина", &mut a.w), ("высота", &mut a.h)] {
                    ui.label(label);
                    ui.add(egui::DragValue::new(val).speed(0.1));
                }
            });
        }

        if let Some(change) = self.image_row(ui, "Клетки A (шахматка)", v.cell_even.as_deref()) {
            next.cell_even = change;
        }
        if let Some(change) = self.image_row(ui, "Клетки B (шахматка)", v.cell_odd.as_deref()) {
            next.cell_odd = change;
        }

        ui.label("Украшения: картинки поверх фона, под юнитами.");
        let mut decor = next.decor.clone();
        let mut remove = None;
        for (i, d) in decor.iter_mut().enumerate() {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.label(format!("{}. {}", i + 1, short_name(&d.file)));
                    if ui.small_button("Удалить").clicked() {
                        remove = Some(i);
                    }
                });
                ui.horizontal(|ui| {
                    for (label, val) in [("x", &mut d.x), ("y", &mut d.y), ("ширина", &mut d.w), ("высота", &mut d.h)] {
                        ui.label(label);
                        ui.add(egui::DragValue::new(val).speed(0.1));
                    }
                });
            });
        }
        if let Some(i) = remove {
            decor.remove(i);
        }
        if ui.button("Добавить украшение…").clicked() {
            if let Some(file) = self.pick_asset("Картинки", &["png"]) {
                // Новое украшение ставится справа от поля, его потом двигают числами.
                decor.push(uw_engine::project::DecorDef {
                    file,
                    x: grid.origin.x + grid.cols as f32 * grid.cell_size + 1.0,
                    y: grid.origin.y,
                    w: 3.0,
                    h: 3.0,
                });
            }
        }
        next.decor = decor;

        if next != v {
            let r = self.editor.set_visuals(next);
            self.report(r);
        }
    }

    /// Строка «подпись — файл — Выбрать / Убрать». Возвращает новое значение, если его выбрали или убрали.
    fn image_row(&mut self, ui: &mut egui::Ui, label: &str, current: Option<&str>) -> Option<Option<String>> {
        let mut result = None;
        ui.horizontal(|ui| {
            ui.label(label);
            ui.label(current.map_or("цвет".to_string(), short_name));
            if ui.button("Выбрать…").clicked() {
                result = self.pick_asset("Картинки", &["png"]).map(Some);
            }
            if current.is_some() && ui.button("Убрать").clicked() {
                result = Some(None);
            }
        });
        result
    }

    fn economy_section(&mut self, ui: &mut egui::Ui) {
        ui.heading("Экономика");
        let econ = self.editor.project().economy;
        let mut e = econ;
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label("Стартовое золото");
            changed |= ui.add(egui::DragValue::new(&mut e.starting_gold).range(0..=99999)).changed();
        });
        if changed {
            let r = self.editor.set_economy(e);
            self.report(r);
        }

        let coins = self.editor.project().coins;
        let mut on = coins.is_some();
        if ui.checkbox(&mut on, "Падают монеты").changed() {
            let next = if on { Some(coins.unwrap_or(default_coins(self.editor.project()))) } else { None };
            let r = self.editor.set_coins(next);
            self.report(r);
        }
        if let Some(c) = coins {
            let mut c2 = c;
            let mut changed = false;
            ui.horizontal(|ui| {
                ui.label("Монета каждые, с");
                changed |= ui.add(egui::DragValue::new(&mut c2.interval).speed(0.1).range(0.1..=60.0)).changed();
            });
            ui.horizontal(|ui| {
                ui.label("Стоимость монеты");
                changed |= ui.add(egui::DragValue::new(&mut c2.value).range(1..=9999)).changed();
            });
            ui.horizontal(|ui| {
                ui.label("Скорость падения");
                changed |= ui.add(egui::DragValue::new(&mut c2.fall_speed).speed(0.05).range(0.05..=10.0)).changed();
            });
            if changed {
                let r = self.editor.set_coins(Some(c2));
                self.report(r);
            }
        }
    }

    fn enemies_section(&mut self, ui: &mut egui::Ui) {
        ui.heading("Противники");
        let enemies = self.editor.project().enemies.clone();
        for (i, e) in enemies.iter().enumerate() {
            egui::CollapsingHeader::new(format!("Противник {}", i + 1))
                .id_salt(("enemy", i))
                .default_open(false)
                .show(ui, |ui| {
                    let mut def = e.clone();
                    let mut changed = false;
                    ui.horizontal(|ui| {
                        ui.label("Здоровье");
                        changed |= ui.add(egui::DragValue::new(&mut def.health).speed(0.5).range(0.5..=9999.0)).changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label("Урон по юниту");
                        changed |= ui.add(egui::DragValue::new(&mut def.damage).speed(0.1).range(0.0..=999.0)).changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label("Секунд между ударами");
                        changed |= ui.add(egui::DragValue::new(&mut def.attack_interval).speed(0.02).range(0.05..=10.0)).changed();
                    });
                    changed |= ui
                        .checkbox(&mut def.ram, "Таран: сбивает юнитов и не останавливается перед ними")
                        .changed();
                    ui.horizontal(|ui| {
                        ui.label("Размер");
                        changed |= ui.add(egui::DragValue::new(&mut def.radius).speed(0.02).range(0.1..=2.0)).changed();
                    });
                    changed |= speed_editor(ui, &mut def.speed, i);
                    if changed {
                        let r = self.editor.set_enemy(i, def.clone());
                        self.report(r);
                    }
                    // Картинку меняем после set_enemy: иначе он вернул бы старый спрайт из def.
                    let default_size = def.radius * 2.0;
                    if let Some(new) = self.sprite_editor(ui, def.sprite.as_ref(), default_size) {
                        let r = self.editor.set_enemy_sprite(i, new);
                        self.report(r);
                    }
                    if ui.button("Удалить этот тип").clicked() {
                        let r = self.editor.remove_enemy(i);
                        self.report(r);
                    }
                });
        }
        if ui.button("Добавить тип противника").clicked() {
            let def = EnemyDef {
                health: 10.0,
                speed: SpeedRule::Fixed(1.5),
                damage: 1.0,
                damage_kind: uw_engine::sim::components::DamageKind::Physical,
                attack_interval: 1.0,
                radius: 0.35,
                sprite: None,
                ram: false,
            };
            let r = self.editor.add_enemy(def).map(|_| ());
            self.report(r);
        }
    }

    /// Звуки: файл для каждого события, громкость и проба.
    fn sounds_section(&mut self, ui: &mut egui::Ui) {
        ui.heading("Звуки");
        let sounds = self.editor.project().sounds.clone();
        let mut new_sounds = sounds.clone();
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label("Громкость");
            changed |= ui.add(egui::DragValue::new(&mut new_sounds.volume).speed(0.01).range(0.0..=1.0)).changed();
        });
        for sfx in Sfx::ALL {
            let current = sounds.file(sfx).map(|f| f.rsplit('/').next().unwrap_or(f).to_string());
            ui.horizontal(|ui| {
                ui.label(sfx.label());
                ui.label(current.clone().unwrap_or_else(|| "нет".into()));
                if ui.small_button("выбрать").clicked() {
                    if let Some(file) = self.pick_asset("Звук", &["wav", "ogg", "mp3", "flac"]) {
                        *new_sounds.slot_mut(sfx) = Some(file);
                        changed = true;
                    }
                }
                if current.is_some() {
                    if ui.small_button("проиграть").clicked() {
                        self.preview(sfx);
                    }
                    if ui.small_button("убрать").clicked() {
                        *new_sounds.slot_mut(sfx) = None;
                        changed = true;
                    }
                }
            });
        }
        if changed {
            let r = self.editor.set_sounds(new_sounds);
            if r.is_ok() {
                self.preview_audio = None;
            }
            self.report(r);
        }
    }

    /// Менеджер ресурсов: файлы папки `assets`, где они используются, переименование и удаление.
    fn resources_section(&mut self, ui: &mut egui::Ui) {
        ui.heading("Ресурсы");
        let dir = self.project_dir().join("assets");
        let mut files: Vec<String> = match std::fs::read_dir(&dir) {
            Ok(rd) => rd
                .filter_map(|e| e.ok())
                .filter(|e| e.path().is_file())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect(),
            Err(_) => Vec::new(),
        };
        files.sort();
        if files.is_empty() {
            ui.label("Папки assets пока нет или она пуста. Картинки и звуки появятся здесь после выбора.");
            return;
        }
        let mut ops: Vec<AssetOp> = Vec::new();
        for name in &files {
            let rel = format!("assets/{name}");
            let uses = self.editor.asset_uses(&rel);
            ui.label(name.as_str());
            if uses.is_empty() {
                ui.label("не используется");
            } else {
                ui.label(format!("используется: {}", uses.join(", ")));
            }
            ui.horizontal(|ui| {
                let buf = self.asset_names.entry(rel.clone()).or_insert_with(|| name.clone());
                ui.add(egui::TextEdit::singleline(buf).desired_width(130.0));
                if ui.small_button("переименовать").clicked() {
                    ops.push(AssetOp::Rename(rel.clone(), buf.clone()));
                }
                if uses.is_empty() && ui.small_button("удалить").clicked() {
                    ops.push(AssetOp::Delete(rel.clone()));
                }
            });
            ui.add_space(4.0);
        }
        for op in ops {
            let r = match op {
                AssetOp::Rename(from, to) => {
                    let r = self.editor.rename_asset(&from, &to);
                    if r.is_ok() {
                        self.asset_names.remove(&from);
                    }
                    r
                }
                AssetOp::Delete(path) => {
                    let r = self.editor.delete_asset(&path);
                    if r.is_ok() {
                        self.asset_names.remove(&path);
                    }
                    r
                }
            };
            // Картинки кэшируются по пути: после переименования или удаления кэш сбрасывается.
            self.sprites.clear();
            self.report(r);
        }
    }

    /// Правила логики: при событии выполнить действия. Собираются выпадающими списками.
    fn logic_section(&mut self, ui: &mut egui::Ui) {
        ui.heading("Логика");
        let graph = self.editor.logic();
        ui.label(format!("Блоков: {}, связей: {}", graph.nodes.len(), graph.links.len()));
        ui.label("События, проверки и действия соединяются в цепочки.");
        if ui.button("Открыть граф логики…").clicked() {
            self.logic_ui.open = true;
        }
    }

    fn waves_section(&mut self, ui: &mut egui::Ui) {
        ui.heading("Волны");
        let waves = self.editor.project().waves.clone();
        let enemy_count = self.editor.project().enemies.len();
        for (w, wave) in waves.iter().enumerate() {
            egui::CollapsingHeader::new(format!("Волна {}", w + 1))
                .id_salt(("wave", w))
                .default_open(true)
                .show(ui, |ui| {
                    let mut def = wave.clone();
                    let mut changed = false;
                    ui.horizontal(|ui| {
                        ui.label("Пауза перед волной, с");
                        changed |= ui.add(egui::DragValue::new(&mut def.delay).speed(0.1).range(0.0..=600.0)).changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label("Противников");
                        changed |= ui.add(egui::DragValue::new(&mut def.count).range(0..=999)).changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label("Интервал, с");
                        changed |= ui.add(egui::DragValue::new(&mut def.interval).speed(0.05).range(0.0..=60.0)).changed();
                    });
                    ui.label("Состав (вес 0 — не выходит в этой волне):");
                    let mut weights: Vec<f32> = (0..enemy_count)
                        .map(|i| def.entries.iter().find(|(k, _)| *k == i).map(|(_, w)| *w).unwrap_or(0.0))
                        .collect();
                    for (i, weight) in weights.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("Противник {}", i + 1));
                            changed |= ui.add(egui::DragValue::new(weight).speed(0.1).range(0.0..=100.0)).changed();
                        });
                    }
                    if changed {
                        def.entries = weights
                            .iter()
                            .enumerate()
                            .filter(|(_, w)| **w > 0.0)
                            .map(|(i, w)| (i, *w))
                            .collect();
                        let r = self.editor.set_wave(w, def);
                        self.report(r);
                    }
                    if ui.button("Удалить волну").clicked() {
                        let r = self.editor.remove_wave(w);
                        self.report(r);
                    }
                });
        }
        if ui.button("Добавить волну").clicked() {
            let r = self.editor.add_wave(WaveDef {
                delay: 2.0,
                count: 5,
                interval: 1.0,
                entries: vec![(0, 1.0)],
            });
            self.report(r.map(|_| ()));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let undo_shortcut = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z));
        if undo_shortcut {
            self.editor.undo();
        }
        let save_shortcut = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S));
        if save_shortcut {
            self.save();
        }

        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.label(if self.status.is_empty() { " " } else { self.status.as_str() });
        });
        egui::Panel::left("tools").default_size(230.0).show(ui, |ui| self.tools(ui));
        egui::Panel::right("inspector").default_size(320.0).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.inspector(ui));
        });
        egui::CentralPanel::default().show(ui, |ui| self.canvas(ui));
        let ctx = ui.ctx().clone();
        self.logic_ui.show(&ctx, &mut self.editor);
    }
}

/// Настройки монет по умолчанию: падают по всей ширине поля.
/// Операция менеджера ресурсов; выполняется после отрисовки списка.
enum AssetOp {
    Rename(String, String),
    Delete(String),
}

/// Название вида действия для выпадающего списка.
const ATTACK_KINDS: [&str; 3] = ["Прямой выстрел", "Навесом (по параболе)", "Контактный (меч)"];

/// Имя файла без папки, для подписи в интерфейсе.
fn short_name(file: &str) -> String {
    file.rsplit('/').next().unwrap_or(file).to_string()
}

fn type_color(index: usize) -> Color32 {
    UNIT_COLS[index % UNIT_COLS.len()]
}

fn placement_name(p: Placement) -> &'static str {
    match p {
        Placement::OffPath => "Вне дорожки",
        Placement::OnPath => "Только на дорожке",
        Placement::Anywhere => "Где угодно",
    }
}

fn attack_kind_name(a: &AttackDef) -> &'static str {
    match a {
        AttackDef::Direct { .. } => ATTACK_KINDS[0],
        AttackDef::Lob { .. } => ATTACK_KINDS[1],
        AttackDef::Contact { .. } => ATTACK_KINDS[2],
    }
}

/// Стартовые значения атаки выбранного вида.
fn default_attack(kind: &str) -> AttackDef {
    if kind == ATTACK_KINDS[1] {
        AttackDef::Lob { damage: 10.0, radius: 1.2, range: 8.0, interval: 2.0, flight_time: 1.0 }
    } else if kind == ATTACK_KINDS[2] {
        AttackDef::Contact { damage: 5.0, interval: 0.4 }
    } else {
        AttackDef::Direct { damage: 5.0, range: 6.0, interval: 1.0, per_turn: false, pierce: 0 }
    }
}

/// Новый тип с первым свободным именем «Юнит N».
fn new_unit_type(types: &[UnitTypeDef]) -> UnitTypeDef {
    let mut n = types.len() + 1;
    let name = loop {
        let candidate = format!("Юнит {n}");
        if !types.iter().any(|t| t.name == candidate) {
            break candidate;
        }
        n += 1;
    };
    UnitTypeDef {
        name,
        cost: 50,
        placement: Placement::Anywhere,
        health: 30.0,
        spin: TAU,
        sprite: None,
        attack: default_attack(ATTACK_KINDS[0]),
    }
}

/// Строка «подпись + число». Возвращает `true`, если значение поменялось.
fn drag_row(ui: &mut egui::Ui, label: &str, value: &mut f32, speed: f64, range: std::ops::RangeInclusive<f32>) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        changed = ui.add(egui::DragValue::new(&mut *value).speed(speed).range(range)).changed();
    });
    changed
}

/// Редактор атаки: вид выбирается списком, у каждого вида свои параметры.
fn attack_editor(ui: &mut egui::Ui, id: usize, attack: &mut AttackDef) -> bool {
    let mut changed = false;
    let current = attack_kind_name(attack);
    let mut chosen = current;
    egui::ComboBox::from_id_salt(("attack_kind", id))
        .selected_text(current)
        .show_ui(ui, |ui| {
            for name in ATTACK_KINDS {
                ui.selectable_value(&mut chosen, name, name);
            }
        });
    if chosen != current {
        *attack = default_attack(chosen);
        changed = true;
    }
    match attack {
        AttackDef::Direct { damage, range, interval, per_turn, pierce } => {
            changed |= drag_row(ui, "Урон", damage, 0.1, 0.0..=999.0);
            changed |= drag_row(ui, "Дальность полёта", range, 0.1, 0.1..=99.0);
            changed |= ui.checkbox(per_turn, "стрелять раз в оборот").changed();
            if !*per_turn {
                changed |= drag_row(ui, "Секунд между выстрелами", interval, 0.02, 0.05..=30.0);
            }
            ui.horizontal(|ui| {
                ui.label("Пробивает целей (0 — одну)");
                changed |= ui.add(egui::DragValue::new(pierce).range(0..=99)).changed();
            });
        }
        AttackDef::Lob { damage, radius, range, interval, flight_time } => {
            changed |= drag_row(ui, "Урон", damage, 0.1, 0.0..=999.0);
            changed |= drag_row(ui, "Радиус взрыва", radius, 0.05, 0.1..=20.0);
            changed |= drag_row(ui, "Дальность видит до", range, 0.1, 0.1..=99.0);
            changed |= drag_row(ui, "Секунд между выстрелами", interval, 0.02, 0.05..=30.0);
            changed |= drag_row(ui, "Время полёта, с", flight_time, 0.02, 0.05..=10.0);
        }
        AttackDef::Contact { damage, interval } => {
            changed |= drag_row(ui, "Урон", damage, 0.1, 0.0..=999.0);
            changed |= drag_row(ui, "Секунд между ударами", interval, 0.02, 0.05..=30.0);
        }
    }
    changed
}

/// Название вида правила скорости для выпадающего списка.
fn speed_kind_name(s: &SpeedRule) -> &'static str {
    match s {
        SpeedRule::Fixed(_) => "Фиксированная",
        SpeedRule::Range { .. } => "Диапазон",
        SpeedRule::List(_) => "Список",
        SpeedRule::Weighted(_) => "Список с весами",
    }
}

/// Переводит правило в другой вид, сохраняя примерную скорость.
fn convert_speed(s: &SpeedRule, kind: &str) -> SpeedRule {
    let base = match s {
        SpeedRule::Fixed(v) => *v,
        SpeedRule::Range { min, max } => (min + max) / 2.0,
        SpeedRule::List(v) => v.first().copied().unwrap_or(1.5),
        SpeedRule::Weighted(p) => p.first().map(|x| x.0).unwrap_or(1.5),
    }
    .max(0.1);
    match kind {
        "Диапазон" => SpeedRule::Range { min: base * 0.8, max: base * 1.2 },
        "Список" => SpeedRule::List(vec![base]),
        "Список с весами" => SpeedRule::Weighted(vec![(base, 1.0)]),
        _ => SpeedRule::Fixed(base),
    }
}

/// Редактор правила скорости. Возвращает true, если правило поменялось.
/// `id` отделяет выпадающие списки разных противников друг от друга.
fn speed_editor(ui: &mut egui::Ui, speed: &mut SpeedRule, id: usize) -> bool {
    let mut changed = false;
    let current = speed_kind_name(speed);
    ui.horizontal(|ui| {
        ui.label("Скорость");
        egui::ComboBox::from_id_salt(("speed_kind", id))
            .selected_text(current)
            .show_ui(ui, |ui| {
                for kind in ["Фиксированная", "Диапазон", "Список", "Список с весами"] {
                    if ui.selectable_label(current == kind, kind).clicked() && current != kind {
                        *speed = convert_speed(speed, kind);
                        changed = true;
                    }
                }
            });
    });
    let mut remove: Option<usize> = None;
    let mut add = false;
    match speed {
        SpeedRule::Fixed(v) => {
            ui.horizontal(|ui| {
                ui.label("клеток в секунду");
                changed |= ui.add(egui::DragValue::new(v).speed(0.05).range(0.1..=20.0)).changed();
            });
        }
        SpeedRule::Range { min, max } => {
            ui.horizontal(|ui| {
                ui.label("от");
                changed |= ui.add(egui::DragValue::new(min).speed(0.05).range(0.1..=20.0)).changed();
                ui.label("до");
                changed |= ui.add(egui::DragValue::new(max).speed(0.05).range(0.1..=20.0)).changed();
            });
        }
        SpeedRule::List(values) => {
            for (k, v) in values.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    changed |= ui.add(egui::DragValue::new(v).speed(0.05).range(0.1..=20.0)).changed();
                    if ui.small_button("убрать").clicked() {
                        remove = Some(k);
                    }
                });
            }
            if ui.small_button("добавить скорость").clicked() {
                add = true;
            }
        }
        SpeedRule::Weighted(pairs) => {
            for (k, (v, w)) in pairs.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label("скорость");
                    changed |= ui.add(egui::DragValue::new(v).speed(0.05).range(0.1..=20.0)).changed();
                    ui.label("вес");
                    changed |= ui.add(egui::DragValue::new(w).speed(0.1).range(0.0..=1000.0)).changed();
                    if ui.small_button("убрать").clicked() {
                        remove = Some(k);
                    }
                });
            }
            if ui.small_button("добавить скорость").clicked() {
                add = true;
            }
            if add {
                pairs.push((1.5, 1.0));
                changed = true;
            }
        }
    }
    match speed {
        SpeedRule::List(values) => {
            if let Some(k) = remove {
                values.remove(k);
                changed = true;
            }
            if add {
                values.push(1.5);
                changed = true;
            }
        }
        SpeedRule::Weighted(pairs) => {
            if let Some(k) = remove {
                pairs.remove(k);
                changed = true;
            }
        }
        _ => {}
    }
    changed
}

/// Кадр `frame` на сетке `cols` × `rows` как прямоугольник в координатах текстуры (слева направо, сверху вниз).
fn frame_uv(frame: u32, cols: u32, rows: u32) -> Rect {
    let c = (frame % cols) as f32;
    let r = (frame / cols) as f32;
    Rect::from_min_max(
        Pos2::new(c / cols as f32, r / rows as f32),
        Pos2::new((c + 1.0) / cols as f32, (r + 1.0) / rows as f32),
    )
}

/// Сетка по умолчанию: картинка из нескольких кадров в ряд (ширина кратна высоте) — один ряд кадров.
fn guess_grid(size: [usize; 2]) -> (u32, u32) {
    let (w, h) = (size[0], size[1]);
    if h > 0 && w > h && w % h == 0 {
        ((w / h) as u32, 1)
    } else {
        (1, 1)
    }
}

/// Рисует текущий кадр картинки юнита, центр в `center`, сторона — `size` клеток.
fn draw_unit_sprite(
    painter: &egui::Painter,
    s: &SpriteDef,
    tex: &egui::TextureHandle,
    center: Pos2,
    cell_px: f32,
    time: f32,
) {
    let [tw, th] = tex.resolution();
    let cols = s.cols.max(1);
    let rows = s.rows.max(1);
    let frame = state_frame(s, "idle", time);
    let side = s.size * cell_px;
    let cell_aspect = (th as f32 / rows as f32) / (tw as f32 / cols as f32).max(1.0);
    let rect = Rect::from_center_size(center, egui::vec2(side, side * cell_aspect.max(0.01)));
    painter.image(tex.id(), rect, frame_uv(frame, cols, rows), Color32::WHITE);
}

/// Копирует файл в `assets_dir` и возвращает путь `assets/<имя>` относительно проекта.
/// Если файл уже лежит в этой папке, копии не делается; имя занятого файла меняется на `имя-2.png`.
fn import_asset(src: &Path, assets_dir: &Path) -> std::io::Result<String> {
    std::fs::create_dir_all(assets_dir)?;
    let name = src
        .file_name()
        .ok_or_else(|| std::io::Error::other("у файла нет имени"))?;
    let stem = Path::new(name).file_stem().unwrap_or(name).to_string_lossy().into_owned();
    let ext = Path::new(name).extension().unwrap_or_default().to_string_lossy().into_owned();
    let mut dest = assets_dir.join(name);
    if let (Ok(a), Ok(b)) = (src.canonicalize(), dest.canonicalize()) {
        if a == b {
            return Ok(format!("assets/{}", name.to_string_lossy()));
        }
    }
    let mut n = 2;
    while dest.exists() {
        dest = assets_dir.join(format!("{stem}-{n}.{ext}"));
        n += 1;
    }
    std::fs::copy(src, &dest)?;
    let file = dest.file_name().unwrap_or_default().to_string_lossy().into_owned();
    Ok(format!("assets/{file}"))
}

fn default_coins(p: &uw_engine::project::ProjectDef) -> CoinDef {
    CoinDef {
        interval: 2.0,
        value: 5,
        fall_speed: 0.9,
        x_min: 0.0,
        x_max: p.grid.cols as f32 * p.grid.cell_size,
        spawn_y: -0.5,
        despawn_y: p.grid.rows as f32 * p.grid.cell_size + 0.5,
    }
}

fn error_text(e: &EditError) -> String {
    match e {
        EditError::OutOfBounds => "Эта клетка за пределами поля.".into(),
        EditError::OnPath => "На дорожке этот юнит не ставится.".into(),
        EditError::NotOnPath => "Этот юнит ставится только на дорожку.".into(),
        EditError::Occupied => "Клетка уже занята.".into(),
        EditError::NoSuchItem => "Этот объект уже удалён.".into(),
        EditError::Invalid(msg) => msg.clone(),
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "UW Engine — редактор",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]),
            ..Default::default()
        },
        Box::new(|_cc| Ok(Box::new(App::from_args()))),
    )
}
