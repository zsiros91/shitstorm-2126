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
