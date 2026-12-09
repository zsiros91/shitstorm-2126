use super::{
    Enemy, EnemyAnimationState, EnemyKind, EnemyPath, EnemySight, NavMesh,
    effective_attack_distance, floating_monster_atlas_index, monster_atlas_index, path_direction,
};
use crate::collision::Collider;
use crate::combat::Hurtbox;
use bevy::prelude::{Vec2, default};

#[test]
fn sight_is_only_rechecked_when_the_cached_answer_is_stale() {
    let mut sight = EnemySight {
        visible: false,
        timer: 0.0,
    };
    let checks = std::cell::Cell::new(0);
    let look = |sight: &mut EnemySight, dt: f32| {
        sight.refresh(dt, || {
            checks.set(checks.get() + 1);
            true
        })
    };

    assert!(look(&mut sight, 0.016), "the first look is always checked");
    assert!(look(&mut sight, 0.016));
    assert!(look(&mut sight, 0.016));
    assert_eq!(checks.get(), 1, "fresh answers are reused");

    assert!(look(&mut sight, 0.2));
    assert_eq!(checks.get(), 2);
}

#[test]
fn enemy_knockback_accumulates_and_is_capped() {
    let mut enemy = Enemy {
        kind: EnemyKind::MonsterSoldier,
        speed: 0.0,
        damage: 0.0,
        muzzle_offset: 0.0,
        attack_range: 0.0,
        attack_interval: 0.0,
        attack_cooldown: 0.0,
        ranged: false,
        bullet_speed: 0.0,
        knockback_velocity: Vec2::ZERO,
    };

    enemy.apply_knockback(Vec2::new(300.0, 0.0));
    enemy.apply_knockback(Vec2::new(300.0, 0.0));

    assert_eq!(enemy.knockback_velocity.length(), 420.0);
    assert!(enemy.knockback_velocity.x > 0.0);
}

#[test]
fn monster_animation_frames_use_idle_walk_and_attack_rows() {
    assert_eq!(monster_atlas_index(EnemyAnimationState::Idle, 0.0), 0);
    assert_eq!(monster_atlas_index(EnemyAnimationState::Idle, 0.45), 1);
    assert_eq!(monster_atlas_index(EnemyAnimationState::Walking, 0.0), 14);
    assert_eq!(monster_atlas_index(EnemyAnimationState::Walking, 0.37), 17);
    assert_eq!(monster_atlas_index(EnemyAnimationState::Attacking, 0.0), 18);
    assert_eq!(monster_atlas_index(EnemyAnimationState::Attacking, 1.0), 27);
}

#[test]
fn floating_monster_animation_uses_idle_and_floating_rows() {
    assert_eq!(floating_monster_atlas_index(false, 0), 0);
    assert_eq!(floating_monster_atlas_index(false, 1), 1);
    for frame in 0..6 {
        assert_eq!(floating_monster_atlas_index(true, frame), frame + 6);
    }
}

#[test]
fn monster_soldier_melee_reach_only_extends_slightly_past_contact() {
    let hurtbox = Hurtbox(Collider::aabb(Vec2::new(5.0, 9.0)));
    assert_eq!(effective_attack_distance(2.0, 9.0, &hurtbox, Vec2::X), 16.0);
    assert_eq!(effective_attack_distance(2.0, 9.0, &hurtbox, Vec2::Y), 20.0);
}

#[test]
fn navmesh_routes_around_obstacles() {
    let navmesh = NavMesh::from_edge_and_obstacles(
        vec![
            Vec2::new(-100.0, -100.0),
            Vec2::new(100.0, -100.0),
            Vec2::new(100.0, 100.0),
            Vec2::new(-100.0, 100.0),
        ],
        vec![vec![
            Vec2::new(-10.0, -40.0),
            Vec2::new(10.0, -40.0),
            Vec2::new(10.0, 40.0),
            Vec2::new(-10.0, 40.0),
        ]],
    );

    let route = navmesh
        .transformed_path(
            Vec2::new(-80.0, 0.0).extend(0.0),
            Vec2::new(80.0, 0.0).extend(0.0),
        )
        .expect("a path should exist around the obstacle");

    assert!(
        route
            .path
            .iter()
            .any(|point| point.y.abs() >= 40.0 - f32::EPSILON)
    );
}

#[test]
fn path_direction_advances_to_the_next_waypoint() {
    let mut path = EnemyPath {
        waypoints: vec![Vec2::ZERO, Vec2::new(20.0, 0.0), Vec2::new(20.0, 20.0)],
        next_waypoint: 1,
        ..default()
    };

    assert_eq!(
        path_direction(&mut path, Vec2::new(20.0, 0.0)),
        Some(Vec2::Y)
    );
    assert_eq!(path.next_waypoint, 2);
}
