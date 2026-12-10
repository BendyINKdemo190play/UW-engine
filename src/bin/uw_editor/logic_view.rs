//! Окно «Граф логики»: блоки на поле, связи мышью и настройки выбранного блока.
//!
//! Все правки идут через `Editor`, поэтому отмена работает. Во время перетаскивания
//! блок двигается только на экране, а в проект записывается один раз, при отпускании.

use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use uw_engine::editor::Editor;
use uw_engine::project::{Compare, Node, NodeKind, Quantity, Sfx, Trigger};

const NODE_W: f32 = 200.0;
const NODE_H: f32 = 56.0;
const CANVAS_W: f32 = 620.0;
const CANVAS_H: f32 = 440.0;
/// Радиус, в котором отпускание связи считается попаданием во вход.
const PORT_HIT: f32 = 14.0;

#[derive(Default)]
pub struct LogicUi {
    pub open: bool,
    selected: Option<u32>,
    /// Блок, который тянут мышью: номер и его экранная позиция до отпускания кнопки.
    drag: Option<(u32, Pos2)>,
    /// Связь, которую тянут от выхода: номер блока и номер выхода.
    linking: Option<(u32, u8)>,
    /// Текст надписи, который печатают сейчас; в проект уходит при уходе с поля.
    text_draft: Option<(u32, String)>,
    status: String,
}

