//! Отрисовка состояния симуляции на Canvas.
//! Коллайдеры рисуются по реальным мировым фигурам, поэтому на кадре видно,
//! что хитбоксы совпадают с повёрнутыми объектами.

use super::assets::{draw_image_rect, draw_sprite, Assets};
use super::canvas::{Canvas, Color};
use super::text::{draw_label, draw_label_centered, label_width};
use crate::geometry::{Vec2, WorldShape};
use crate::project::{scene_bounds, GridDef, VisualsDef};
use crate::sim::collision::world_parts;
use crate::sim::components::{Coin, Colliders, Enemy, Health, LobShell, Projectile, SpriteDef, SpriteRef, Transform, Unit};
use crate::sim::economy::GOLD;
use crate::sim::{Simulation, Status};

const BG: Color = Color::rgb(24, 28, 36);
const CELL_A: Color = Color::rgb(36, 42, 52);
const CELL_B: Color = Color::rgb(40, 47, 58);
const PATH: Color = Color::rgb(92, 74, 52);
const ENEMY_COL: Color = Color::rgb(220, 80, 80);
const ARROW: Color = Color::rgb(245, 245, 245);
const COIN_COL: Color = Color::rgb(240, 200, 60);
const HP_BG: Color = Color::rgb(60, 20, 20);
const HP_FG: Color = Color::rgb(90, 210, 110);
const HIT_UNIT: Color = Color::rgba(120, 220, 255, 90);
const HIT_ENEMY: Color = Color::rgba(255, 120, 120, 90);
/// Цвета значков магазина по порядку типов (типы задаёт пользователь, цвет — по позиции).
const SLOT_COLORS: [Color; 6] = [
    Color::rgb(70, 160, 220),
    Color::rgb(200, 150, 70),
    Color::rgb(160, 220, 120),
    Color::rgb(200, 120, 220),
    Color::rgb(120, 220, 200),
    Color::rgb(230, 140, 140),
];

/// Преобразование мира в пиксели: масштаб и смещение.
#[derive(Debug, Clone, Copy)]
pub struct View {
    pub scale: f32,
    pub offset: Vec2,
}

impl View {
    pub fn to_screen(&self, p: Vec2) -> Vec2 {
        (p - self.offset) * self.scale
    }
    pub fn len(&self, l: f32) -> f32 {
        l * self.scale
    }
}

/// Состояние интерфейса, которое нужно отрисовке.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Hud {
    /// Индекс типа юнита из `unit_types`, выбранного для покупки.
    pub selected: Option<usize>,
    /// Последняя покупка не удалась: выбранный слот подсвечивается красным.
    pub denied: bool,
    /// Игра на паузе: на экране надпись «Пауза».
    pub paused: bool,
}

/// Прямоугольники слотов магазина (x0, y0, x1, y1) в пикселях кадра: по слоту на тип юнита.
pub fn shop_slots(canvas_h: f32, count: usize) -> Vec<(usize, (f32, f32, f32, f32))> {
    let y0 = canvas_h - 78.0;
    let y1 = canvas_h - 12.0;
    (0..count)
        .map(|i| {
            let x0 = 12.0 + i as f32 * 68.0;
            (i, (x0, y0, x0 + 60.0, y1))
        })
        .collect()
}

