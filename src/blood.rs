use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::arena::{Arena, Z_BRIGHT, Z_DECAL};
use crate::states::{GameSet, GameState, gameplay_active};

const MAX_ACTIVE_PARTICLES: usize = 2_400;
const AIR_SPRITE_POOL_SIZE: usize = 768;

pub struct BloodPlugin;

impl Plugin for BloodPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Arena>()
            .add_message::<BloodSpawnEvent>()
            .init_resource::<BloodParticles>()
            .add_systems(OnEnter(GameState::Playing), setup_blood_canvas)
            .add_systems(OnExit(GameState::Playing), cleanup_blood_canvas)
            .add_systems(
                Update,
                (
                    spawn_blood_bursts,
                    step_blood_particles,
                    sync_air_blood_sprites,
                )
                    .chain()
                    .in_set(GameSet::Effects)
                    .run_if(gameplay_active),
            );
    }
}

#[derive(Resource)]
pub struct BloodCanvas {
    pub image: Handle<Image>,
    pub width: u32,
    pub height: u32,
}

/// Trigger this from bullet hits, melee strikes, or enemy deaths.
#[derive(Message, Debug, Clone)]
pub struct BloodSpawnEvent {
    /// Ground/world XY origin where the burst starts
    pub origin: Vec2,
    /// Direction of impact/spray (normalized or non-zero); if zero, sprays 360°
    pub direction: Vec2,
    /// Spread half-angle in radians (e.g. `0.45` for a tight spray, `std::f32::consts::PI` for 360°)
    pub spread: f32,
    /// Number of droplets to emit
    pub count: usize,
    /// Base horizontal speed range (px/s)
    pub min_speed: f32,
    pub max_speed: f32,
    /// Initial upward `vz` (px/s) for Liero-style arcs
    pub min_vz: f32,
    pub max_vz: f32,
}

impl BloodSpawnEvent {
    pub fn hit(origin: Vec2, bullet_dir: Vec2) -> Self {
        Self {
            origin,
            direction: bullet_dir,
            spread: 0.45,
            count: 20,
            min_speed: 35.0,
            max_speed: 130.0,
            min_vz: 20.0,
            max_vz: 75.0,
        }
    }

