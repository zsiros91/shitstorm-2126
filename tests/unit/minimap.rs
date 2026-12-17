use super::*;
use bevy_ecs_ldtk::ldtk::LdtkJson;

fn pixel(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let index = ((y * width + x) * 4) as usize;
    pixels[index..index + 4].try_into().unwrap()
}

fn test_layout(walls: Vec<WallCell>) -> MapLayout {
    MapLayout {
        half: Vec2::splat(64.0),
        grid_size: 16.0,
        player_spawns: [Vec2::new(-8.0, -48.0), Vec2::new(8.0, -48.0)],
        weapon_spots: Vec::new(),
        walls,
        wall_faces: Vec::new(),
        wall_tops: Vec::new(),
        tileset_path: None,
    }
}

#[test]
fn minimap_projection_maps_square_arena_edges_and_center() {
    let map = MinimapTransform::new(Vec2::splat(768.0), 160, 160);

    assert_eq!(
        map.world_to_pixel(Vec2::new(-768.0, 768.0)),
        IVec2::new(0, 0)
    );
    assert_eq!(map.world_to_pixel(Vec2::ZERO), IVec2::new(80, 80));
    assert_eq!(
        map.world_to_pixel(Vec2::new(768.0, -768.0)),
        IVec2::new(159, 159)
    );
    assert_eq!(
        map.world_to_pixel(Vec2::new(-10_000.0, 10_000.0)),
        IVec2::new(0, 0)
    );
    assert_eq!(
        map.world_to_pixel(Vec2::new(10_000.0, -10_000.0)),
        IVec2::new(159, 159)
    );
}

#[test]
fn minimap_projection_letterboxes_non_square_arenas() {
    let map = MinimapTransform::new(Vec2::new(512.0, 384.0), 160, 160);

    assert_eq!(map.world_to_pixel(Vec2::ZERO), IVec2::new(80, 80));
    assert_eq!(
        map.world_to_pixel(Vec2::new(-512.0, 384.0)),
        IVec2::new(0, 20)
    );
    assert_eq!(
        map.world_to_pixel(Vec2::new(512.0, -384.0)),
        IVec2::new(159, 139)
    );
    assert_eq!(map.arena_pixel_rect(), (0, 20, 160, 140));
}

#[test]
fn minimap_base_renders_floor_and_wall_cells() {
    let layout = test_layout(vec![WallCell {
        center: Vec2::new(-56.0, 56.0),
    }]);
    let pixels = render_base(&layout, 160, 160);

    assert_eq!(pixel(&pixels, 160, 0, 0), WALL_COLOR);
    assert_eq!(pixel(&pixels, 160, 100, 100), FLOOR_COLOR);
}

#[test]
fn minimap_markers_stamp_over_the_copied_base() {
    let layout = test_layout(vec![WallCell {
        center: Vec2::new(-56.0, 56.0),
    }]);
    let base = render_base(&layout, 160, 160);
    let mut frame = base.clone();

    stamp_centered(
        &mut frame,
        160,
        160,
        IVec2::new(80, 80),
        3,
        LOCAL_PLAYER_COLOR,
    );

    assert_eq!(pixel(&frame, 160, 80, 80), LOCAL_PLAYER_COLOR);
    assert_eq!(pixel(&frame, 160, 0, 0), WALL_COLOR);
    assert!(!base.as_chunks::<4>().0.contains(&LOCAL_PLAYER_COLOR));

    let mut pixels = vec![0; 160 * 160 * 4];
    stamp_centered(
        &mut pixels,
        160,
        160,
        IVec2::new(5, 5),
        3,
        LOCAL_PLAYER_COLOR,
    );
    assert_eq!(pixel(&pixels, 160, 5, 5), LOCAL_PLAYER_COLOR);
}

#[test]
fn shipped_map_walls_are_available_to_the_minimap() {
    let text = include_str!("../../assets/ldtk/survival_level_1.ldtk");
    let json: LdtkJson = serde_json::from_str(text).expect("shipped map should parse");
    let map = MapLayout::from_json(&json);

    assert!(map.walls.len() > 500);
    let base = render_base(&map, 160, 160);
    assert!(base.as_chunks::<4>().0.contains(&WALL_COLOR));
}

#[test]
fn hud_blocks_covers_the_minimap_and_relocated_fps() {
    let size = Vec2::new(1280.0, 720.0);

    assert!(crate::ui::hud_blocks(Vec2::new(1260.0, 20.0), size));
    assert!(crate::ui::hud_blocks(Vec2::new(1050.0, 20.0), size));
    assert!(!crate::ui::hud_blocks(Vec2::new(640.0, 360.0), size));
}
