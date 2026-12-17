use bevy::prelude::*;
use bevy_ecs_ldtk::ldtk::{
    EntityInstance, FieldValue, LayerInstance, LdtkJson, TilesetDefinition, Type,
};

pub const MAP_ASSET_PATH: &str = "ldtk/survival_level_1.ldtk";

const FALLBACK_HALF: Vec2 = Vec2::new(512.0, 384.0);
const FALLBACK_GRID: f32 = 16.0;
const FALLBACK_PLAYER_Y_FROM_BOTTOM: f32 = 180.0;
const SPAWN_MARGIN: f32 = 24.0;

#[derive(Resource, Clone, Debug)]
pub struct MapLayout {
    pub half: Vec2,
    pub grid_size: f32,
    pub player_spawns: [Vec2; 2],
    pub weapon_spots: Vec<Vec2>,
    pub walls: Vec<WallCell>,
    pub wall_faces: Vec<TileSprite>,
    pub wall_tops: Vec<TileSprite>,
    pub tileset_path: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallCell {
    pub center: Vec2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileSprite {
    pub center: Vec2,
    pub src: IVec2,
    pub flip_x: bool,
    pub flip_y: bool,
    pub alpha: f32,
    pub stack: u32,
}

impl MapLayout {
    pub fn load(asset_root: &str) -> Self {
        let path = std::path::Path::new(asset_root).join(MAP_ASSET_PATH);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                error!(
                    "Failed to read LDtk map {}: {error}; using fallback arena",
                    path.display()
                );
                return Self::fallback();
            }
        };
        match serde_json::from_str::<LdtkJson>(&text) {
            Ok(json) => Self::from_json(&json),
            Err(error) => {
                error!(
                    "Failed to parse LDtk map {}: {error}; using fallback arena",
                    path.display()
                );
                Self::fallback()
            }
        }
    }

    pub(crate) fn from_json(json: &LdtkJson) -> Self {
        let Some(level) = first_level(json) else {
            warn!("LDtk map has no level with layer data; using fallback arena");
            return Self::fallback();
        };
        let Some(layers) = level.layer_instances.as_ref() else {
            warn!("LDtk level has no layer data; using fallback arena");
            return Self::fallback();
        };

        let half = Vec2::new(level.px_wid as f32 * 0.5, level.px_hei as f32 * 0.5);
        let level_height = level.px_hei;
        let grid_size = layers
            .iter()
            .map(|layer| layer.grid_size as f32)
            .find(|grid| *grid > 0.0)
            .unwrap_or_else(|| json.default_grid_size.max(1) as f32);

        let walls = walls_from_layers(layers, grid_size, half);
        let mut stack = 0;
        let (wall_faces, faces_tileset_path) = tiles_from_layer(
            layers,
            "Collisions",
            &json.defs.tilesets,
            grid_size,
            half,
            &mut stack,
        );
        let (wall_tops, tops_tileset_path) = tiles_from_layer(
            layers,
            "Wall_tops",
            &json.defs.tilesets,
            grid_size,
            half,
            &mut stack,
        );
        let tileset_path = tops_tileset_path.or(faces_tileset_path);

        let mut player_points = Vec::new();
        let mut weapon_spots = Vec::new();
        for layer in layers
            .iter()
            .filter(|layer| layer.layer_instance_type == Type::Entities)
        {
            for entity in &layer.entity_instances {
                let position = entity_center(entity, level_height, half);
                match entity.identifier.as_str() {
                    "Player" => player_points.push(position),
                    "Item" if entity_is_rifle(entity) => weapon_spots.push(position),
                    _ => {}
                }
            }
        }

        Self {
            half,
            grid_size,
            player_spawns: pair_player_spawns(player_points, half),
            weapon_spots: sanitize_weapon_spots(weapon_spots, half),
            walls,
            wall_faces,
            wall_tops,
            tileset_path,
        }
    }

    pub fn fallback() -> Self {
        let half = FALLBACK_HALF;
        let player_spawns = [
            Vec2::new(-16.0, -half.y + FALLBACK_PLAYER_Y_FROM_BOTTOM),
            Vec2::new(16.0, -half.y + FALLBACK_PLAYER_Y_FROM_BOTTOM),
        ];
        Self {
            half,
            grid_size: FALLBACK_GRID,
            player_spawns,
            weapon_spots: vec![
                Vec2::new(-half.x * 0.45, 0.0),
                Vec2::new(half.x * 0.45, 0.0),
            ],
            walls: Vec::new(),
            wall_faces: Vec::new(),
            wall_tops: Vec::new(),
            tileset_path: None,
        }
    }
}

impl Default for MapLayout {
    fn default() -> Self {
        Self::fallback()
    }
}

fn first_level(json: &LdtkJson) -> Option<&bevy_ecs_ldtk::ldtk::Level> {
    json.levels
        .iter()
        .chain(json.worlds.iter().flat_map(|world| world.levels.iter()))
        .find(|level| level.layer_instances.is_some())
}

fn walls_from_layers(layers: &[LayerInstance], grid: f32, half: Vec2) -> Vec<WallCell> {
    let collisions = walls_from_layer(layers, "Collisions", grid, half);
    if !collisions.is_empty() {
        return collisions;
    }
    // walls_from_layer(layers, "IntGrid", grid, half)
    collisions
}

fn walls_from_layer(
    layers: &[LayerInstance],
    identifier: &str,
    grid: f32,
    half: Vec2,
) -> Vec<WallCell> {
    let mut walls = Vec::new();
    for layer in layers.iter().filter(|layer| layer.identifier == identifier) {
        let cols = layer.c_wid.max(0) as usize;
        if cols == 0 {
            continue;
        }
        for (index, value) in layer.int_grid_csv.iter().enumerate() {
            if *value == 0 {
                continue;
            }
            let col = (index % cols) as i32;
            let row = (index / cols) as i32;
            walls.push(WallCell {
                center: cell_center(
                    col,
                    row,
                    grid,
                    layer.px_total_offset_x,
                    layer.px_total_offset_y,
                    half,
                ),
            });
        }
    }
    walls
}

