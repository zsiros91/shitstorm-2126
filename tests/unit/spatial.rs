use super::*;

fn world_entities(count: usize) -> Vec<Entity> {
    let mut world = World::new();
    (0..count).map(|_| world.spawn_empty().id()).collect()
}

#[test]
fn circle_queries_only_return_nearby_entries() {
    let ids = world_entities(2);
    let mut grid = SpatialGrid::default();
    grid.insert(Some(ids[0]), Vec2::new(10.0, 10.0), Collider::circle(4.0));
    grid.insert(Some(ids[1]), Vec2::new(900.0, 900.0), Collider::circle(4.0));

    let mut found = Vec::new();
    grid.for_circle_candidates(Vec2::ZERO, 20.0, |entry| found.push(entry.entity));

    assert_eq!(found, vec![Some(ids[0])]);
}

#[test]
fn large_colliders_are_found_from_a_neighbouring_cell() {
    let ids = world_entities(1);
    let mut grid = SpatialGrid::default();
    grid.insert(
        Some(ids[0]),
        Vec2::new(70.0, 0.0),
        Collider::aabb(Vec2::splat(30.0)),
    );

    let mut found = 0;
    grid.for_circle_candidates(Vec2::new(50.0, 0.0), 2.0, |_| found += 1);

    assert_eq!(found, 1);
}

#[test]
fn segment_search_stops_at_the_first_accepted_entry() {
    let ids = world_entities(3);
    let mut grid = SpatialGrid::default();
    for (index, id) in ids.iter().enumerate() {
        grid.insert(
            Some(*id),
            Vec2::new(index as f32 * 5.0, 0.0),
            Collider::circle(1.0),
        );
    }

    let mut visited = 0;
    let hit = grid.any_segment_candidate(Vec2::new(-10.0, 0.0), Vec2::new(20.0, 0.0), 0.0, |_| {
        visited += 1;
        true
    });

    assert!(hit);
    assert_eq!(visited, 1);
}

#[test]
fn cleared_grids_return_nothing() {
    let ids = world_entities(1);
    let mut grid = SpatialGrid::default();
    grid.insert(Some(ids[0]), Vec2::ZERO, Collider::circle(1.0));
    grid.clear();

    let mut found = 0;
    grid.for_circle_candidates(Vec2::ZERO, 50.0, |_| found += 1);

    assert_eq!(found, 0);
}
