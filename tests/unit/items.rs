use bevy::prelude::*;
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::AmmoCaliber;
use super::ItemDefs;
use super::ItemId;
use super::ItemStack;
use super::icons::{ICON_SIZE, placeholder_pixels};
use super::scatter::{ITEM_COUNT, SPAWN_TABLE, plan_scatter};
use super::{drop_position, merge_target, oldest_dropped_to_evict};

const HALF: Vec2 = Vec2::new(512.0, 384.0);

fn plan(
    seed: u64,
    avoid: &[Vec2],
    blocked: impl FnMut(Vec2) -> bool,
) -> Vec<(Vec2, super::ItemStack)> {
    plan_scatter(
        &mut StdRng::seed_from_u64(seed),
        ITEM_COUNT,
        HALF,
        avoid,
        56.0,
        blocked,
    )
}

#[test]
fn resupply_keeps_far_from_the_players() {
    let player = Vec2::new(0.0, 0.0);
    let items = plan_scatter(
        &mut StdRng::seed_from_u64(4),
        10,
        HALF,
        &[player],
        300.0,
        |_| false,
    );

    assert!(!items.is_empty());
    for (position, _) in &items {
        assert!(position.distance(player) >= 300.0);
    }
}

fn entity(index: u32) -> Entity {
    Entity::from_raw_u32(index).unwrap()
}

#[test]
fn merging_picks_the_nearest_same_type_stack_that_has_room() {
    let at = Vec2::ZERO;
    let candidates = vec![
        (
            entity(1),
            Vec2::new(10.0, 0.0),
            ItemStack::new(ItemId::Battery, 2),
        ),
        (
            entity(2),
            Vec2::new(5.0, 0.0),
            ItemStack::new(ItemId::Battery, 5),
        ),
        (
            entity(3),
            Vec2::new(4.0, 0.0),
            ItemStack::new(ItemId::Medkit, 1),
        ),
        (
            entity(4),
            Vec2::new(90.0, 0.0),
            ItemStack::new(ItemId::Battery, 1),
        ),
    ];

    assert_eq!(
        merge_target(candidates.clone().into_iter(), at, ItemId::Battery, 5),
        Some(entity(1)),
        "a teli, a másik típusú és a távoli stack kimarad"
    );
    assert_eq!(
        merge_target(candidates.into_iter(), at, ItemId::MetalScrap, 20),
        None
    );
}

#[test]
fn the_oldest_dropped_item_is_evicted_only_at_the_limit() {
    let dropped = || vec![(entity(1), 5.0), (entity(2), 1.0), (entity(3), 9.0)].into_iter();

    assert_eq!(oldest_dropped_to_evict(dropped(), 4), None);
    assert_eq!(oldest_dropped_to_evict(dropped(), 3), Some(entity(2)));
}

#[test]
fn the_same_seed_gives_the_same_layout() {
    assert_eq!(plan(7, &[], |_| false), plan(7, &[], |_| false));
    assert_ne!(plan(7, &[], |_| false), plan(8, &[], |_| false));
}

#[test]
fn items_stay_inside_the_arena_and_apart_from_each_other() {
    let items = plan(1, &[], |_| false);

    assert_eq!(items.len(), ITEM_COUNT);
    for (index, (position, _)) in items.iter().enumerate() {
        assert!(position.x.abs() <= HALF.x && position.y.abs() <= HALF.y);
        for (other, _) in &items[index + 1..] {
            assert!(
                position.distance(*other) >= 28.0,
                "tárgyak egymásra kerültek"
            );
        }
    }
}

#[test]
fn items_keep_away_from_players_and_blocked_areas() {
    let player = Vec2::new(-16.0, -204.0);
    let wall = |position: Vec2| position.x > 0.0;

    let items = plan(3, &[player], wall);

    assert!(!items.is_empty());
    for (position, _) in &items {
        assert!(position.distance(player) >= 56.0);
        assert!(position.x <= 0.0, "falra került tárgy");
    }
}

