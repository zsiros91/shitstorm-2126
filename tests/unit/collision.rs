use super::*;

fn circle_overlap(a: Vec2, ra: f32, b: Vec2, rb: f32) -> bool {
    let r = ra + rb;
    a.distance_squared(b) <= r * r
}

#[test]
fn circles_overlap() {
    assert!(circle_overlap(Vec2::ZERO, 10.0, Vec2::new(15.0, 0.0), 10.0));
    assert!(!circle_overlap(
        Vec2::ZERO,
        10.0,
        Vec2::new(21.0, 0.0),
        10.0
    ));
}

#[test]
fn segment_hits_report_first_contact() {
    let circle_t =
        segment_circle_toi(Vec2::new(-10.0, 0.0), Vec2::new(10.0, 0.0), Vec2::ZERO, 2.0).unwrap();
    assert!((circle_t - 0.4).abs() < 0.001);

    let box_t = segment_aabb_toi(
        Vec2::new(-10.0, 0.0),
        Vec2::new(10.0, 0.0),
        Vec2::ZERO,
        Vec2::splat(2.0),
    )
    .unwrap();
    assert!((box_t - 0.4).abs() < 0.001);
}

#[test]
fn expanded_aabb_catches_projectile_radius_grazes() {
    let start = Vec2::new(-10.0, 4.0);
    let end = Vec2::new(10.0, 4.0);
    let half = Vec2::splat(2.0);

    assert!(segment_aabb_toi(start, end, Vec2::ZERO, half).is_none());
    assert!(segment_aabb_toi(start, end, Vec2::ZERO, half + Vec2::splat(2.0)).is_some());
}

#[test]
fn circle_movement_cannot_tunnel_through_static_colliders() {
    for obstacle in [
        (Vec2::ZERO, Collider::circle(5.0)),
        (Vec2::ZERO, Collider::aabb(Vec2::new(1.0, 20.0))),
    ] {
        let end = move_circle_with_collisions(
            Vec2::new(-100.0, 0.0),
            Vec2::new(200.0, 0.0),
            9.0,
            &[obstacle],
        );
        assert!(end.x < 0.0);
        match obstacle.1 {
            Collider::Circle { radius } => {
                assert!(end.distance(obstacle.0) >= radius + 9.0 - 0.01);
            }
            Collider::Aabb { half } => {
                assert!(circle_aabb_pushout(end, 9.0, obstacle.0, half).is_none());
            }
        }
    }
}

#[test]
fn circle_at_obstacle_center_is_pushed_out() {
    let end = move_circle_with_collisions(
        Vec2::ZERO,
        Vec2::ZERO,
        9.0,
        &[(Vec2::ZERO, Collider::circle(5.0))],
    );
    assert!((end.length() - 14.0).abs() < 0.001);
}

#[test]
fn circle_is_pushed_out_of_aabb() {
    let push = circle_aabb_pushout(Vec2::new(18.0, 0.0), 10.0, Vec2::ZERO, Vec2::splat(20.0));
    assert!(push.is_some());
    assert!(push.unwrap().x > 0.0);
}

#[test]
fn circle_inside_aabb_gets_pushed_out() {
    let push = circle_aabb_pushout(Vec2::new(5.0, 0.0), 10.0, Vec2::ZERO, Vec2::splat(20.0));
    assert!(push.is_some());
    let pushed = Vec2::new(5.0, 0.0) + push.unwrap();
    assert!(pushed.x.abs() >= 20.0 + 10.0 - 0.01);
}

fn static_world(colliders: &[(Vec2, Collider)]) -> (App, Vec<Entity>) {
    let mut app = App::new();
    app.add_plugins(CollisionPlugin);
    let entities = colliders
        .iter()
        .map(|&(position, collider)| {
            app.world_mut()
                .spawn((
                    Transform::from_translation(position.extend(0.0)),
                    StaticCollider::centered(collider),
                ))
                .id()
        })
        .collect();
    app.update();
    (app, entities)
}

#[test]
fn static_grid_blocks_lines_and_finds_nearby_colliders() {
    let (app, _) = static_world(&[(Vec2::new(50.0, 0.0), Collider::aabb(Vec2::splat(10.0)))]);
    let colliders = app.world().resource::<StaticColliders>();

    assert!(colliders.line_blocked(Vec2::ZERO, Vec2::new(100.0, 0.0)));
    assert!(!colliders.line_blocked(Vec2::ZERO, Vec2::new(100.0, 40.0)));

    let mut nearby = Vec::new();
    colliders.collect_near(Vec2::new(45.0, 0.0), 10.0, &mut nearby);
    assert_eq!(nearby.len(), 1);
    colliders.collect_near(Vec2::new(900.0, 900.0), 10.0, &mut nearby);
    assert!(nearby.is_empty());
}

#[test]
fn a_collider_can_ignore_itself_when_checking_line_of_sight() {
    let (app, entities) = static_world(&[(Vec2::new(20.0, 0.0), Collider::circle(8.0))]);
    let colliders = app.world().resource::<StaticColliders>();

    assert!(colliders.line_blocked(Vec2::new(20.0, 0.0), Vec2::new(60.0, 0.0)));
    assert!(!colliders.line_blocked_ignoring(
        Vec2::new(20.0, 0.0),
        Vec2::new(60.0, 0.0),
        Some(entities[0])
    ));
}

#[test]
fn static_grid_follows_colliders_being_added_and_removed() {
    let (mut app, entities) = static_world(&[(Vec2::new(50.0, 0.0), Collider::circle(10.0))]);
    let mut nearby = Vec::new();

    app.world_mut().despawn(entities[0]);
    app.update();
    app.world()
        .resource::<StaticColliders>()
        .collect_near(Vec2::new(50.0, 0.0), 10.0, &mut nearby);
    assert!(nearby.is_empty());

    app.world_mut().spawn((
        Transform::from_xyz(50.0, 0.0, 0.0),
        StaticCollider::centered(Collider::circle(10.0)),
    ));
    app.update();
    app.world()
        .resource::<StaticColliders>()
        .collect_near(Vec2::new(50.0, 0.0), 10.0, &mut nearby);
    assert_eq!(nearby.len(), 1);
}

#[test]
fn static_collider_offset_shifts_its_grid_position() {
    let mut app = App::new();
    app.add_plugins(CollisionPlugin);
    app.world_mut().spawn((
        Transform::from_xyz(0.0, 20.0, 0.0),
        StaticCollider::at(Vec2::new(0.0, -20.0), Collider::circle(5.0)),
    ));
    app.update();

    let colliders = app.world().resource::<StaticColliders>();
    let mut nearby = Vec::new();
    colliders.collect_near(Vec2::ZERO, 10.0, &mut nearby);
    assert_eq!(nearby.len(), 1);
    assert_eq!(nearby[0].0, Vec2::ZERO);

    assert!(colliders.line_blocked(Vec2::new(-10.0, 0.0), Vec2::new(10.0, 0.0)));
    assert!(!colliders.line_blocked(Vec2::new(-10.0, 20.0), Vec2::new(10.0, 20.0)));
}
