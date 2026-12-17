use std::time::Duration;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::time::TimeUpdateStrategy;

use super::{
    BloodCanvas, BloodParticle, BloodParticles, BloodSpawnEvent, spawn_blood_bursts, stamp_stain,
    step_blood_particles,
};

fn test_canvas(width: u32, height: u32) -> (BloodCanvas, Image) {
    let image = Image::new_fill(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 0],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    (
        BloodCanvas {
            image: Handle::default(),
            width,
            height,
        },
        image,
    )
}

fn pixel(image: &Image, width: u32, x: u32, y: u32) -> [u8; 4] {
    let data = image.data.as_deref().expect("CPU image data");
    let idx = ((y * width + x) * 4) as usize;
    [data[idx], data[idx + 1], data[idx + 2], data[idx + 3]]
}

#[test]
fn stamp_stain_maps_world_coordinates_to_canvas_pixels() {
    let (canvas, mut image) = test_canvas(8, 8);
    let red = [0xb8, 0x14, 0x14, 0xff];

    stamp_stain(&mut image, &canvas, Vec2::ZERO, red, 1);
    assert_eq!(pixel(&image, 8, 4, 4), red);

    stamp_stain(&mut image, &canvas, Vec2::new(-4.0, 4.0), red, 1);
    assert_eq!(pixel(&image, 8, 0, 0), red);
}

#[test]
fn stamp_stain_uses_pixel_boundaries_not_rounded_world_positions() {
    let (canvas, mut image) = test_canvas(8, 8);
    let red = [0xb8, 0x14, 0x14, 0xff];

    stamp_stain(&mut image, &canvas, Vec2::new(0.6, -0.6), red, 1);
    assert_eq!(pixel(&image, 8, 4, 4), red);
    assert_eq!(pixel(&image, 8, 5, 5), [0, 0, 0, 0]);
}

#[test]
fn stamp_stain_clips_at_canvas_edges() {
    let (canvas, mut image) = test_canvas(4, 4);
    let red = [0xb8, 0x14, 0x14, 0xff];

    stamp_stain(&mut image, &canvas, Vec2::new(2.0, 0.0), red, 1);
    let data = image.data.as_deref().expect("CPU image data");
    assert!(data.iter().all(|byte| *byte == 0));

    stamp_stain(&mut image, &canvas, Vec2::new(1.0, 1.0), red, 2);
    let data = image.data.as_deref().expect("CPU image data");
    let painted = data
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| **px == red)
        .count();
    assert_eq!(painted, 2);
}

#[test]
fn blood_events_cover_hit_sprays_and_gibs() {
    let hit = BloodSpawnEvent::hit(Vec2::new(1.0, 2.0), Vec2::X);
    assert_eq!(hit.origin, Vec2::new(1.0, 2.0));
    assert_eq!(hit.direction, Vec2::X);
    assert_eq!(hit.spread, 0.45);
    assert_eq!(hit.count, 20);

    let gib = BloodSpawnEvent::gib(Vec2::new(3.0, 4.0));
    assert_eq!(gib.direction, Vec2::ZERO);
    assert_eq!(gib.count, 75);
    assert_eq!(gib.spread, std::f32::consts::PI);
}

#[test]
fn directional_hits_spawn_forward_droplets() {
    let mut app = App::new();
    app.add_message::<BloodSpawnEvent>()
        .init_resource::<BloodParticles>()
        .add_systems(Update, spawn_blood_bursts);

    let mut hit = BloodSpawnEvent::hit(Vec2::ZERO, Vec2::X);
    hit.count = 500;
    app.world_mut().write_message(hit);
    app.update();

    let particles = app.world().resource::<BloodParticles>();
    assert_eq!(particles.items.len(), 500);
    for particle in &particles.items {
        assert!(particle.vel.x > 0.0);
        assert!(particle.vel.y.atan2(particle.vel.x).abs() <= 0.66);
    }
}

#[test]
fn blood_droplets_land_and_bake_into_canvas() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Image>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            50,
        )))
        .init_resource::<BloodParticles>()
        .add_systems(Update, step_blood_particles);

    let (mut canvas, image) = test_canvas(32, 32);
    let handle = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    canvas.image = handle.clone();
    app.insert_resource(canvas);

    app.world_mut()
        .resource_mut::<BloodParticles>()
        .items
        .push(BloodParticle {
            pos: Vec2::new(-6.0, 0.0),
            vel: Vec2::new(30.0, 0.0),
            z: 8.0,
            vz: 40.0,
            color: [0xb8, 0x14, 0x14, 0xff],
            size: 1,
        });

    for _ in 0..30 {
        app.update();
    }

    assert!(app.world().resource::<BloodParticles>().items.is_empty());
    let images = app.world().resource::<Assets<Image>>();
    let image = images.get(&handle).expect("canvas image");
    let painted = image
        .data
        .as_deref()
        .expect("CPU image data")
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[3] != 0)
        .count();
    assert!(painted > 0);
}