fn tiles_from_layer(
    layers: &[LayerInstance],
    identifier: &str,
    tilesets: &[TilesetDefinition],
    default_grid: f32,
    half: Vec2,
    stack: &mut u32,
) -> (Vec<TileSprite>, Option<String>) {
    let mut tiles = Vec::new();
    let mut rel_path = None;
    for layer in layers.iter().filter(|layer| layer.identifier == identifier) {
        if rel_path.is_none() {
            rel_path = layer.tileset_rel_path.clone().or_else(|| {
                layer
                    .tileset_def_uid
                    .and_then(|uid| tilesets.iter().find(|tileset| tileset.uid == uid))
                    .and_then(|tileset| tileset.rel_path.clone())
            });
        }
        let grid = if layer.grid_size > 0 {
            layer.grid_size as f32
        } else {
            default_grid
        };
        for tile in layer.auto_layer_tiles.iter().chain(layer.grid_tiles.iter()) {
            if tile.a <= 0.0 {
                continue;
            }
            tiles.push(TileSprite {
                center: tile_center(
                    tile.px,
                    layer.px_total_offset_x,
                    layer.px_total_offset_y,
                    grid,
                    half,
                ),
                src: tile.src,
                flip_x: tile.f & 1 != 0,
                flip_y: tile.f & 2 != 0,
                alpha: tile.a,
                stack: *stack,
            });
            *stack += 1;
        }
    }
    let path = rel_path.map(|rel_path| resolve_asset_path(MAP_ASSET_PATH, &rel_path));
    (tiles, path)
}

fn entity_is_rifle(entity: &EntityInstance) -> bool {
    entity.field_instances.iter().any(|field| {
        field.identifier == "type"
            && matches!(&field.value, FieldValue::Enum(Some(value)) if value == "Rifle")
    })
}

pub(crate) fn pair_player_spawns(mut points: Vec<Vec2>, half: Vec2) -> [Vec2; 2] {
    points.sort_by(|a, b| a.x.total_cmp(&b.x));
    let fallback = |index: usize| {
        Vec2::new(
            if index == 0 { -16.0 } else { 16.0 },
            -half.y + FALLBACK_PLAYER_Y_FROM_BOTTOM,
        )
    };
    let mut spawns = [fallback(0), fallback(1)];
    match points.len() {
        0 => {}
        1 => {
            spawns[0] = points[0];
            spawns[1] = Vec2::new(-points[0].x, points[0].y);
            if spawns[1].distance(spawns[0]) < 8.0 {
                spawns[1].x += 32.0;
            }
        }
        _ => {
            if points.len() > 2 {
                warn!(
                    "LDtk map has {} Player entities; using the two left-most as spawns",
                    points.len()
                );
            }
            spawns[0] = points[0];
            spawns[1] = points[1];
        }
    }
    for spawn in &mut spawns {
        *spawn = clamp_inside(*spawn, half);
    }
    spawns
}

fn sanitize_weapon_spots(mut spots: Vec<Vec2>, half: Vec2) -> Vec<Vec2> {
    if spots.is_empty() {
        warn!("No Item entities with type=Rifle in the LDtk map; using fallback weapon spots");
        spots.push(Vec2::new(-half.x * 0.45, 0.0));
        spots.push(Vec2::new(half.x * 0.45, 0.0));
    }
    for spot in &mut spots {
        *spot = clamp_inside(*spot, half);
    }
    spots
}

fn clamp_inside(point: Vec2, half: Vec2) -> Vec2 {
    let limit = (half - Vec2::splat(SPAWN_MARGIN)).max(Vec2::ZERO);
    point.clamp(-limit, limit)
}

pub(crate) fn cell_center(
    col: i32,
    row: i32,
    grid: f32,
    offset_x: i32,
    offset_y: i32,
    half: Vec2,
) -> Vec2 {
    Vec2::new(
        col as f32 * grid + offset_x as f32 + grid * 0.5 - half.x,
        half.y - (row as f32 * grid + offset_y as f32 + grid * 0.5),
    )
}

pub(crate) fn tile_center(px: IVec2, offset_x: i32, offset_y: i32, grid: f32, half: Vec2) -> Vec2 {
    Vec2::new(
        px.x as f32 + offset_x as f32 + grid * 0.5 - half.x,
        half.y - (px.y as f32 + offset_y as f32 + grid * 0.5),
    )
}

pub(crate) fn entity_center(entity: &EntityInstance, level_height: i32, half: Vec2) -> Vec2 {
    Vec2::new(
        entity.px.x as f32 + entity.width as f32 * (0.5 - entity.pivot.x),
        (level_height - entity.px.y) as f32 + entity.height as f32 * (entity.pivot.y - 0.5),
    ) - half
}

pub(crate) fn resolve_asset_path(map_asset_path: &str, rel_path: &str) -> String {
    let parent = std::path::Path::new(map_asset_path)
        .parent()
        .unwrap_or_else(|| std::path::Path::new(""));
    let joined = parent.join(rel_path);
    let mut parts: Vec<String> = Vec::new();
    for component in joined.components() {
        match component {
            std::path::Component::Normal(part) => {
                parts.push(part.to_string_lossy().into_owned());
            }
            std::path::Component::ParentDir => {
                parts.pop();
            }
            _ => {}
        }
    }
    parts.join("/")
}