impl LogicUi {
    pub fn show(&mut self, ctx: &egui::Context, editor: &mut Editor) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new("Граф логики")
            .open(&mut open)
            .default_size([880.0, 580.0])
            .show(ctx, |ui| self.body(ui, editor));
        self.open = open;
    }

    fn body(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        ui.label(
            "Событие запускает цепочку. Тяните от выхода (кружок справа) ко входу (кружок слева) \
             следующего блока. Правый щелчок по выходу — отвязать. Проверка «если» имеет два выхода: \
             верхний — «да», нижний — «нет».",
        );
        ui.horizontal_wrapped(|ui| {
            if ui.button("+ Событие").clicked() {
                self.add(editor, NodeKind::Trigger(Trigger::WaveStarted));
            }
            if ui.button("+ Если").clicked() {
                self.add(editor, NodeKind::Check { what: Quantity::Gold, op: Compare::AtLeast, value: 50 });
            }
            if ui.button("+ Звук").clicked() {
                self.add(editor, NodeKind::PlaySound(Sfx::Coin));
            }
            if ui.button("+ Золото").clicked() {
                self.add(editor, NodeKind::AddGold(5));
            }
            if ui.button("+ Надпись").clicked() {
                self.add(editor, NodeKind::ShowMessage { text: "Текст".into(), seconds: 2.0 });
            }
        });
        if !self.status.is_empty() {
            ui.colored_label(Color32::from_rgb(230, 120, 110), self.status.as_str());
        }
        ui.horizontal_top(|ui| {
            self.canvas(ui, editor);
            ui.vertical(|ui| {
                ui.set_width(230.0);
                self.inspector(ui, editor);
            });
        });
    }

    fn add(&mut self, editor: &mut Editor, kind: NodeKind) {
        let n = editor.logic().nodes.len() as f32;
        let x = 20.0 + (n % 4.0) * 150.0;
        let y = 20.0 + ((n / 4.0).floor() % 6.0) * 70.0;
        match editor.add_logic_node(kind, x, y) {
            Ok(id) => {
                self.selected = Some(id);
                self.status.clear();
            }
            Err(e) => self.status = super::error_text(&e),
        }
    }

    fn canvas(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(CANVAS_W, CANVAS_H), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, Color32::from_rgb(24, 28, 36));
        let origin = rect.min;
        let graph = editor.logic().clone();

        // Положения блоков на экране: во время перетаскивания — текущее, иначе из проекта.
        let place = |n: &Node| -> Pos2 {
            match self.drag {
                Some((id, p)) if id == n.id => p,
                _ => origin + Vec2::new(n.x, n.y),
            }
        };
        let positions: Vec<(u32, Pos2)> = graph.nodes.iter().map(|n| (n.id, place(n))).collect();
        let pos_of = |id: u32| positions.iter().find(|(n, _)| *n == id).map(|(_, p)| *p);

        // Связи рисуются под блоками.
        for link in &graph.links {
            let (Some(from), Some(to)) = (pos_of(link.from), pos_of(link.to)) else { continue };
            let outs = graph.node(link.from).map_or(1, |n| n.kind.outputs());
            let a = out_port(from, link.port, outs);
            let b = in_port(to);
            draw_link(&painter, a, b, Color32::from_rgb(200, 200, 210));
        }
        // Связь, которую тянут сейчас.
        if let Some((from_id, port)) = self.linking {
            if let (Some(from), Some(pointer)) = (pos_of(from_id), ui.input(|i| i.pointer.hover_pos())) {
                let outs = graph.node(from_id).map_or(1, |n| n.kind.outputs());
                draw_link(&painter, out_port(from, port, outs), pointer, Color32::from_rgb(255, 210, 90));
            }
        }

        for node in &graph.nodes {
            let Some(p) = pos_of(node.id) else { continue };
            let body = Rect::from_min_size(p, Vec2::new(NODE_W, NODE_H));
            let resp = ui.interact(body, ui.scope_id().with(("node", node.id)), Sense::click_and_drag());
            if resp.clicked() {
                self.selected = Some(node.id);
            }
            if resp.drag_started() {
                self.selected = Some(node.id);
                self.drag = Some((node.id, p));
            }
            if resp.dragged() {
                if let Some((id, cur)) = self.drag {
                    if id == node.id {
                        self.drag = Some((id, cur + resp.drag_delta()));
                    }
                }
            }
            if resp.drag_stopped() {
                if let Some((id, cur)) = self.drag.take() {
                    if id == node.id {
                        let rel = cur - origin;
                        if let Err(e) = editor.move_logic_node(id, rel.x, rel.y) {
                            self.status = super::error_text(&e);
                        }
                    }
                }
            }

            let (title, detail) = describe(&node.kind);
            let selected = self.selected == Some(node.id);
            painter.rect_filled(body, 6.0, kind_color(&node.kind));
            let border = if selected { Stroke::new(2.0, Color32::WHITE) } else { Stroke::new(1.0, Color32::from_gray(20)) };
            painter.rect_stroke(body, 6.0, border, egui::StrokeKind::Outside);
            painter.text(p + Vec2::new(10.0, 8.0), egui::Align2::LEFT_TOP, title, FontId::proportional(13.0), Color32::WHITE);
            painter.text(p + Vec2::new(10.0, 28.0), egui::Align2::LEFT_TOP, detail, FontId::proportional(12.0), Color32::from_gray(225));

            // Вход: принимает связь. Отпускание связи над ним создаёт её.
            if node.kind.has_input() {
                let port = in_port(p);
                painter.circle_filled(port, 6.0, Color32::from_gray(235));
            }
            // Выходы: тянуть, чтобы соединить; правый щелчок — отвязать.
            for k in 0..node.kind.outputs() {
                let port = out_port(p, k, node.kind.outputs());
                let hit = Rect::from_center_size(port, Vec2::splat(16.0));
                let presp = ui.interact(hit, ui.scope_id().with(("out", node.id, k)), Sense::click_and_drag());
                let linked = graph.next(node.id, k).is_some();
                painter.circle_filled(port, 6.0, if linked { Color32::from_rgb(255, 210, 90) } else { Color32::from_gray(150) });
                if presp.drag_started() {
                    self.linking = Some((node.id, k));
                }
                if presp.secondary_clicked() && linked {
                    if let Err(e) = editor.unlink_logic(node.id, k) {
                        self.status = super::error_text(&e);
                    }
                }
            }
        }

        // Отпускание кнопки: если тянули связь, соединяем с блоком под курсором.
        if let Some((from, port)) = self.linking {
            if ui.input(|i| i.pointer.primary_released()) {
                self.linking = None;
                let pointer = ui.input(|i| i.pointer.interact_pos());
                if let Some(pointer) = pointer {
                    let target = graph.nodes.iter().find(|n| {
                        n.kind.has_input()
                            && n.id != from
                            && in_port(pos_of(n.id).unwrap_or(origin)).distance(pointer) <= PORT_HIT
                    });
                    if let Some(to) = target {
                        if let Err(e) = editor.link_logic(from, port, to.id) {
                            self.status = super::error_text(&e);
                        } else {
                            self.status.clear();
                        }
                    }
                }
            }
        }
    }

    fn inspector(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        ui.heading("Блок");
        let Some(id) = self.selected else {
            ui.label("Щёлкните блок на поле, чтобы настроить его.");
            return;
        };
        let Some(node) = editor.logic().node(id).cloned() else {
            self.selected = None;
            return;
        };
        let mut kind = node.kind.clone();
        match &mut kind {
            NodeKind::Trigger(t) => {
                egui::ComboBox::from_id_salt(("trigger", id))
                    .selected_text(t.label())
                    .show_ui(ui, |ui| {
                        for v in Trigger::ALL {
                            ui.selectable_value(t, v, v.label());
                        }
                    });
            }
            NodeKind::Check { what, op, value } => {
                egui::ComboBox::from_id_salt(("what", id))
                    .selected_text(what.label())
                    .show_ui(ui, |ui| {
                        for v in Quantity::ALL {
                            ui.selectable_value(what, v, v.label());
                        }
                    });
                egui::ComboBox::from_id_salt(("op", id))
                    .selected_text(op.label())
                    .show_ui(ui, |ui| {
                        for v in Compare::ALL {
                            ui.selectable_value(op, v, v.label());
                        }
                    });
                ui.horizontal(|ui| {
                    ui.label("значение");
                    ui.add(egui::DragValue::new(value).range(-100000..=100000));
                });
            }
            NodeKind::PlaySound(s) => {
                egui::ComboBox::from_id_salt(("sfx", id))
                    .selected_text(s.label())
                    .show_ui(ui, |ui| {
                        for v in Sfx::ALL {
                            ui.selectable_value(s, v, v.label());
                        }
                    });
            }
            NodeKind::AddGold(n) => {
                ui.horizontal(|ui| {
                    ui.label("золото");
                    ui.add(egui::DragValue::new(n).range(-9999..=9999));
                });
                ui.label("Отрицательное — списать, если хватает.");
            }
            NodeKind::ShowMessage { text: stored, seconds } => {
                // Текст правится в черновике и уходит в проект при потере фокуса.
                let mut text = match &self.text_draft {
                    Some((d, draft)) if *d == id => draft.clone(),
                    _ => stored.clone(),
                };
                ui.label("текст");
                let resp = ui.add(egui::TextEdit::multiline(&mut text).desired_rows(2).desired_width(220.0));
                if resp.lost_focus() {
                    *stored = text.clone();
                    self.text_draft = None;
                } else {
                    self.text_draft = Some((id, text));
                }
                ui.horizontal(|ui| {
                    ui.label("секунд");
                    ui.add(egui::DragValue::new(seconds).speed(0.1).range(0.1..=60.0));
                });
            }
        }
        if kind != node.kind {
            match editor.set_logic_kind(id, kind) {
                Ok(()) => self.status.clear(),
                Err(e) => self.status = super::error_text(&e),
            }
        }

        ui.separator();
        let outs = node.kind.outputs();
        let linked: Vec<u8> = (0..outs).filter(|k| editor.logic().next(id, *k).is_some()).collect();
        if !linked.is_empty() && ui.button("Отвязать выходы").clicked() {
            for k in linked {
                let _ = editor.unlink_logic(id, k);
            }
        }
        if ui.button("Удалить блок").clicked() {
            match editor.remove_logic_node(id) {
                Ok(()) => {
                    self.selected = None;
                    self.text_draft = None;
                }
                Err(e) => self.status = super::error_text(&e),
            }
        }
        if let Some(reason) = node.kind.problem() {
            ui.colored_label(Color32::from_rgb(230, 120, 110), reason);
        }
    }
}

