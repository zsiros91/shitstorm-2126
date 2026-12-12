use super::{
    Battery, Collider, TURRET_AMMO_CALIBER, TURRET_AMMO_MAX, TURRET_RANGE, TURRET_ROUNDS_PER_BOX,
    Turret, TurretBarKind, TurretState, closest_target, rotate_angle_towards,
    shortest_angle_difference, turret_position_next_to_player, turret_position_valid,
    update_turret_bars, update_turrets,
};
use crate::items::AmmoCaliber;
use crate::weapon::WeaponKind;
use bevy::prelude::{App, Color, IntoScheduleConfigs, Update, Vec2, World};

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
fn a_new_turret_has_a_fixed_g36_and_a_full_ammo_pool() {
    let turret = Turret::basic();

    assert_eq!(turret.weapon.kind, WeaponKind::RifleAutoG36);
    assert_eq!(turret.damage(), 22.0);
    assert_eq!(turret.range, TURRET_RANGE);
    assert_eq!(TURRET_AMMO_CALIBER, AmmoCaliber::Rifle556);
    assert_eq!(TURRET_ROUNDS_PER_BOX, 30);
    assert_eq!(TURRET_AMMO_MAX, 8 * TURRET_ROUNDS_PER_BOX);
    assert_eq!(TurretState::basic().ammo, TURRET_AMMO_MAX);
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

#[test]
fn turret_bars_use_red_gold_and_green() {
    assert_eq!(TurretBarKind::Health.color(), Color::srgb(0.88, 0.22, 0.16));
    assert_eq!(TurretBarKind::Ammo.color(), Color::srgb(0.76, 0.58, 0.18));
    assert_eq!(
        TurretBarKind::Battery.color(),
        Color::srgb(0.32, 0.84, 0.34)
    );
}
