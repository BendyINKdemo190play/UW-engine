//! Граф логики: цепочки от событий, ветвление по проверкам, проверка проекта и правки редактора.

use uw_engine::editor::{EditError, Editor};
use uw_engine::project::{
    demo_project, Compare, Link, LogicGraph, Node, NodeKind, Quantity, Sfx, Trigger, ValidationError,
};
use uw_engine::sim::economy::GOLD;
use uw_engine::sim::{Event, Simulation};

/// Крутит симуляцию до `seconds` секунд времени.
fn run_for(sim: &mut Simulation, seconds: f32) {
    let dt = 1.0 / 60.0;
    while sim.time < seconds && sim.status == uw_engine::sim::Status::Playing {
        sim.step(dt);
    }
}

fn node(id: u32, kind: NodeKind) -> Node {
    Node { id, x: 0.0, y: 0.0, kind }
}

fn link(from: u32, port: u8, to: u32) -> Link {
    Link { from, port, to }
}

fn sim_with(g: LogicGraph) -> Simulation {
    let mut p = demo_project();
    p.logic = g;
    p.build().expect("проект с логикой собирается")
}

/// Цепочка: событие «начало волны», затем действия подряд.
fn chain(actions: Vec<NodeKind>) -> LogicGraph {
    let mut nodes = vec![node(1, NodeKind::Trigger(Trigger::WaveStarted))];
    let mut links = Vec::new();
    let mut prev = 1;
    for (i, kind) in actions.into_iter().enumerate() {
        let id = i as u32 + 2;
        nodes.push(node(id, kind));
        links.push(link(prev, 0, id));
        prev = id;
    }
    LogicGraph { nodes, links }
}

fn has_message(sim: &Simulation, text: &str) -> bool {
    sim.messages.iter().any(|m| m.text == text)
}

#[test]
fn wave_start_shows_demo_message() {
    let mut sim = demo_project().build().unwrap();
    assert!(sim.messages.is_empty());
    run_for(&mut sim, 2.0);
    assert!(has_message(&sim, "Новая волна!"), "messages: {:?}", sim.messages);
}

#[test]
fn message_expires_after_its_seconds() {
    let mut sim = sim_with(chain(vec![NodeKind::ShowMessage { text: "Тест".into(), seconds: 0.5 }]));
    run_for(&mut sim, 1.5);
    let started = sim.time;
    assert!(started > 1.0);
    run_for(&mut sim, started + 1.0);
    assert!(sim.messages.iter().all(|m| m.until > sim.time), "stale: {:?}", sim.messages);
}

#[test]
fn gold_block_changes_balance_exactly() {
    let mut plain = demo_project().build().unwrap();
    let mut rich = sim_with(chain(vec![NodeKind::AddGold(50)]));
    run_for(&mut plain, 1.5);
    run_for(&mut rich, 1.5);
    assert_eq!(rich.wallet.balance(GOLD) - plain.wallet.balance(GOLD), 50);
}

#[test]
fn sound_block_queues_playsound_event() {
    let mut sim = sim_with(chain(vec![NodeKind::PlaySound(Sfx::Victory)]));
    run_for(&mut sim, 1.5);
    let played = sim.events.since(0).iter().any(|e| matches!(e, Event::PlaySound { sfx: Sfx::Victory }));
    assert!(played);
}

#[test]
fn check_gold_takes_no_branch_when_too_poor() {
    // Если золото не меньше 100000 — надпись «да»; иначе — +7 золота.
    let g = LogicGraph {
        nodes: vec![
            node(1, NodeKind::Trigger(Trigger::WaveStarted)),
            node(2, NodeKind::Check { what: Quantity::Gold, op: Compare::AtLeast, value: 100000 }),
            node(3, NodeKind::ShowMessage { text: "да".into(), seconds: 2.0 }),
            node(4, NodeKind::AddGold(7)),
        ],
        links: vec![link(1, 0, 2), link(2, 0, 3), link(2, 1, 4)],
    };
    let mut plain = demo_project().build().unwrap();
    let mut branched = sim_with(g);
    run_for(&mut plain, 1.5);
    run_for(&mut branched, 1.5);
    assert!(!has_message(&branched, "да"));
    assert_eq!(branched.wallet.balance(GOLD) - plain.wallet.balance(GOLD), 7);
}

#[test]
fn check_lives_takes_yes_branch_when_alive() {
    let g = LogicGraph {
        nodes: vec![
            node(1, NodeKind::Trigger(Trigger::WaveStarted)),
            node(2, NodeKind::Check { what: Quantity::Lives, op: Compare::AtLeast, value: 1 }),
            node(3, NodeKind::ShowMessage { text: "жив".into(), seconds: 2.0 }),
            node(4, NodeKind::ShowMessage { text: "мёртв".into(), seconds: 2.0 }),
        ],
        links: vec![link(1, 0, 2), link(2, 0, 3), link(2, 1, 4)],
    };
    let mut sim = sim_with(g);
    run_for(&mut sim, 1.5);
    assert!(has_message(&sim, "жив"));
    assert!(!has_message(&sim, "мёртв"));
}

