use super::*;

#[test]
fn bullet_collision_queries_initialize_with_turret_targets() {
    let mut app = App::new();
    app.add_systems(
        Update,
        (
            bullet_collision.run_if(|| false),
            move_bullets.run_if(|| false),
        ),
    );
    app.update();
}

#[test]
fn player_projectile_can_intercept_a_blast() {
    assert!(
        blast_projectile_toi(
            Vec2::new(-20.0, 0.0),
            Vec2::new(20.0, 0.0),
            Vec2::ZERO,
            7.0,
            2.0,
        )
        .is_some()
    );
    assert!(
        blast_projectile_toi(
            Vec2::new(-20.0, 12.0),
            Vec2::new(20.0, 12.0),
            Vec2::ZERO,
            7.0,
            2.0,
        )
        .is_none()
    );
}

#[test]
fn blast_explosion_radius_accounts_for_turret_collider() {
    assert!(blast_overlaps_turret(
        Vec2::ZERO,
        Vec2::new(48.0, 0.0),
        17.0
    ));
    assert!(!blast_overlaps_turret(
        Vec2::ZERO,
        Vec2::new(50.0, 0.0),
        17.0
    ));
}

#[test]
fn projectile_does_not_hit_target_behind_obstacle() {
    assert!(!target_precedes_obstacle(0.8, Some(0.3)));
    assert!(target_precedes_obstacle(0.2, Some(0.3)));
    assert!(target_precedes_obstacle(0.2, None));
    assert!(!target_precedes_obstacle(0.3, Some(0.3)));
}

#[test]
fn penetrating_bullet_hits_configured_additional_targets_with_damage_falloff() {
    let mut world = World::new();
    let first = world.spawn_empty().id();
    let second = world.spawn_empty().id();
    let third = world.spawn_empty().id();
    let mut penetration = BulletPenetration::new(2);

    assert!(penetration.continue_after_hit(first));
    assert!(penetration.has_hit(first));
    assert!((penetration.damage_scale() - 0.7).abs() < f32::EPSILON);
    assert!(!penetration.continue_after_hit(first));
    assert!(penetration.continue_after_hit(second));
    assert!((penetration.damage_scale() - 0.49).abs() < f32::EPSILON);
    assert!(!penetration.continue_after_hit(third));
}

#[test]
fn penetration_damage_falloff_scales_knockback_impulse() {
    let full = scaled_knockback_impulse(Vec2::new(3.0, 4.0), 300.0, 1.0);
    assert!((full.length() - 300.0).abs() < 0.001);
    let reduced = scaled_knockback_impulse(Vec2::new(3.0, 4.0), 300.0, 0.49);
    assert!((reduced.length() - 147.0).abs() < 0.001);
    assert!(reduced.x > 0.0 && reduced.y > 0.0);
}

#[test]
fn spatial_grid_finds_colliders_across_cell_boundaries_only_near_the_segment() {
    let mut grid = SpatialGrid::default();
    grid.insert(None, Vec2::new(67.0, 0.0), Collider::circle(5.0));
    grid.insert(None, Vec2::new(200.0, 0.0), Collider::circle(5.0));

    let mut candidates = Vec::new();
    grid.for_segment_candidates(Vec2::new(58.0, 0.0), Vec2::new(63.0, 0.0), 1.0, |entry| {
        candidates.push(entry.position)
    });

    assert_eq!(candidates, vec![Vec2::new(67.0, 0.0)]);
}

#[test]
fn player_hurtbox_uses_torso_bounds_for_projectiles() {
    let hurtbox = Hurtbox(Collider::aabb(Vec2::new(5.0, 9.0)));
    assert!(
        segment_hurtbox_toi(
            Vec2::new(-20.0, 0.0),
            Vec2::new(20.0, 0.0),
            Vec2::ZERO,
            hurtbox,
            1.0,
        )
        .is_some()
    );
    assert!(
        segment_hurtbox_toi(
            Vec2::new(-20.0, 10.1),
            Vec2::new(20.0, 10.1),
            Vec2::ZERO,
            hurtbox,
            1.0,
        )
        .is_none()
    );
}
