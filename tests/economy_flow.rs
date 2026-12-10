//! Игровой цикл экономики: покупка, занятость поля, освобождение клеток, монеты и курсор.

use uw_engine::core::PlaceError;
use uw_engine::geometry::Vec2;
use uw_engine::project::{demo_project, CoinDef, EconomyDef};
use uw_engine::sim::components::{Coin, CurrencyId, Health, Transform};
use uw_engine::sim::economy::GOLD;
use uw_engine::sim::{BuyError, Event, Simulation};

const DT: f32 = 1.0 / 60.0;

/// Индекс типа юнита по имени в собранной симуляции.
fn ty(sim: &Simulation, name: &str) -> usize {
    sim.unit_types.iter().position(|t| t.name == name).expect("тип есть в демо")
}

/// Демо-проект без монет и с заданным золотом, чтобы каждый тест был предсказуем.
fn sim_with_gold(gold: i64) -> Simulation {
    let mut p = demo_project();
    p.coins = None;
    p.economy = EconomyDef { starting_gold: gold, ..p.economy };
    p.build().expect("проект собирается")
}

#[test]
fn purchase_needs_enough_gold() {
    let mut sim = sim_with_gold(10);
    assert_eq!(
        sim.buy_unit(ty(&sim, "Лучник"), 0, 0),
        Err(BuyError::NotEnoughGold { needed: 40, have: 10 })
    );
    assert_eq!(sim.wallet.balance(GOLD), 10, "неудачная покупка не списывает золото");
}

#[test]
fn purchase_spends_gold_and_occupies_cell() {
    let mut sim = sim_with_gold(100);
    sim.buy_unit(ty(&sim, "Лучник"), 0, 0).expect("покупка проходит");
    assert_eq!(sim.wallet.balance(GOLD), 60);
    assert_eq!(
        sim.buy_unit(ty(&sim, "Лучник"), 0, 0),
        Err(BuyError::Placement(PlaceError::Occupied))
    );
}

#[test]
fn archers_cannot_be_bought_on_path_but_swordsmen_can() {
    let mut sim = sim_with_gold(500);
    // Ряд 2 — дорожка (y = 2.5).
    assert_eq!(
        sim.buy_unit(ty(&sim, "Лучник"), 1, 2),
        Err(BuyError::Placement(PlaceError::NotBuildable))
    );
    assert!(sim.buy_unit(ty(&sim, "Мечник"), 1, 2).is_ok(), "блокер ставится на дорожку");
}

#[test]
fn dead_unit_frees_its_cell_for_a_new_purchase() {
    let mut sim = sim_with_gold(200);
    let e = sim.buy_unit(ty(&sim, "Лучник"), 0, 0).unwrap();
    assert!(sim.buy_unit(ty(&sim, "Лучник"), 0, 0).is_err());
    sim.world.get_mut::<Health>(e).unwrap().current = 0.0;
    sim.world.despawn(e);
    sim.step(DT);
    assert!(sim.buy_unit(ty(&sim, "Лучник"), 0, 0).is_ok(), "клетка освободилась после гибели");
}

#[test]
fn cursor_collects_coin_once_and_adds_value() {
    let mut p = demo_project();
    p.coins = None;
    p.economy.starting_gold = 0;
    let mut sim = p.build().unwrap();
    // Монета создаётся вручную над полем, чтобы не зависеть от таймера.
    let coin = sim.world.spawn();
    sim.world.insert(coin, Transform { position: Vec2::new(2.5, 1.5), rotation: Default::default() });
    sim.world.insert(
        coin,
        Coin { currency: GOLD, value: 7, fall_speed: 0.0, collected: false, despawn_y: 100.0 },
    );
    sim.world.insert(
        coin,
        uw_engine::sim::components::Colliders {
            parts: vec![uw_engine::sim::components::ColliderPart {
                shape: uw_engine::geometry::Shape::Circle { radius: 0.4 },
                offset: Vec2::ZERO,
                layer: uw_engine::sim::layers::COIN,
                mask: 0,
            }],
        },
    );
    // Курсор вне монеты — ничего не собирается.
    sim.set_cursor(Vec2::new(0.0, 0.0));
    sim.step(DT);
    assert_eq!(sim.wallet.balance(GOLD), 0);
    // Курсор на монете — собирается один раз.
    sim.set_cursor(Vec2::new(2.5, 1.5));
    sim.step(DT);
    sim.step(DT);
    assert_eq!(sim.wallet.balance(GOLD), 7);
    assert!(!sim.world.is_alive(coin));
    let collected = sim.events.drain().iter().filter(|e| matches!(e, Event::CoinCollected { .. })).count();
    assert_eq!(collected, 1);
}

#[test]
fn coin_spawner_drops_coins_over_time() {
    let mut p = demo_project();
    p.coins = Some(CoinDef {
        interval: 1.0,
        value: 5,
        fall_speed: 0.5,
        x_min: 1.0,
        x_max: 6.0,
        spawn_y: -0.5,
        despawn_y: 10.0,
    });
    let mut sim = p.build().unwrap();
    for _ in 0..(60 * 3) {
        sim.step(DT);
    }
    assert!(sim.world.with::<Coin>().len() >= 2, "за 3 секунды при интервале 1 с падают монеты");
}

#[test]
fn currency_id_is_gold() {
    assert_eq!(GOLD, CurrencyId(0));
}