/// Рисует сцену: фон, поле, украшения, дорожку, юниты, противников, снаряды, монеты, магазин и HUD.
/// `show_hitboxes` включает отображение реальных коллайдеров.
pub fn draw_scene(
    canvas: &mut Canvas,
    sim: &Simulation,
    grid: &GridDef,
    visuals: &VisualsDef,
    path: &[Vec2],
    view: View,
    show_hitboxes: bool,
    hud: Hud,
    assets: &mut Assets,
) {
    canvas.clear(BG);
    draw_background(canvas, grid, visuals, view, assets);
    draw_grid(canvas, grid, visuals, view, assets);
    draw_decor(canvas, visuals, view, assets);
    draw_path(canvas, path, grid, view);

    // Юниты: спрайт, если задан; иначе цветное тело по коллайдерам.
    // С включёнными хитбоксами коллайдеры рисуются поверх спрайта.
    for e in sim.world.with::<Unit>() {
        let kind = sim.world.get::<Unit>(e).map_or(0, |u| u.kind);
        let unit_color = SLOT_COLORS[kind % SLOT_COLORS.len()];
        let sprite = sim.world.get::<SpriteRef>(e).map(|s| s.def.clone());
        let drawn = match (sprite, sim.world.get::<Transform>(e)) {
            (Some(def), Some(t)) => draw_entity_sprite(canvas, assets, &def, "idle", sim.time, t, view),
            _ => false,
        };
        if !drawn {
            draw_colliders(canvas, sim, e, unit_color, view, false, HIT_UNIT);
        }
        if show_hitboxes {
            draw_colliders(canvas, sim, e, unit_color, view, true, HIT_UNIT);
        }
        if !drawn {
            if let Some(t) = sim.world.get::<Transform>(e) {
                // Направление взгляда: стрелка от центра по повороту.
                let dir = Vec2::new(1.0, 0.0).rotated(t.rotation.radians());
                canvas.line(view.to_screen(t.position), view.to_screen(t.position + dir * 0.7), 3.0, ARROW);
            }
        }
    }
    for e in sim.world.with::<Enemy>() {
        let sprite = sim.world.get::<SpriteRef>(e).map(|s| s.def.clone());
        // Противник, который упёрся в юнит, атакует; иначе идёт.
        let blocked = sim.world.get::<Enemy>(e).map_or(false, |en| en.blocked_by.is_some());
        let state = if blocked { "attack" } else { "walk" };
        let drawn = match (sprite, sim.world.get::<Transform>(e)) {
            (Some(def), Some(t)) => draw_entity_sprite(canvas, assets, &def, state, sim.time, t, view),
            _ => false,
        };
        if !drawn {
            draw_colliders(canvas, sim, e, ENEMY_COL, view, false, HIT_ENEMY);
        }
        if show_hitboxes {
            draw_colliders(canvas, sim, e, ENEMY_COL, view, true, HIT_ENEMY);
        }
        draw_health_bar(canvas, sim, e, view);
    }
    for e in sim.world.with::<Projectile>() {
        if let Some(t) = sim.world.get::<Transform>(e) {
            canvas.fill_circle(view.to_screen(t.position), view.len(0.15), Color::rgb(255, 240, 180));
        }
    }
    // Навесные снаряды: тень на земле и тело, поднятое по параболе.
    for e in sim.world.with::<LobShell>() {
        let (Some(shell), Some(t)) = (sim.world.get::<LobShell>(e), sim.world.get::<Transform>(e)) else {
            continue;
        };
        let k = if shell.duration > 0.0 { (shell.elapsed / shell.duration).clamp(0.0, 1.0) } else { 1.0 };
        let lift = 4.0 * shell.height * k * (1.0 - k);
        let ground = view.to_screen(t.position);
        canvas.fill_circle(ground, view.len(0.14), Color::rgba(0, 0, 0, 110));
        canvas.fill_circle(ground - Vec2::new(0.0, view.len(lift)), view.len(0.2), Color::rgb(255, 170, 90));
    }
    for e in sim.world.with::<Coin>() {
        if let Some(t) = sim.world.get::<Transform>(e) {
            let c = view.to_screen(t.position);
            canvas.fill_circle(c, view.len(0.4), COIN_COL);
            canvas.ring(c, view.len(0.4), 2.0, Color::rgb(160, 120, 20));
        }
    }

    draw_hud(canvas, sim);
    draw_shop(canvas, sim, hud);
    if hud.paused {
        let w = canvas.width as f32;
        draw_label_centered(canvas, w / 2.0, 24.0, "ПАУЗА", 20.0, Color::rgb(255, 240, 200));
    }
    // Надписи правил логики: по центру, сверху вниз, пока не истекли.
    let w = canvas.width as f32;
    let mut y = 60.0;
    for m in sim.messages.iter().filter(|m| m.until > sim.time) {
        draw_label_centered(canvas, w / 2.0, y, &m.text, 22.0, Color::rgb(255, 255, 255));
        y += 30.0;
    }
}

/// Рисует кадр спрайта в состоянии `state`. Возвращает `false`, если картинку не удалось загрузить.
fn draw_entity_sprite(
    canvas: &mut Canvas,
    assets: &mut Assets,
    def: &SpriteDef,
    state: &str,
    time: f32,
    t: &Transform,
    view: View,
) -> bool {
    match assets.get(&def.file) {
        Some(image) => {
            draw_sprite(
                canvas,
                image,
                def,
                state,
                time,
                t.position,
                t.rotation.radians(),
                view.scale,
                view.offset,
            );
            true
        }
        None => false,
    }
}

/// Фон: картинка растягивается на область фона (или на всю сцену). Без картинки ничего не рисуется.
fn draw_background(canvas: &mut Canvas, grid: &GridDef, visuals: &VisualsDef, view: View, assets: &mut Assets) {
    let Some(file) = visuals.background.as_deref() else {
        return;
    };
    let (min, max) = scene_bounds(grid, visuals);
    let (a, b) = match visuals.area {
        Some(r) => (Vec2::new(r.x, r.y), Vec2::new(r.x + r.w, r.y + r.h)),
        None => (min, max),
    };
    let (a, b) = (view.to_screen(a), view.to_screen(b));
    if let Some(img) = assets.get(file) {
        draw_image_rect(canvas, img, a.x, a.y, b.x, b.y);
    }
}

