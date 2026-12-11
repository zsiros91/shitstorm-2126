use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::bake::{BAKE_SCALE, Stamp, composite};
use super::{HALF, MAP_H, MAP_W, y_sort};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

/// A 2x2 image, rows top to bottom.
fn quad(images: &mut Assets<Image>, texels: [[u8; 4]; 4]) -> Handle<Image> {
    images.add(Image::new(
        Extent3d {
            width: 2,
            height: 2,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        texels.concat(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    ))
}

fn stamp(image: &Handle<Image>, center: Vec2, rotation: f32, alpha: f32) -> Stamp {
    Stamp {
        image: image.clone(),
        center,
        size: 1.0,
        rotation,
        alpha,
    }
}

fn texel(image: &Image, x: u32, y: u32) -> [u8; 4] {
    image.get_color_at(x, y).unwrap().to_srgba().to_u8_array()
}

/// A canvas 2x2 world units (4x4 texels); the stamp fills its top-left quarter.
const HALF_CANVAS: Vec2 = Vec2::splat(1.0);
const TOP_LEFT: Vec2 = Vec2::new(-0.5, 0.5);

#[test]
fn lower_world_y_sorts_in_front() {
    assert!(y_sort(-10.0) > y_sort(10.0));
}

#[test]
fn the_baked_ground_covers_the_whole_map_at_full_texel_detail() {
    let mut images = Assets::<Image>::default();
    let tile = quad(&mut images, [RED; 4]);

    let image = composite(&[], HALF, &images).unwrap();
    assert_eq!(image.width(), (MAP_W as f32 * 16.0 * BAKE_SCALE) as u32);
    assert_eq!(image.height(), (MAP_H as f32 * 16.0 * BAKE_SCALE) as u32);

    let single = composite(&[stamp(&tile, TOP_LEFT, 0.0, 1.0)], HALF_CANVAS, &images).unwrap();
    assert_eq!(texel(&single, 0, 0), RED);
    assert_eq!(texel(&single, 1, 1), RED);
    assert_eq!(texel(&single, 2, 0)[3], 0, "nothing outside the stamp");
    assert_eq!(
        texel(&single, 0, 2)[3],
        0,
        "world y is up, image rows go down"
    );
}

#[test]
fn stamps_are_rotated_like_the_sprites_were() {
    let mut images = Assets::<Image>::default();
    let corners = quad(&mut images, [RED, GREEN, BLUE, WHITE]);

    let upright = composite(&[stamp(&corners, TOP_LEFT, 0.0, 1.0)], HALF_CANVAS, &images).unwrap();
    assert_eq!(
        [
            texel(&upright, 0, 0),
            texel(&upright, 1, 0),
            texel(&upright, 0, 1),
            texel(&upright, 1, 1)
        ],
        [RED, GREEN, BLUE, WHITE]
    );

    // A quarter turn counter-clockwise moves the top-right corner to the top-left.
    let turned = composite(
        &[stamp(&corners, TOP_LEFT, std::f32::consts::FRAC_PI_2, 1.0)],
        HALF_CANVAS,
        &images,
    )
    .unwrap();
    assert_eq!(
        [
            texel(&turned, 0, 0),
            texel(&turned, 1, 0),
            texel(&turned, 0, 1),
            texel(&turned, 1, 1)
        ],
        [GREEN, WHITE, RED, BLUE]
    );
}

#[test]
fn translucent_decals_blend_over_the_tiles_in_linear_space() {
    let mut images = Assets::<Image>::default();
    let tile = quad(&mut images, [RED; 4]);
    let decal = quad(&mut images, [WHITE; 4]);

    let image = composite(
        &[
            stamp(&tile, TOP_LEFT, 0.0, 1.0),
            stamp(&decal, TOP_LEFT, 0.0, 0.5),
        ],
        HALF_CANVAS,
        &images,
    )
    .unwrap();

    let color = image.get_color_at(0, 0).unwrap().to_linear();
    assert!((color.red - 1.0).abs() < 0.01);
    assert!((color.green - 0.5).abs() < 0.01, "green {}", color.green);
    assert!((color.alpha - 1.0).abs() < 0.01);
}

#[test]
fn baking_waits_until_every_source_image_is_loaded() {
    let images = Assets::<Image>::default();
    let missing = Handle::<Image>::default();

    assert!(composite(&[stamp(&missing, TOP_LEFT, 0.0, 1.0)], HALF_CANVAS, &images).is_none());
}