#[test]
fn stack_sizes_respect_the_table_and_the_item_limits() {
    let defs = ItemDefs::default();
    for (_, stack) in plan(5, &[], |_| false) {
        let entry = SPAWN_TABLE
            .iter()
            .find(|entry| entry.id == stack.id)
            .unwrap();
        assert!((entry.min_count..=entry.max_count).contains(&stack.count));
        assert!(stack.count <= defs.get(stack.id).unwrap().max_stack);
    }
}

#[test]
fn every_caliber_spawns_equally_and_has_its_own_definition() {
    let defs = ItemDefs::default();

    for caliber in AmmoCaliber::ALL {
        let entry = SPAWN_TABLE
            .iter()
            .find(|entry| entry.id == caliber.item_id())
            .expect("every caliber is in the spawn table");
        assert_eq!(entry.weight, 10);
        assert_eq!((entry.min_count, entry.max_count), (1, 2));

        let def = defs
            .get(caliber.item_id())
            .expect("every caliber has a def");
        assert_eq!(def.name, caliber.label());
        assert_eq!(def.max_stack, 8);
    }

    assert_eq!(AmmoCaliber::Rifle556.rounds_per_box(), 30);
    assert_eq!(AmmoCaliber::Pistol45.rounds_per_box(), 30);
    assert_eq!(AmmoCaliber::Shotgun12.rounds_per_box(), 20);
}

#[test]
fn common_items_are_more_frequent_than_rare_ones() {
    let mut scrap = 0;
    let mut medkits = 0;
    for seed in 0..20 {
        for (_, stack) in plan(seed, &[], |_| false) {
            match stack.id {
                ItemId::MetalScrap => scrap += 1,
                ItemId::Medkit => medkits += 1,
                ItemId::Battery | ItemId::Ammo556 | ItemId::Ammo45Acp | ItemId::Ammo12Gauge => {}
            }
        }
    }

    assert!(scrap > medkits * 2, "scrap {scrap}, medkit {medkits}");
    assert!(medkits > 0, "a medkit ritka, de nem lehetetlen");
}

#[test]
fn an_impossible_layout_places_fewer_items_instead_of_hanging() {
    assert!(plan(2, &[], |_| true).is_empty());
}

#[test]
fn drops_land_in_front_of_the_player_or_the_nearest_free_spot() {
    let origin = Vec2::new(10.0, 10.0);

    let free = drop_position(origin, 0.0, HALF, |_| false);
    assert!((free - Vec2::new(44.0, 10.0)).length() < 0.01);

    // Ha előre fal van, oldalra próbálkozik, de a felvételi sugáron kívülre.
    let sideways = drop_position(origin, 0.0, HALF, |point| point.x > origin.x + 20.0);
    assert!(sideways.distance(origin) > 28.0);
    assert!(sideways.x <= origin.x + 20.0);

    assert_eq!(
        drop_position(origin, 0.0, HALF, |_| true),
        origin,
        "zárt hely"
    );

    let edge = Vec2::new(HALF.x - 5.0, 0.0);
    let inward = drop_position(edge, 0.0, HALF, |_| false);
    assert!(
        inward.x < HALF.x - 12.0 + 0.01,
        "nem kerül a pályán kívülre"
    );
}

#[test]
fn placeholder_icons_have_a_transparent_border_and_cut_corners() {
    let pixels = placeholder_pixels([200, 40, 40]);
    let alpha = |x: u32, y: u32| pixels[((y * ICON_SIZE + x) * 4 + 3) as usize];

    assert_eq!(pixels.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
    assert_eq!(alpha(0, 0), 0);
    assert_eq!(alpha(1, 8), 0, "az átlátszó keret az outline helye");
    assert_eq!(alpha(2, 2), 0, "levágott sarok");
    assert_eq!(alpha(8, 8), 255);
    assert_eq!(
        &pixels[((8 * ICON_SIZE + 8) * 4) as usize..][..3],
        &[200, 40, 40]
    );
}