    pub fn gib(origin: Vec2) -> Self {
        Self {
            origin,
            direction: Vec2::ZERO,
            spread: std::f32::consts::PI,
            count: 75,
            min_speed: 45.0,
            max_speed: 210.0,
            min_vz: 45.0,
            max_vz: 140.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct BloodParticle {
    pub pos: Vec2,
    pub vel: Vec2,
    pub z: f32,
    pub vz: f32,
    pub color: [u8; 4],
    pub size: u8,
}

#[derive(Resource, Default)]
pub struct BloodParticles {
    pub items: Vec<BloodParticle>,
    pub pending_stains: Vec<(Vec2, [u8; 4], u8)>,
    pub dirty_canvas: bool,
}

#[derive(Component)]
struct BloodCanvasSprite;

#[derive(Component)]
struct AirBloodSprite;

const PALETTE: [[u8; 4]; 5] = [
    [0x33, 0x04, 0x04, 0xff],
    [0x5a, 0x08, 0x08, 0xff],
    [0x8a, 0x0c, 0x0c, 0xff],
    [0xb8, 0x14, 0x14, 0xff],
    [0xd9, 0x21, 0x21, 0xff],
];

fn setup_blood_canvas(
    mut commands: Commands,
    arena: Res<Arena>,
    mut images: ResMut<Assets<Image>>,
    mut particles: ResMut<BloodParticles>,
) {
    let width = (arena.half.x * 2.0).ceil().max(1.0) as u32;
    let height = (arena.half.y * 2.0).ceil().max(1.0) as u32;

    let mut floor_image = Image::new_fill(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 0],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    floor_image.sampler = ImageSampler::nearest();
    let floor_handle = images.add(floor_image);

    let mut white_pixel = Image::new_fill(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[255, 255, 255, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    white_pixel.sampler = ImageSampler::nearest();
    let air_pixel_handle = images.add(white_pixel);

    particles.items.clear();
    particles.items.reserve(MAX_ACTIVE_PARTICLES);
    particles.pending_stains.clear();
    particles.dirty_canvas = false;

    commands.spawn((
        Sprite {
            image: floor_handle.clone(),
            custom_size: Some(Vec2::new(width as f32, height as f32)),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, Z_DECAL),
        BloodCanvasSprite,
        DespawnOnExit(GameState::Playing),
    ));

    // Pre-allocate a fixed sprite pool so swarm bursts never trigger spawn/despawn churn.
    for _ in 0..AIR_SPRITE_POOL_SIZE {
        commands.spawn((
            Sprite {
                image: air_pixel_handle.clone(),
                color: Color::srgba_u8(255, 255, 255, 255),
                custom_size: Some(Vec2::ONE),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, Z_BRIGHT),
            Visibility::Hidden,
            AirBloodSprite,
            DespawnOnExit(GameState::Playing),
        ));
    }

    commands.insert_resource(BloodCanvas {
        image: floor_handle,
        width,
        height,
    });
}

fn cleanup_blood_canvas(mut commands: Commands, mut particles: ResMut<BloodParticles>) {
    particles.items.clear();
    particles.pending_stains.clear();
    particles.dirty_canvas = false;
    commands.remove_resource::<BloodCanvas>();
}

#[inline]
fn rand_range(min: f32, max: f32) -> f32 {
    min + fastrand::f32() * (max - min)
}

fn spawn_blood_bursts(
    mut events: MessageReader<BloodSpawnEvent>,
    mut particles: ResMut<BloodParticles>,
) {
    let remaining_capacity = MAX_ACTIVE_PARTICLES.saturating_sub(particles.items.len());
    if remaining_capacity == 0 {
        events.clear();
        return;
    }

    // Scale down per-event count under heavy swarm load so recent bursts still get droplets.
    let load_ratio = particles.items.len() as f32 / MAX_ACTIVE_PARTICLES as f32;
    let swarm_scale = (1.0 - load_ratio * 0.7).clamp(0.2, 1.0);

    let mut spawned = 0usize;

    for ev in events.read() {
        if spawned >= remaining_capacity {
            break;
        }

        let scaled_count = ((ev.count as f32) * swarm_scale).round().max(1.0) as usize;
        let emit = scaled_count.min(remaining_capacity - spawned);

        let directional = ev.direction.length_squared() > 1e-5;
        let base_angle = if directional {
            ev.direction.y.atan2(ev.direction.x) + rand_range(-0.2, 0.2) * ev.spread
        } else {
            fastrand::f32() * std::f32::consts::TAU
        };
        let burst_spread = if directional {
            ev.spread * rand_range(0.75, 1.25)
        } else {
            ev.spread
        };
        let big_chance = rand_range(0.14, 0.3);
        let origin_jitter = if directional { 1.5 } else { 4.0 };

        for _ in 0..emit {
            let angle = base_angle + rand_range(-burst_spread, burst_spread);
            let speed = rand_range(ev.min_speed, ev.max_speed);
            let vz = rand_range(ev.min_vz, ev.max_vz);
            let pal_idx = fastrand::usize(..PALETTE.len());
            let size = if fastrand::f32() < big_chance { 2 } else { 1 };

            particles.items.push(BloodParticle {
                pos: ev.origin
                    + Vec2::new(
                        rand_range(-origin_jitter, origin_jitter),
                        rand_range(-origin_jitter, origin_jitter),
                    ),
                vel: Vec2::new(angle.cos() * speed, angle.sin() * speed),
                z: rand_range(2.0, 8.0),
                vz,
                color: PALETTE[pal_idx],
                size,
            });
            spawned += 1;
        }
    }
}

fn step_blood_particles(
    time: Res<Time>,
    mut particles: ResMut<BloodParticles>,
    canvas: Option<Res<BloodCanvas>>,
    mut images: ResMut<Assets<Image>>,
) {
    let dt = time.delta_secs().min(0.05);
    if particles.items.is_empty() {
        return;
    }

    const GRAVITY: f32 = 340.0;
    const DRAG: f32 = 3.2;

    let damping = (-DRAG * dt).exp();
    let particles = &mut *particles;
    particles.pending_stains.clear();

    particles.items.retain_mut(|p| {
        p.vel *= damping;
        p.pos += p.vel * dt;
        p.vz -= GRAVITY * dt;
        p.z += p.vz * dt;

        if p.z <= 0.0 {
            particles.pending_stains.push((p.pos, p.color, p.size));
            false
        } else {
            true
        }
    });

    if particles.pending_stains.is_empty() {
        return;
    }

    let Some(canvas) = canvas else {
        particles.pending_stains.clear();
        return;
    };
    let Some(mut image) = images.get_mut(&canvas.image) else {
        particles.pending_stains.clear();
        return;
    };

    for &(world, rgba, size) in &particles.pending_stains {
        stamp_stain(&mut image, &canvas, world, rgba, size);
    }
    particles.pending_stains.clear();
    particles.dirty_canvas = true;
}

/// Stamps a landed droplet into the CPU-backed floor canvas.
fn stamp_stain(image: &mut Image, canvas: &BloodCanvas, world: Vec2, rgba: [u8; 4], size: u8) {
    let w = canvas.width as i32;
    let h = canvas.height as i32;
    let tx = (world.x + canvas.width as f32 * 0.5).floor() as i32;
    let ty = (canvas.height as f32 * 0.5 - world.y).floor() as i32;
    let Some(data) = image.data.as_mut() else {
        return;
    };

    for dy in 0..(size as i32) {
        for dx in 0..(size as i32) {
            let x = tx + dx;
            let y = ty + dy;
            if x >= 0 && x < w && y >= 0 && y < h {
                let idx = ((y * w + x) * 4) as usize;
                if idx + 4 <= data.len() {
                    data[idx..idx + 4].copy_from_slice(&rgba);
                }
            }
        }
    }
}

/// Updates a fixed sprite pool for airborne droplets without per-frame entity spawn/despawn.
fn sync_air_blood_sprites(
    particles: Res<BloodParticles>,
    mut sprites: Query<(&mut Transform, &mut Sprite, &mut Visibility), With<AirBloodSprite>>,
) {
    // Stride if more particles are airborne than pooled sprites so motion still looks lively.
    let total = particles.items.len();
    let step = if total > AIR_SPRITE_POOL_SIZE {
        total as f32 / AIR_SPRITE_POOL_SIZE as f32
    } else {
        1.0
    };

    for (pool_idx, (mut tf, mut sprite, mut vis)) in (&mut sprites).into_iter().enumerate() {
        let src_idx = (pool_idx as f32 * step) as usize;
        if pool_idx < AIR_SPRITE_POOL_SIZE && src_idx < total {
            let p = &particles.items[src_idx];
            let x = p.pos.x.round();
            let y = (p.pos.y + p.z * 0.5).round();
            let sz = p.size as f32;

            tf.translation = Vec3::new(x, y, Z_BRIGHT);
            sprite.color = Color::srgba_u8(p.color[0], p.color[1], p.color[2], p.color[3]);
            sprite.custom_size = Some(Vec2::splat(sz));
            if *vis != Visibility::Inherited {
                *vis = Visibility::Inherited;
            }
        } else if *vis != Visibility::Hidden {
            *vis = Visibility::Hidden;
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/blood.rs"]
mod tests;
