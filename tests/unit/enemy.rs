use super::{
    Enemy, EnemyAnimationState, EnemyKind, EnemyPath, EnemySight, NavMesh,
    effective_attack_distance, enemy_sprite_size, floating_monster_atlas_index,
    monster_atlas_index, path_direction,
};
use crate::collision::Collider;
use crate::combat::Hurtbox;
use bevy::prelude::{Vec2, default};

fn test_enemy(kind: EnemyKind) -> Enemy {
    Enemy {
        kind,
        speed: 0.0,
        damage: 0.0,
        muzzle_offset: 0.0,
        attack_range: 0.0,
        attack_interval: 0.0,
        attack_cooldown: 0.0,
        ranged: false,
        bullet_speed: 0.0,
        knockback_velocity: Vec2::ZERO,
        stagger_timer: 0.0,
        stagger_cooldown: 0.0,
        hit_flinch: 0.0,
    }
}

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
    let mut soldier = test_enemy(EnemyKind::MonsterSoldier);
    let applied = soldier.apply_knockback(Vec2::new(300.0, 0.0));
    assert!((applied - 300.0).abs() < f32::EPSILON);
    assert!(soldier.stagger_timer > 0.0);
    assert!(soldier.stagger_cooldown > soldier.stagger_timer);

    soldier.apply_knockback(Vec2::new(300.0, 0.0));
    assert_eq!(soldier.knockback_velocity.length(), 500.0);
    assert!(soldier.knockback_velocity.x > 0.0);

    let mut floater = test_enemy(EnemyKind::FloatingMonster);
    let applied = floater.apply_knockback(Vec2::new(300.0, 0.0));
    assert!((applied - 300.0 / 0.9).abs() < 0.001);
}

#[test]
fn knockback_friction_stops_velocity_and_does_not_refresh_stagger() {
    let mut enemy = test_enemy(EnemyKind::MonsterSoldier);
    enemy.apply_knockback(Vec2::new(300.0, 0.0));
    enemy.tick_knockback(0.05);

    assert!((enemy.knockback_velocity.x - (300.0 - 1300.0 * 0.05)).abs() < 0.001);
    let remaining_stagger = enemy.stagger_timer;
    assert!(remaining_stagger > 0.0);

    enemy.apply_knockback(Vec2::new(300.0, 0.0));
    assert_eq!(
        enemy.stagger_timer, remaining_stagger,
        "a second hit during the immunity window must not extend the stagger"
    );

    enemy.tick_knockback(2.0);
    assert_eq!(enemy.knockback_velocity, Vec2::ZERO);
    assert_eq!(enemy.stagger_timer, 0.0);
    assert_eq!(enemy.stagger_cooldown, 0.0);

    enemy.apply_knockback(Vec2::new(100.0, 0.0));
    assert!(enemy.stagger_timer > 0.0);
}

#[test]
fn enemy_flinch_squashes_sprite_and_recovers() {
    assert_eq!(enemy_sprite_size(0.0), Vec2::splat(32.0));
    let hit_size = enemy_sprite_size(1.0);
    assert!(hit_size.x > 32.0);
    assert!(hit_size.y < 32.0);

    let mut enemy = test_enemy(EnemyKind::MonsterSoldier);
    enemy.apply_knockback(Vec2::new(300.0, 0.0));
    assert_eq!(enemy.hit_flinch, 1.0);
    enemy.tick_knockback(0.06);
    assert!(enemy.hit_flinch > 0.0);
    assert!(enemy.hit_flinch < 1.0);
    enemy.tick_knockback(1.0);
    assert_eq!(enemy.hit_flinch, 0.0);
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
