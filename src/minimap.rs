use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::arena::{MapLayout, WallCell};
use crate::combat::Dead;
use crate::enemy::EnemyVisual;
use crate::inventory::InventoryOpen;
use crate::player::{Player, PlayerOwner};
use crate::session::SessionState;
use crate::states::{GameSet, GameState, gameplay_active};
use crate::turret::TurretState;
use crate::ui::{HUD_MARGIN, HUD_MINIMAP_SIZE};
use crate::ui_theme::PANEL_BORDER;

const MINIMAP_BORDER: f32 = 2.0;
const MINIMAP_Z: i32 = 20;

const OUTSIDE_COLOR: [u8; 4] = [5, 8, 10, 255];
const FLOOR_COLOR: [u8; 4] = [17, 26, 29, 255];
const WALL_COLOR: [u8; 4] = [92, 108, 112, 255];
const LOCAL_PLAYER_COLOR: [u8; 4] = [255, 214, 107, 255];
const PARTNER_PLAYER_COLOR: [u8; 4] = [108, 211, 224, 255];
const DOWNED_PLAYER_COLOR: [u8; 4] = [112, 124, 132, 255];
const ENEMY_COLOR: [u8; 4] = [224, 74, 58, 255];
const TURRET_COLOR: [u8; 4] = [216, 166, 92, 255];

#[derive(Component)]
struct MinimapRoot;

#[derive(Resource)]
struct MinimapCanvas {
    image: Handle<Image>,
    width: u32,
    height: u32,
    base: Vec<u8>,
}

pub struct MinimapPlugin;

impl Plugin for MinimapPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::Playing), setup_minimap)
            .add_systems(OnExit(GameState::Playing), cleanup_minimap)
            .add_systems(
                Update,
                update_minimap.in_set(GameSet::Ui).run_if(gameplay_active),
            );
    }
}

fn setup_minimap(
    mut commands: Commands,
    layout: Res<MapLayout>,
    mut images: ResMut<Assets<Image>>,
) {
    let width = HUD_MINIMAP_SIZE as u32;
    let height = width;
    let base = render_base(&layout, width, height);
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        base.clone(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    let handle = images.add(image);

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(HUD_MARGIN),
                top: Val::Px(HUD_MARGIN),
                width: Val::Px(HUD_MINIMAP_SIZE),
                height: Val::Px(HUD_MINIMAP_SIZE),
                border: UiRect::all(Val::Px(MINIMAP_BORDER)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.02, 0.03, 0.04, 0.9)),
            BorderColor::all(PANEL_BORDER),
            ZIndex(MINIMAP_Z),
            MinimapRoot,
            DespawnOnExit(GameState::Playing),
        ))
        .with_children(|frame| {
            frame.spawn((
                ImageNode::new(handle.clone()),
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
            ));
        });

    commands.insert_resource(MinimapCanvas {
        image: handle,
        width,
        height,
        base,
    });
}

fn cleanup_minimap(mut commands: Commands) {
    commands.remove_resource::<MinimapCanvas>();
}

