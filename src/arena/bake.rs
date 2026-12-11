//! The static ground (tiles and decals) is baked into one texture instead of being
//! drawn as ~4700 individual sprites. The layout is deterministic, so the texture is
//! built once, as soon as the source images are loaded, and reused by every match.

use bevy::asset::{AssetId, RenderAssetUsages};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::{Arena, ground_stamps};
use crate::assets::GameAssets;
use crate::states::GameState;

/// Texels per world unit. The source art is 32 px per 16-unit tile, so 2 keeps every texel.
pub(super) const BAKE_SCALE: f32 = 2.0;

/// One sprite as it would have been drawn: centred square, rotated, alpha-tinted.
#[derive(Clone, Debug)]
pub(super) struct Stamp {
    pub image: Handle<Image>,
    pub center: Vec2,
    pub size: f32,
    pub rotation: f32,
    pub alpha: f32,
}

/// The single sprite showing the baked ground.
#[derive(Component)]
pub(super) struct BakedGround;

/// The baked texture, kept between matches.
#[derive(Resource, Default)]
pub(super) struct GroundTexture(Option<Handle<Image>>);

struct Source {
    width: u32,
    height: u32,
    texels: Vec<LinearRgba>,
}

fn read_source(image: &Image) -> Option<Source> {
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 {
        return None;
    }
    let mut texels = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            texels.push(image.get_color_at(x, y).ok()?.to_linear());
        }
    }
    Some(Source {
        width,
        height,
        texels,
    })
}

/// Draws the stamps in order onto a canvas covering `half` (world units, y up), with
/// nearest sampling like the sprites used. `None` while any source is not loaded yet.
pub(super) fn composite(stamps: &[Stamp], half: Vec2, images: &Assets<Image>) -> Option<Image> {
    let width = (half.x * 2.0 * BAKE_SCALE) as u32;
    let height = (half.y * 2.0 * BAKE_SCALE) as u32;
    let mut canvas = vec![LinearRgba::NONE; (width * height) as usize];
    let mut sources: HashMap<AssetId<Image>, Source> = HashMap::new();

    for stamp in stamps {
        let id = stamp.image.id();
        if !sources.contains_key(&id) {
            sources.insert(id, read_source(images.get(id)?)?);
        }
        let source = &sources[&id];

        let half_px = stamp.size * BAKE_SCALE * 0.5;
        let center = Vec2::new(
            (stamp.center.x + half.x) * BAKE_SCALE,
            (half.y - stamp.center.y) * BAKE_SCALE,
        );
        let (sin, cos) = stamp.rotation.sin_cos();
        let extent = half_px * (sin.abs() + cos.abs());
        let x_range = (center.x - extent).floor().max(0.0) as u32
            ..(center.x + extent).ceil().min(width as f32) as u32;
        let y_range = (center.y - extent).floor().max(0.0) as u32
            ..(center.y + extent).ceil().min(height as f32) as u32;

        for y in y_range {
            for x in x_range.clone() {
                // Canvas pixel centre relative to the stamp (y up), rotated back into the
                // sprite's own frame.
                let offset = Vec2::new(x as f32 + 0.5 - center.x, center.y - (y as f32 + 0.5));
                let local = Vec2::new(
                    offset.x * cos + offset.y * sin,
                    offset.y * cos - offset.x * sin,
                );
                if local.x.abs() >= half_px || local.y.abs() >= half_px {
                    continue;
                }
                let u = (local.x + half_px) / (2.0 * half_px);
                let v = (half_px - local.y) / (2.0 * half_px);
                let sx = ((u * source.width as f32) as u32).min(source.width - 1);
                let sy = ((v * source.height as f32) as u32).min(source.height - 1);
                let texel = source.texels[(sy * source.width + sx) as usize];
                blend_over(
                    &mut canvas[(y * width + x) as usize],
                    texel,
                    texel.alpha * stamp.alpha,
                );
            }
        }
    }

    let data = canvas
        .into_iter()
        .flat_map(|color| Srgba::from(color).to_u8_array())
        .collect();
    Some(Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    ))
}

/// Standard "over" alpha blending in linear space, as the GPU did for the sprites.
fn blend_over(dst: &mut LinearRgba, src: LinearRgba, alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let out_alpha = alpha + dst.alpha * (1.0 - alpha);
    let mix = |s: f32, d: f32| (s * alpha + d * dst.alpha * (1.0 - alpha)) / out_alpha;
    *dst = LinearRgba::new(
        mix(src.red, dst.red),
        mix(src.green, dst.green),
        mix(src.blue, dst.blue),
        out_alpha,
    );
}

/// Shows the ground for the match; bakes it first if that has not happened yet.
pub(super) fn ensure_baked_ground(
    mut commands: Commands,
    assets: Res<GameAssets>,
    arena: Res<Arena>,
    mut images: ResMut<Assets<Image>>,
    mut texture: ResMut<GroundTexture>,
    shown: Query<(), With<BakedGround>>,
    mut stamps: Local<Vec<Stamp>>,
) {
    if !shown.is_empty() {
        return;
    }
    let handle = match &texture.0 {
        Some(handle) => handle.clone(),
        None => {
            if stamps.is_empty() {
                *stamps = ground_stamps(&assets);
            }
            // Wait until every source image is loaded.
            let Some(image) = composite(&stamps, arena.half, &images) else {
                return;
            };
            *stamps = Vec::new();
            let handle = images.add(image);
            texture.0 = Some(handle.clone());
            handle
        }
    };
    commands.spawn((
        Sprite {
            image: handle,
            custom_size: Some(arena.half * 2.0),
            ..default()
        },
        Transform::default(),
        BakedGround,
        DespawnOnExit(GameState::Playing),
    ));
}
