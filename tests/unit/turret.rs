use super::{
    Battery, Collider, ROUNDS_PER_AMMO, TURRET_RANGE, Turret, TurretInventory, battery_wants_item,
    closest_target, feed_battery, rotate_angle_towards, shortest_angle_difference, take_round,
    turret_position_next_to_player, turret_position_valid, update_turret_bars, update_turrets,
};
use crate::items::{ItemId, ItemStack};
use crate::weapon::{WeaponItem, WeaponKind};
use bevy::prelude::{App, IntoScheduleConfigs, Update, Vec2, World};

#[test]
fn turret_selects_the_closest_enemy_inside_its_range() {
    let mut world = World::new();
    let far = world.spawn_empty().id();
    let near = world.spawn_empty().id();
    let outside = world.spawn_empty().id();

    let target = closest_target(
        Vec2::ZERO,
        [
            (far, Vec2::new(80.0, 0.0)),
            (near, Vec2::new(20.0, 0.0)),
            (outside, Vec2::new(120.0, 0.0)),
        ]
        .into_iter(),
        100.0,
        |_| true,
    );

    assert_eq!(target, Some((near, Vec2::new(20.0, 0.0))));
}

#[test]
fn turret_is_placed_beside_the_player() {
    let player_position = Vec2::new(12.0, -8.0);
    let turret_position = turret_position_next_to_player(player_position, 0.0);

    assert!((turret_position.distance(player_position) - 36.0).abs() < 0.001);
    assert!((turret_position.x - player_position.x).abs() < 0.001);
    assert!((turret_position.y - player_position.y - 36.0).abs() < 0.001);
}

#[test]
fn turret_placement_rejects_bounds_and_overlapping_obstacles() {
    let arena_half = Vec2::splat(100.0);
    assert!(turret_position_valid(
        Vec2::ZERO,
        arena_half,
        std::iter::empty()
    ));
    assert!(!turret_position_valid(
        Vec2::new(90.0, 0.0),
        arena_half,
        std::iter::empty()
    ));
    assert!(!turret_position_valid(
        Vec2::ZERO,
        arena_half,
        [(Vec2::new(30.0, 0.0), Collider::circle(14.0))].into_iter()
    ));
    assert!(!turret_position_valid(
        Vec2::ZERO,
        arena_half,
        [(Vec2::ZERO, Collider::aabb(Vec2::splat(2.0)))].into_iter()
    ));
}

#[test]
fn turret_skips_targets_without_line_of_sight() {
    let mut world = World::new();
    let blocked = world.spawn_empty().id();
    let visible = world.spawn_empty().id();

    let target = closest_target(
        Vec2::ZERO,
        [
            (blocked, Vec2::new(10.0, 0.0)),
            (visible, Vec2::new(20.0, 0.0)),
        ]
        .into_iter(),
        100.0,
        |position| position.x > 10.0,
    );

    assert_eq!(target, Some((visible, Vec2::new(20.0, 0.0))));
}

#[test]
fn turret_system_queries_initialize_without_conflicts() {
    let mut app = App::new();
    app.add_systems(
        Update,
        (
            update_turrets.run_if(|| false),
            update_turret_bars.run_if(|| false),
        ),
    );

    app.update();
}

#[test]
fn the_turret_inherits_the_weapons_stats_but_keeps_its_own_range_limit() {
    let rifle = Turret::new(WeaponItem::full(WeaponKind::RifleAutoG36));
    assert_eq!(rifle.damage(), 22.0);
    assert_eq!(
        rifle.range, TURRET_RANGE,
        "a G36 1316-os hatótávját a turret levágja"
    );

    let shotgun = Turret::new(WeaponItem::full(WeaponKind::RifleAutoAa12));
    assert_eq!(shotgun.damage(), 4.5);
    assert_eq!(shotgun.range, 360.0, "a fegyver rövidebb hatótávja marad");
    assert_eq!(shotgun.weapon.pellet_count, 10);

    let mut turret = Turret::basic();
    turret.loaded = 7;
    turret.set_weapon(WeaponItem::full(WeaponKind::SmgKrissVector));
    assert_eq!(turret.weapon.kind, WeaponKind::SmgKrissVector);
    assert_eq!(
        turret.loaded(),
        7,
        "fegyvercsere nem dobja el a betöltött lövéseket"
    );
}

#[test]
fn a_new_turret_starts_with_a_g36_and_a_stack_of_ammo() {
    let inventory = TurretInventory::starting();

    assert_eq!(inventory.weapon.kind, WeaponKind::RifleAutoG36);
    assert_eq!(inventory.ammo_boxes(), 8);
    assert_eq!(Turret::basic().rounds(&inventory), 8 * ROUNDS_PER_AMMO);
}

#[test]
fn rounds_come_from_the_loaded_magazine_first_then_from_boxes_in_the_grid() {
    let mut turret = Turret::basic();
    let mut inventory = TurretInventory::starting();
    inventory.slots[0] = Some(ItemStack::new(ItemId::Ammo, 2));

    assert!(take_round(&mut turret, &mut inventory));
    assert_eq!(inventory.ammo_boxes(), 1, "az első lövés új dobozt nyit");
    assert_eq!(turret.loaded(), ROUNDS_PER_AMMO - 1);
    assert_eq!(turret.rounds(&inventory), 2 * ROUNDS_PER_AMMO - 1);

    for _ in 0..(2 * ROUNDS_PER_AMMO - 1) {
        assert!(take_round(&mut turret, &mut inventory));
    }
    assert_eq!(turret.rounds(&inventory), 0);
    assert!(
        !take_round(&mut turret, &mut inventory),
        "nincs több lőszer"
    );
}

#[test]
fn stored_batteries_are_used_only_when_they_fit_into_the_battery() {
    let mut inventory = TurretInventory::starting();
    inventory.slots[1] = Some(ItemStack::new(ItemId::Battery, 2));
    let mut battery = Battery::default();

    assert!(
        !battery_wants_item(&battery, &inventory),
        "a teli akku nem kér"
    );

    battery.charge = 80.0;
    assert!(!battery_wants_item(&battery, &inventory), "80 + 25 > 100");

    battery.charge = 75.0;
    assert!(battery_wants_item(&battery, &inventory));
    feed_battery(&mut battery, &mut inventory);
    assert_eq!(battery.charge, 100.0);
    assert_eq!(inventory.batteries(), 1);
}

#[test]
fn battery_recharge_is_capped_and_reports_its_fraction() {
    let mut battery = Battery {
        charge: 25.0,
        ..Battery::default()
    };
    assert_eq!(battery.fraction(), 0.25);

    battery.recharge(1_000.0);
    assert_eq!(battery.charge, battery.max);
}

#[test]
fn turret_head_turns_at_a_limited_rate_across_angle_wraparound() {
    let current = std::f32::consts::PI - 0.1;
    let target = -std::f32::consts::PI + 0.1;
    let next = rotate_angle_towards(current, target, 0.05);

    assert!((shortest_angle_difference(current, next).abs() - 0.05).abs() < 0.001);
    assert!((shortest_angle_difference(next, target).abs() - 0.15).abs() < 0.001);
}