/// Клетки: картинка по чётности клетки (шахматка), если задана; иначе цвет.
fn draw_grid(canvas: &mut Canvas, grid: &GridDef, visuals: &VisualsDef, view: View, assets: &mut Assets) {
    for row in 0..grid.rows {
        for col in 0..grid.cols {
            let x = grid.origin.x + col as f32 * grid.cell_size;
            let y = grid.origin.y + row as f32 * grid.cell_size;
            let a = view.to_screen(Vec2::new(x, y));
            let b = view.to_screen(Vec2::new(x + grid.cell_size, y + grid.cell_size));
            let file = if (row + col) % 2 == 0 { visuals.cell_even.as_deref() } else { visuals.cell_odd.as_deref() };
            match file.and_then(|f| assets.get(f)) {
                Some(img) => draw_image_rect(canvas, img, a.x, a.y, b.x, b.y),
                None => {
                    let c = if (row + col) % 2 == 0 { CELL_A } else { CELL_B };
                    canvas.fill_rect(a.x, a.y, b.x, b.y, c);
                }
            }
        }
    }
}

/// Украшения: картинки на своих прямоугольниках, поверх фона и поля, под дорожкой и юнитами.
fn draw_decor(canvas: &mut Canvas, visuals: &VisualsDef, view: View, assets: &mut Assets) {
    for d in &visuals.decor {
        let a = view.to_screen(Vec2::new(d.x, d.y));
        let b = view.to_screen(Vec2::new(d.x + d.w, d.y + d.h));
        if let Some(img) = assets.get(&d.file) {
            draw_image_rect(canvas, img, a.x, a.y, b.x, b.y);
        }
    }
}

fn draw_path(canvas: &mut Canvas, path: &[Vec2], grid: &GridDef, view: View) {
    // Полоса дорожки: толщина одной клетки, по точкам маршрута.
    for w in path.windows(2) {
        canvas.line(
            view.to_screen(w[0]),
            view.to_screen(w[1]),
            view.len(grid.cell_size * 0.9),
            PATH,
        );
    }
}

fn draw_colliders(
    canvas: &mut Canvas,
    sim: &Simulation,
    e: u64,
    body: Color,
    view: View,
    show_hitboxes: bool,
    hit: Color,
) {
    let Some(parts) = sim.world.get::<Colliders>(e).map(|_| world_parts(&sim.world, e)) else {
        return;
    };
    for part in parts {
        let fill = if show_hitboxes { hit } else { body };
        match &part.shape {
            WorldShape::Circle { center, radius } => {
                canvas.fill_circle(view.to_screen(*center), view.len(*radius), fill);
            }
            WorldShape::Convex { points } => {
                let screen: Vec<Vec2> = points.iter().map(|&p| view.to_screen(p)).collect();
                canvas.fill_polygon(&screen, fill);
            }
            WorldShape::Capsule { a, b, radius } => {
                canvas.line(view.to_screen(*a), view.to_screen(*b), view.len(radius * 2.0), fill);
            }
        }
    }
}

fn draw_health_bar(canvas: &mut Canvas, sim: &Simulation, e: u64, view: View) {
    let (Some(t), Some(h)) = (sim.world.get::<Transform>(e), sim.world.get::<Health>(e)) else {
        return;
    };
    let c = view.to_screen(t.position + Vec2::new(0.0, -0.8));
    let w = view.len(1.0);
    let frac = (h.current / h.max).clamp(0.0, 1.0);
    canvas.fill_rect(c.x - w / 2.0, c.y - 3.0, c.x + w / 2.0, c.y + 3.0, HP_BG);
    canvas.fill_rect(c.x - w / 2.0, c.y - 3.0, c.x - w / 2.0 + w * frac, c.y + 3.0, HP_FG);
}

