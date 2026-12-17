use std::collections::HashSet;

use bevy::prelude::*;
use bevy_ecs_ldtk::prelude::{
    IntGridRendering, LdtkPlugin, LdtkProject, LdtkSettings, LdtkWorldBundle, LevelBackground,
    LevelSelection, SpawnExclusions,
};
use vleue_navigator::prelude::{
    NavMeshSettings, NavMeshUpdateMode, PrimitiveObstacle, Triangulation,
};

use crate::collision::{Collider, StaticCollider};
use crate::states::GameState;

mod map;
pub(crate) use map::{MapLayout, WallCell};

const Y_SORT_ANCHOR: f32 = 384.0;

/// Runtime decals (blood, scorch marks) sit above both ground tilemap layers.
pub const Z_DECAL: f32 = 1.5;
pub const Z_DARK: f32 = 100.0;
pub const Z_BRIGHT: f32 = 150.0;
pub const ACTOR_SORT_OFFSET: f32 = 18.0;

/// Actors and props sort slightly by y so southern things draw on top.
pub fn y_sort(y: f32) -> f32 {
    2.0 + (Y_SORT_ANCHOR - y) * 0.0005
}

fn screen_cell(center: Vec2) -> IVec2 {
    IVec2::new(center.x.round() as i32, center.y.round() as i32)
}

fn wall_tile_sort_y(center_y: f32, grid: f32, top_assembly: bool) -> f32 {
    let anchor = if top_assembly { grid * 1.5 } else { grid * 0.5 };
    y_sort(center_y - anchor)
}

#[derive(Component)]
pub struct NavigationObstacle;

#[derive(Resource)]
pub struct Arena {
    pub half: Vec2,
}

impl Default for Arena {
    fn default() -> Self {
        Self {
            half: MapLayout::default().half,
        }
    }
}

pub struct ArenaPlugin;

impl Plugin for ArenaPlugin {
    fn build(&self, app: &mut App) {
        let map = MapLayout::load(&crate::asset_path());
        app.insert_resource(Arena { half: map.half })
            .insert_resource(map)
            .insert_resource(LevelSelection::index(0))
            .add_plugins(LdtkPlugin)
            .insert_resource(LdtkSettings {
                level_background: LevelBackground::Nonexistent,
                int_grid_rendering: IntGridRendering::Colorful,
                exclusions: SpawnExclusions {
                    layer_identifiers: vec![
                        "Collisions".to_string(),
                        "Wall_tops".to_string(),
                        "Entities".to_string(),
                    ],
                },
                ..default()
            })
            .add_systems(
                OnEnter(GameState::Playing),
                (spawn_ldtk_world, spawn_arena, spawn_wall_tiles),
            );
    }
}

pub fn random_edge_point(arena: &Arena, margin: f32) -> Vec2 {
    let half = arena.half - Vec2::splat(margin);
    match fastrand::u32(0..4) {
        0 => Vec2::new(fastrand::f32() * half.x * 2.0 - half.x, half.y),
        1 => Vec2::new(fastrand::f32() * half.x * 2.0 - half.x, -half.y),
        2 => Vec2::new(-half.x, fastrand::f32() * half.y * 2.0 - half.y),
        _ => Vec2::new(half.x, fastrand::f32() * half.y * 2.0 - half.y),
    }
}

fn navigation_obstacle(collider: Collider) -> PrimitiveObstacle {
    match collider {
        Collider::Circle { radius } => PrimitiveObstacle::Circle(Circle::new(radius)),
        Collider::Aabb { half } => {
            PrimitiveObstacle::Rectangle(Rectangle::new(half.x * 2.0, half.y * 2.0))
        }
    }
}

fn spawn_ldtk_world(mut commands: Commands, asset_server: Res<AssetServer>, map: Res<MapLayout>) {
    commands.spawn((
        LdtkWorldBundle {
            ldtk_handle: asset_server.load::<LdtkProject>(map::MAP_ASSET_PATH).into(),
            transform: Transform::from_xyz(-map.half.x, -map.half.y, 0.0),
            ..default()
        },
        DespawnOnExit(GameState::Playing),
    ));
}

fn spawn_arena(mut commands: Commands, map: Res<MapLayout>) {
    let map_edges = [
        Vec2::new(-map.half.x, -map.half.y),
        Vec2::new(map.half.x, -map.half.y),
        Vec2::new(map.half.x, map.half.y),
        Vec2::new(-map.half.x, map.half.y),
    ];
    commands.spawn((
        NavMeshSettings {
            fixed: Triangulation::from_outer_edges(&map_edges),
            agent_radius: 9.0,
            agent_radius_on_outer_edge: true,
            ..default()
        },
        NavMeshUpdateMode::Debounced(0.2),
        Transform::IDENTITY,
        DespawnOnExit(GameState::Playing),
    ));

    let wall_collider = Collider::aabb(Vec2::splat(map.grid_size * 0.5));
    for wall in &map.walls {
        commands.spawn((
            Transform::from_xyz(wall.center.x, wall.center.y, 0.0),
            StaticCollider::centered(wall_collider),
            navigation_obstacle(wall_collider),
            NavigationObstacle,
            DespawnOnExit(GameState::Playing),
        ));
    }
}

fn spawn_wall_tiles(mut commands: Commands, asset_server: Res<AssetServer>, map: Res<MapLayout>) {
    let Some(tileset_path) = &map.tileset_path else {
        return;
    };
    let image = asset_server.load::<Image>(tileset_path.clone());
    let grid = map.grid_size;
    let top_cells: HashSet<IVec2> = map
        .wall_tops
        .iter()
        .map(|tile| screen_cell(tile.center))
        .collect();
    for tile in map.wall_faces.iter().chain(map.wall_tops.iter()) {
        let top_assembly = top_cells.contains(&screen_cell(tile.center));
        commands.spawn((
            Sprite {
                image: image.clone(),
                rect: Some(Rect::new(
                    tile.src.x as f32,
                    tile.src.y as f32,
                    tile.src.x as f32 + grid,
                    tile.src.y as f32 + grid,
                )),
                custom_size: Some(Vec2::splat(grid)),
                flip_x: tile.flip_x,
                flip_y: tile.flip_y,
                color: Color::srgba(1.0, 1.0, 1.0, tile.alpha),
                ..default()
            },
            Transform::from_xyz(
                tile.center.x,
                tile.center.y,
                wall_tile_sort_y(tile.center.y, grid, top_assembly) + tile.stack as f32 * 0.000001,
            ),
            DespawnOnExit(GameState::Playing),
        ));
    }
    info!(
        "Spawned {} wall faces and {} wall tops",
        map.wall_faces.len(),
        map.wall_tops.len()
    );
}

#[cfg(test)]
#[path = "../tests/unit/arena.rs"]
mod tests;