#[test]
fn bad_logic_is_reported_by_validation() {
    let mut p = demo_project();
    p.logic = chain(vec![NodeKind::ShowMessage { text: " ".into(), seconds: 1.0 }]);
    assert!(p.validate().iter().any(|e| matches!(e, ValidationError::BadLogic { .. })));

    let mut p = demo_project();
    p.logic = LogicGraph {
        nodes: vec![node(1, NodeKind::AddGold(1)), node(2, NodeKind::AddGold(1))],
        links: vec![link(1, 0, 2), link(2, 0, 1)],
    };
    assert!(p.validate().iter().any(|e| matches!(e, ValidationError::BadLogic { .. })));
}

#[test]
fn editor_refuses_cycles_and_keeps_graph() {
    let mut e = Editor::new(demo_project());
    let before = e.logic().clone();
    let gold = e.add_logic_node(NodeKind::AddGold(1), 0.0, 0.0).unwrap();
    // Сообщение демо (id 2) уже стоит в конце цепочки; замыкаем её на золото и обратно.
    e.link_logic(2, 0, gold).unwrap();
    let before_cycle = e.logic().clone();
    assert!(matches!(e.link_logic(gold, 0, 2), Err(EditError::Invalid(_))));
    assert_eq!(e.logic(), &before_cycle);
    assert!(before.links.len() < before_cycle.links.len());
}

#[test]
fn event_has_no_input_and_branch_port_must_exist() {
    let mut e = Editor::new(demo_project());
    let event = e.add_logic_node(NodeKind::Trigger(Trigger::EnemyDied), 0.0, 0.0).unwrap();
    assert!(matches!(e.link_logic(2, 0, event), Err(EditError::Invalid(_))));
    let gold = e.add_logic_node(NodeKind::AddGold(1), 0.0, 0.0).unwrap();
    assert!(matches!(e.link_logic(gold, 1, 2), Err(EditError::Invalid(_))), "у золота один выход");
}

#[test]
fn linking_replaces_old_link_from_same_port() {
    let mut e = Editor::new(demo_project());
    let gold = e.add_logic_node(NodeKind::AddGold(1), 0.0, 0.0).unwrap();
    e.link_logic(1, 0, gold).unwrap();
    assert_eq!(e.logic().next(1, 0), Some(gold));
    e.unlink_logic(1, 0).unwrap();
    assert_eq!(e.logic().next(1, 0), None);
    assert!(e.undo());
    assert_eq!(e.logic().next(1, 0), Some(gold));
}

#[test]
fn removing_block_removes_its_links_and_undo_restores() {
    let mut e = Editor::new(demo_project());
    let before = e.logic().clone();
    e.remove_logic_node(2).unwrap();
    assert!(e.logic().node(2).is_none());
    assert!(e.logic().links.is_empty());
    assert!(e.undo());
    assert_eq!(e.logic(), &before);
}

#[test]
fn moving_and_changing_settings_are_undoable() {
    let mut e = Editor::new(demo_project());
    e.move_logic_node(2, 500.0, 90.0).unwrap();
    let n = e.logic().node(2).unwrap();
    assert_eq!((n.x, n.y), (500.0, 90.0));
    e.set_logic_kind(2, NodeKind::ShowMessage { text: "Другой".into(), seconds: 3.0 }).unwrap();
    assert!(e.undo());
    assert!(matches!(&e.logic().node(2).unwrap().kind, NodeKind::ShowMessage { text, .. } if text == "Новая волна!"));
}

#[test]
fn graph_survives_save_and_reopen() {
    let dir = std::env::temp_dir().join(format!("uw_logic_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("logic.json");
    let mut e = Editor::new(demo_project());
    e.add_logic_node(NodeKind::Check { what: Quantity::Gold, op: Compare::AtMost, value: 3 }, 10.0, 10.0).unwrap();
    e.save(&file).unwrap();
    let reopened = Editor::open(&file).unwrap();
    assert_eq!(reopened.logic(), e.logic());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn doc_example_of_logic_graph_parses_and_checks() {
    // Тот же пример, что в docs/проект.md: если он перестанет работать, документация врёт.
    let json = r#"{
      "nodes": [
        { "id": 1, "x": 40.0, "y": 40.0, "kind": { "Trigger": "WaveStarted" } },
        { "id": 2, "x": 300.0, "y": 40.0, "kind": { "Check": { "what": "Gold", "op": "AtLeast", "value": 100 } } },
        { "id": 3, "x": 560.0, "y": 0.0, "kind": { "ShowMessage": { "text": "Богато!", "seconds": 2.0 } } },
        { "id": 4, "x": 560.0, "y": 90.0, "kind": { "AddGold": 5 } }
      ],
      "links": [
        { "from": 1, "port": 0, "to": 2 },
        { "from": 2, "port": 0, "to": 3 },
        { "from": 2, "port": 1, "to": 4 }
      ]
    }"#;
    let g: LogicGraph = serde_json::from_str(json).expect("пример из документации читается");
    assert!(g.problems().is_empty(), "{:?}", g.problems());
}