fn draw_hud(canvas: &mut Canvas, sim: &Simulation) {
    // Жизни: квадратики в левом верхнем углу.
    for i in 0..sim.lives.max(0) {
        let x = 12.0 + i as f32 * 18.0;
        canvas.fill_rect(x, 12.0, x + 12.0, 24.0, Color::rgb(230, 80, 90));
    }
    // Золото: значок монеты и число справа вверху.
    let w = canvas.width as f32;
    canvas.fill_circle(Vec2::new(w - 28.0, 20.0), 9.0, COIN_COL);
    canvas.ring(Vec2::new(w - 28.0, 20.0), 9.0, 2.0, Color::rgb(160, 120, 20));
    let gold = sim.wallet.balance(GOLD).max(0).to_string();
    let gold_x = w - 48.0 - text_width(&gold, 3.0);
    draw_digits(canvas, gold_x, 12.0, &gold, 3.0, Color::rgb(255, 240, 200));
    draw_label(canvas, gold_x - 8.0 - label_width("Золото", 14.0), 12.0, "Золото", 14.0, Color::rgb(200, 210, 230));
    // Волна: номер и общее число волн.
    let total = sim.waves.waves.len();
    let wave_text = format!("{}/{}", (sim.waves.index + 1).min(total), total);
    let wave_x = w - 12.0 - text_width(&wave_text, 2.0);
    draw_digits(canvas, wave_x, 40.0, &wave_text, 2.0, Color::rgb(200, 210, 230));
    draw_label(canvas, wave_x - 8.0 - label_width("Волна", 14.0), 36.0, "Волна", 14.0, Color::rgb(200, 210, 230));

    let banner = match sim.status {
        Status::Playing => None,
        Status::Won => Some((Color::rgb(60, 180, 90), "ПОБЕДА")),
        Status::Lost => Some((Color::rgb(190, 50, 50), "ПОРАЖЕНИЕ")),
    };
    if let Some((c, text)) = banner {
        let h = canvas.height as f32;
        canvas.fill_rect(w * 0.25, h * 0.45, w * 0.75, h * 0.55, c);
        draw_label_centered(canvas, w / 2.0, h / 2.0, text, 28.0, Color::rgb(255, 255, 255));
    }
}

/// Панель магазина: значки юнитов с ценами. Выбранный юнит обведён.
fn draw_shop(canvas: &mut Canvas, sim: &Simulation, hud: Hud) {
    let h = canvas.height as f32;
    for (index, (x0, y0, x1, y1)) in shop_slots(h, sim.unit_types.len()) {
        let Some(def) = sim.unit_types.get(index) else { continue };
        let selected = hud.selected == Some(index);
        let frame = match (selected, hud.denied) {
            (true, true) => Color::rgb(220, 60, 60),
            (true, false) => Color::rgb(245, 245, 245),
            _ => Color::rgb(70, 78, 92),
        };
        canvas.fill_rect(x0 - 2.0, y0 - 2.0, x1 + 2.0, y1 + 2.0, frame);
        canvas.fill_rect(x0, y0, x1, y1, Color::rgb(30, 34, 42));
        let body = SLOT_COLORS[index % SLOT_COLORS.len()];
        canvas.fill_circle(Vec2::new((x0 + x1) / 2.0, y0 + 20.0), 12.0, body);
        let name: String = def.name.chars().take(9).collect();
        let name_color = if selected { Color::rgb(245, 245, 245) } else { Color::rgb(170, 180, 200) };
        draw_label_centered(canvas, (x0 + x1) / 2.0, y0 + 56.0, &name, 11.0, name_color);
        let cost_text = def.cost.to_string();
        let affordable = sim.wallet.can_afford(GOLD, def.cost);
        let text_col = if affordable { Color::rgb(255, 240, 200) } else { Color::rgb(140, 110, 110) };
        draw_digits(
            canvas,
            (x0 + x1) / 2.0 - text_width(&cost_text, 2.0) / 2.0,
            y0 + 38.0,
            &cost_text,
            2.0,
            text_col,
        );
    }
}

/// Ширина строки цифр при размере точки `px`: три колонки и пробел между символами.
fn text_width(text: &str, px: f32) -> f32 {
    text.chars().count() as f32 * 4.0 * px - px
}

/// Шрифт 3×5 для цифр и «/». Каждая строка — три бита, старший бит слева.
fn glyph(c: char) -> Option<[u8; 5]> {
    Some(match c {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b001, 0b001, 0b001],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        '/' => [0b001, 0b001, 0b010, 0b100, 0b100],
        _ => return None,
    })
}

/// Рисует строку цифр пикселями размера `px`.
pub fn draw_digits(canvas: &mut Canvas, x: f32, y: f32, text: &str, px: f32, color: Color) {
    let mut cx = x;
    for c in text.chars() {
        if let Some(rows) = glyph(c) {
            for (r, bits) in rows.iter().enumerate() {
                for col in 0..3 {
                    if bits & (0b100 >> col) != 0 {
                        let fx = cx + col as f32 * px;
                        let fy = y + r as f32 * px;
                        canvas.fill_rect(fx, fy, fx + px, fy + px, color);
                    }
                }
            }
        }
        cx += 4.0 * px;
    }
}
