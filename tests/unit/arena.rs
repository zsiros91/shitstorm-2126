use std::collections::HashSet;

use bevy::prelude::*;
use bevy_ecs_ldtk::ldtk::{EntityInstance, LdtkJson};

use super::map::{
    MapLayout, cell_center, entity_center, pair_player_spawns, resolve_asset_path, tile_center,
};
use super::{Z_DECAL, screen_cell, wall_tile_sort_y, y_sort};

#[test]
fn lower_world_y_sorts_in_front() {
    assert!(y_sort(-10.0) > y_sort(10.0));
}

#[test]
fn actors_sort_above_the_ground_and_decals() {
    assert!(y_sort(0.0) > Z_DECAL);
    assert!(y_sort(-384.0) > Z_DECAL);
}

#[test]
fn ldtk_cells_convert_to_top_left_world_coordinates() {
    let half = Vec2::new(512.0, 384.0);
    assert_eq!(
        cell_center(0, 0, 16.0, 0, 0, half),
        Vec2::new(-504.0, 376.0)
    );
    assert_eq!(
        cell_center(63, 47, 16.0, 0, 0, half),
        Vec2::new(504.0, -376.0)
    );
}

#[test]
fn wall_tops_apply_their_layer_vertical_offset() {
    let half = Vec2::splat(128.0);
    assert_eq!(
        tile_center(IVec2::new(32, 16), 0, -16, 16.0, half),
        Vec2::new(-88.0, 120.0)
    );
}

#[test]
fn entity_positions_match_the_plugin_pivot_conversion() {
    let entity = EntityInstance {
        px: IVec2::new(40, 50),
        width: 30,
        height: 50,
        pivot: Vec2::new(1.0, 1.0),
        ..default()
    };
    assert_eq!(
        entity_center(&entity, 100, Vec2::ZERO),
        Vec2::new(25.0, 75.0)
    );
}

#[test]
fn player_spawns_pair_left_to_right() {
    let half = Vec2::new(512.0, 384.0);
    let spawns = pair_player_spawns(vec![Vec2::new(100.0, 0.0), Vec2::new(-100.0, 10.0)], half);
    assert_eq!(spawns, [Vec2::new(-100.0, 10.0), Vec2::new(100.0, 0.0)]);
}

#[test]
fn a_single_player_spawn_gets_a_mirrored_partner() {
    let half = Vec2::new(512.0, 384.0);
    let spawns = pair_player_spawns(vec![Vec2::new(-64.0, 20.0)], half);
    assert_eq!(spawns[0], Vec2::new(-64.0, 20.0));
    assert_eq!(spawns[1], Vec2::new(64.0, 20.0));
}

#[test]
fn missing_player_spawns_fall_back_inside_the_map() {
    let map = MapLayout::fallback();
    assert!(
        map.player_spawns
            .iter()
            .all(|spawn| spawn.x.abs() <= map.half.x && spawn.y.abs() <= map.half.y)
    );
    assert_ne!(map.player_spawns[0], map.player_spawns[1]);
}

#[test]
fn tileset_paths_resolve_relative_to_the_map() {
    assert_eq!(
        resolve_asset_path("ldtk/survival_level_1.ldtk", "TopDown_by_deepnight.png"),
        "ldtk/TopDown_by_deepnight.png"
    );
    assert_eq!(
        resolve_asset_path("ldtk/maps/a.ldtk", "../tiles/x.png"),
        "ldtk/tiles/x.png"
    );
}

#[test]
fn the_shipped_map_parses() {
    let text = include_str!("../../assets/ldtk/survival_level_1.ldtk");
    let json: LdtkJson = serde_json::from_str(text).expect("shipped LDtk map should parse");
    let map = MapLayout::from_json(&json);
    assert!(map.half.x > 0.0 && map.half.y > 0.0);
    assert!(map.grid_size > 0.0);
    assert_eq!(
        map.tileset_path.as_deref(),
        Some("ldtk/TopDown_by_deepnight.png")
    );
    assert!(
        !map.walls.is_empty(),
        "Collisions IntGrid should define walls"
    );
    assert!(
        !map.wall_faces.is_empty(),
        "Collisions auto tiles should be rendered"
    );
    assert!(
        !map.wall_tops.is_empty(),
        "Wall_tops auto tiles should be rendered"
    );
    for tile in map.wall_faces.iter().chain(map.wall_tops.iter()) {
        assert!(tile.alpha > 0.0 && tile.alpha <= 1.0);
        assert!(tile.src.x >= 0 && tile.src.y >= 0);
        assert_eq!(tile.src.x as f32 % map.grid_size, 0.0);
        assert_eq!(tile.src.y as f32 % map.grid_size, 0.0);
    }
}

#[test]
fn wall_tops_sort_above_the_collision_tiles_they_overlap() {
    let text = include_str!("../../assets/ldtk/survival_level_1.ldtk");
    let json: LdtkJson = serde_json::from_str(text).expect("shipped LDtk map should parse");
    let map = MapLayout::from_json(&json);
    let last_face_stack = map
        .wall_faces
        .iter()
        .map(|tile| tile.stack)
        .max()
        .expect("shipped map should have wall faces");
    assert!(
        map.wall_tops
            .iter()
            .all(|tile| tile.stack > last_face_stack),
        "Wall_tops must draw above Collisions tiles on the same cell"
    );
}

#[test]
fn every_wall_top_cell_has_collision_tiles() {
    let text = include_str!("../../assets/ldtk/survival_level_1.ldtk");
    let json: LdtkJson = serde_json::from_str(text).expect("shipped LDtk map should parse");
    let map = MapLayout::from_json(&json);
    let top_cells: HashSet<IVec2> = map
        .wall_tops
        .iter()
        .map(|tile| screen_cell(tile.center))
        .collect();
    assert!(!top_cells.is_empty());
    for cell in &top_cells {
        assert!(
            map.wall_faces
                .iter()
                .any(|tile| screen_cell(tile.center) == *cell),
            "wall top cell {cell:?} has no Collisions tile"
        );
    }
}

#[test]
fn wall_tops_occlude_a_player_pressed_against_the_north_side() {
    let grid = 16.0;
    let wall_bottom = -160.0;
    let top_z = wall_tile_sort_y(wall_bottom + grid * 1.5, grid, true);
    let foot_offset = crate::player::PLAYER_FOOT_OFFSET;
    let foot_radius = crate::player::PLAYER_FOOT_RADIUS;
    let player_half_height = crate::player::PLAYER_SIZE.y * 0.5;
    let actor_z = |foot_y: f32| y_sort(foot_y - foot_offset.y - player_half_height);
    let behind_z = actor_z(wall_bottom + grid + foot_radius);
    let in_front_z = actor_z(wall_bottom - foot_radius);
    assert!(
        top_z > behind_z,
        "wall top must sort above a player pressed against its north side"
    );
    assert!(
        top_z < in_front_z,
        "wall top must stay behind a player pressed against its south side"
    );
}