/// Точка входа блока: левый край, по середине высоты.
fn in_port(p: Pos2) -> Pos2 {
    p + Vec2::new(0.0, NODE_H / 2.0)
}

/// Точка выхода `k` из `outs`: правый край, выходы распределены по высоте.
fn out_port(p: Pos2, k: u8, outs: u8) -> Pos2 {
    let step = NODE_H / (outs as f32 + 1.0);
    p + Vec2::new(NODE_W, step * (k as f32 + 1.0))
}

/// Кривая от выхода к входу: ломаная из отрезков.
fn draw_link(painter: &egui::Painter, a: Pos2, b: Pos2, color: Color32) {
    let dx = ((b.x - a.x).abs() * 0.5).max(40.0);
    let c1 = a + Vec2::new(dx, 0.0);
    let c2 = b - Vec2::new(dx, 0.0);
    let mut points = Vec::with_capacity(25);
    for i in 0..=24 {
        let t = i as f32 / 24.0;
        let u = 1.0 - t;
        let p = a.to_vec2() * (u * u * u)
            + c1.to_vec2() * (3.0 * u * u * t)
            + c2.to_vec2() * (3.0 * u * t * t)
            + b.to_vec2() * (t * t * t);
        points.push(p.to_pos2());
    }
    painter.add(egui::Shape::line(points, Stroke::new(2.0, color)));
}

fn describe(kind: &NodeKind) -> (&'static str, String) {
    match kind {
        NodeKind::Trigger(t) => ("Событие", t.label().to_string()),
        NodeKind::Check { what, op, value } => ("Если", format!("{} {} {}", what.label(), op.label(), value)),
        NodeKind::PlaySound(s) => ("Звук", s.label().to_string()),
        NodeKind::AddGold(n) => ("Золото", format!("{n:+}")),
        NodeKind::ShowMessage { text, .. } => {
            let short: String = text.chars().take(26).collect();
            ("Надпись", short)
        }
    }
}

fn kind_color(kind: &NodeKind) -> Color32 {
    match kind {
        NodeKind::Trigger(_) => Color32::from_rgb(150, 110, 40),
        NodeKind::Check { .. } => Color32::from_rgb(110, 70, 150),
        _ => Color32::from_rgb(45, 115, 105),
    }
}