fn update_minimap(
    mut images: ResMut<Assets<Image>>,
    canvas: Option<Res<MinimapCanvas>>,
    layout: Res<MapLayout>,
    session: Res<SessionState>,
    inventory_open: Res<InventoryOpen>,
    players: Query<(&Transform, &PlayerOwner, Has<Dead>), With<Player>>,
    enemies: Query<&Transform, With<EnemyVisual>>,
    turrets: Query<&Transform, With<TurretState>>,
    mut roots: Query<&mut Visibility, With<MinimapRoot>>,
) {
    let visible = !inventory_open.0;
    for mut visibility in &mut roots {
        visibility.set_if_neq(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    if !visible {
        return;
    }

    let Some(canvas) = canvas else {
        return;
    };
    let Some(mut image) = images.get_mut(&canvas.image) else {
        return;
    };
    let Some(data) = image.data.as_mut() else {
        return;
    };
    if data.len() != canvas.base.len() {
        return;
    }
    data.copy_from_slice(&canvas.base);

    let map = MinimapTransform::new(layout.half, canvas.width, canvas.height);

    for transform in &turrets {
        let pixel = map.world_to_pixel(transform.translation.xy());
        stamp_centered(data, canvas.width, canvas.height, pixel, 2, TURRET_COLOR);
    }
    for transform in &enemies {
        let pixel = map.world_to_pixel(transform.translation.xy());
        stamp_centered(data, canvas.width, canvas.height, pixel, 2, ENEMY_COLOR);
    }

    let mut local = None;
    for (transform, owner, dead) in &players {
        let position = transform.translation.xy();
        if owner.0 == session.local_slot {
            local = Some((position, dead));
        } else {
            let (size, color) = player_marker(false, dead);
            let pixel = map.world_to_pixel(position);
            stamp_centered(data, canvas.width, canvas.height, pixel, size, color);
        }
    }
    if let Some((position, dead)) = local {
        let (size, color) = player_marker(true, dead);
        let pixel = map.world_to_pixel(position);
        stamp_centered(data, canvas.width, canvas.height, pixel, size, color);
    }
}

fn player_marker(local: bool, dead: bool) -> (u32, [u8; 4]) {
    if dead {
        (2, DOWNED_PLAYER_COLOR)
    } else if local {
        (3, LOCAL_PLAYER_COLOR)
    } else {
        (3, PARTNER_PLAYER_COLOR)
    }
}

#[derive(Clone, Copy, Debug)]
struct MinimapTransform {
    half: Vec2,
    width: u32,
    height: u32,
    scale: f32,
    offset: Vec2,
    draw_size: Vec2,
}

impl MinimapTransform {
    fn new(half: Vec2, width: u32, height: u32) -> Self {
        let world_size = (half * 2.0).max(Vec2::splat(1.0));
        let canvas = Vec2::new(width as f32, height as f32);
        let scale = (canvas.x / world_size.x).min(canvas.y / world_size.y);
        let draw_size = world_size * scale;
        let offset = (canvas - draw_size) * 0.5;
        Self {
            half,
            width,
            height,
            scale,
            offset,
            draw_size,
        }
    }

    fn world_to_pixel(&self, world: Vec2) -> IVec2 {
        let clamped = world.clamp(-self.half, self.half);
        let x = self.offset.x + (clamped.x + self.half.x) * self.scale;
        let y = self.offset.y + (self.half.y - clamped.y) * self.scale;
        let min_x = self.offset.x.floor() as i32;
        let min_y = self.offset.y.floor() as i32;
        let max_x = (self.offset.x + self.draw_size.x).ceil() as i32 - 1;
        let max_y = (self.offset.y + self.draw_size.y).ceil() as i32 - 1;
        IVec2::new(
            (x.floor() as i32).clamp(min_x, max_x.max(min_x)),
            (y.floor() as i32).clamp(min_y, max_y.max(min_y)),
        )
    }

    fn arena_pixel_rect(&self) -> (i32, i32, i32, i32) {
        let x0 = self.offset.x.floor() as i32;
        let y0 = self.offset.y.floor() as i32;
        let x1 = (self.offset.x + self.draw_size.x).ceil() as i32;
        let y1 = (self.offset.y + self.draw_size.y).ceil() as i32;
        (
            x0.clamp(0, self.width as i32),
            y0.clamp(0, self.height as i32),
            x1.clamp(0, self.width as i32),
            y1.clamp(0, self.height as i32),
        )
    }

    fn world_rect_to_pixels(&self, world_min: Vec2, world_max: Vec2) -> (i32, i32, i32, i32) {
        let x0 = (self.offset.x + (world_min.x + self.half.x) * self.scale).floor() as i32;
        let y0 = (self.offset.y + (self.half.y - world_max.y) * self.scale).floor() as i32;
        let x1 = (self.offset.x + (world_max.x + self.half.x) * self.scale).ceil() as i32;
        let y1 = (self.offset.y + (self.half.y - world_min.y) * self.scale).ceil() as i32;
        (
            x0.clamp(0, self.width as i32),
            y0.clamp(0, self.height as i32),
            x1.clamp(0, self.width as i32),
            y1.clamp(0, self.height as i32),
        )
    }
}

fn render_base(layout: &MapLayout, width: u32, height: u32) -> Vec<u8> {
    let mut pixels = vec![0; (width as usize) * (height as usize) * 4];
    fill_rect(
        &mut pixels,
        width,
        height,
        0,
        0,
        width as i32,
        height as i32,
        OUTSIDE_COLOR,
    );

    let map = MinimapTransform::new(layout.half, width, height);
    let (x0, y0, x1, y1) = map.arena_pixel_rect();
    fill_rect(&mut pixels, width, height, x0, y0, x1, y1, FLOOR_COLOR);

    let half_cell = Vec2::splat(layout.grid_size * 0.5);
    for wall in &layout.walls {
        let WallCell { center } = *wall;
        let (wx0, wy0, wx1, wy1) = map.world_rect_to_pixels(center - half_cell, center + half_cell);
        fill_rect(&mut pixels, width, height, wx0, wy0, wx1, wy1, WALL_COLOR);
    }
    pixels
}

fn stamp_centered(
    pixels: &mut [u8],
    width: u32,
    height: u32,
    center: IVec2,
    size: u32,
    color: [u8; 4],
) {
    let half = size as i32 / 2;
    let x0 = center.x - half;
    let y0 = center.y - half;
    fill_rect(
        pixels,
        width,
        height,
        x0,
        y0,
        x0 + size as i32,
        y0 + size as i32,
        color,
    );
}

fn fill_rect(
    pixels: &mut [u8],
    width: u32,
    height: u32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    color: [u8; 4],
) {
    let x0 = x0.clamp(0, width as i32);
    let y0 = y0.clamp(0, height as i32);
    let x1 = x1.clamp(0, width as i32);
    let y1 = y1.clamp(0, height as i32);
    for y in y0..y1 {
        for x in x0..x1 {
            let index = ((y as u32 * width + x as u32) * 4) as usize;
            if index + 4 <= pixels.len() {
                pixels[index..index + 4].copy_from_slice(&color);
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/minimap.rs"]
mod tests;
