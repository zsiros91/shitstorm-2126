use bevy::camera::visibility::RenderLayers;
use bevy::camera::{ClearColorConfig, RenderTarget};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use serde::{Deserialize, Serialize};

use crate::arena::{Z_BRIGHT, Z_DECAL};
use crate::assets::GameAssets;
use crate::camera::OffscreenRenderCamera;
use crate::combat::{BlastDetonated, EnemyKilled};
use crate::states::{GameSet, GameState, gameplay_active};

const TRACER_RENDER_SIZE: u32 = 64;

#[derive(Resource, Default)]
pub struct ScreenShake {
    pub trauma: f32,
}

impl ScreenShake {
    pub fn add(&mut self, amount: f32) {
        self.trauma = self.trauma.hypot(amount).clamp(0.0, 1.0);
    }
}

/// Cosmetic world event sent from the host to clients.
///
/// These events never drive gameplay; they only reproduce the effects the
/// host already spawns locally.
#[derive(Message, Clone, Debug, Serialize, Deserialize)]
pub enum FxEvent {
    MuzzleFlash {
        position: Vec2,
        angle: f32,
        color: [f32; 4],
        size: f32,
    },
    Casing {
        position: Vec2,
        rotation: f32,
        velocity: Vec2,
        life: f32,
    },
    Impact {
        position: Vec2,
    },
    HitMarker {
        position: Vec2,
    },
    Burst {
        position: Vec2,
        color: [f32; 4],
        count: u8,
        speed: f32,
        size: f32,
    },
    Blood {
        position: Vec2,
    },
    Dust {
        position: Vec2,
    },
    Blast {
        position: Vec2,
    },
    Shake {
        amount: f32,
    },
}

impl FxEvent {
    pub fn muzzle_flash(position: Vec2, angle: f32, color: Color, size: f32) -> Self {
        Self::MuzzleFlash {
            position,
            angle,
            color: color_to_array(color),
            size,
        }
    }

    pub fn casing(position: Vec2, rotation: f32, velocity: Vec2, life: f32) -> Self {
        Self::Casing {
            position,
            rotation,
            velocity,
            life,
        }
    }

    pub fn burst(position: Vec2, color: Color, count: usize, speed: f32, size: f32) -> Self {
        Self::Burst {
            position,
            color: color_to_array(color),
            count: count.min(u8::MAX as usize) as u8,
            speed,
            size,
        }
    }

    pub fn blood(position: Vec2) -> Self {
        Self::Blood { position }
    }

    pub fn impact(position: Vec2) -> Self {
        Self::Impact { position }
    }

    pub fn hit_marker(position: Vec2) -> Self {
        Self::HitMarker { position }
    }

    pub fn dust(position: Vec2) -> Self {
        Self::Dust { position }
    }

    pub fn blast(position: Vec2) -> Self {
        Self::Blast { position }
    }

    pub fn shake(amount: f32) -> Self {
        Self::Shake { amount }
    }
}

/// Effects spawned by authoritative gameplay this frame.
#[derive(Resource, Default)]
pub struct FxOutbox {
    pub events: Vec<FxEvent>,
}

impl FxOutbox {
    pub fn add(&mut self, event: FxEvent) {
        self.events.push(event);
    }
}

/// Effects received from the host, consumed by the client view.
#[derive(Resource, Default)]
pub struct FxInbox {
    pub events: Vec<FxEvent>,
}

fn color_to_array(color: Color) -> [f32; 4] {
    let color = color.to_srgba();
    [color.red, color.green, color.blue, color.alpha]
}

fn color_from_array(color: [f32; 4]) -> Color {
    Color::srgba(color[0], color[1], color[2], color[3])
}

/// Spawn a cosmetic effect that came from the host.
pub fn apply_fx_event(
    commands: &mut Commands,
    assets: &GameAssets,
    shake: &mut ScreenShake,
    event: FxEvent,
) {
    match event {
        FxEvent::MuzzleFlash {
            position,
            angle,
            color,
            size,
        } => {
            commands.spawn((
                Sprite {
                    image: assets.muzzle_flash.clone(),
                    custom_size: Some(Vec2::splat(size)),
                    color: color_from_array(color),
                    ..default()
                },
                Transform::from_xyz(position.x, position.y, Z_BRIGHT + 1.0)
                    .with_rotation(Quat::from_rotation_z(angle)),
                FadeOut {
                    timer: 0.05,
                    duration: 0.05,
                },
                DespawnOnExit(GameState::Playing),
            ));
        }
        FxEvent::Casing {
            position,
            rotation,
            velocity,
            life,
        } => {
            spawn_casing(
                commands,
                assets.casing.clone(),
                position,
                rotation,
                velocity,
                life,
            );
        }
        FxEvent::Impact { position } => spawn_impact(commands, assets, position),
        FxEvent::HitMarker { position } => spawn_hit_marker(commands, assets, position),
        FxEvent::Burst {
            position,
            color,
            count,
            speed,
            size,
        } => spawn_burst(
            commands,
            assets,
            position,
            color_from_array(color),
            count as usize,
            speed,
            size,
        ),
        FxEvent::Blood { position } => spawn_blood(commands, assets, position),
        FxEvent::Dust { position } => spawn_dust(commands, assets, position),
        FxEvent::Blast { position } => spawn_blast_explosion(commands, assets, position),
        FxEvent::Shake { amount } => shake.add(amount),
    }
}

#[derive(Component)]
pub struct Particle {
    pub velocity: Vec2,
    pub drag: f32,
}

#[derive(Component)]
pub struct FadeOut {
    pub timer: f32,
    pub duration: f32,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum BlastPhase {
    #[default]
    Manifest,
    Moving,
    Exploding,
}

#[derive(Component, Default)]
pub(crate) struct BlastAnimation {
    phase: BlastPhase,
    elapsed: f32,
    frame: usize,
}

impl BlastAnimation {
    const FRAME_STEP: f32 = 0.09;
    const MANIFEST_FRAME_COUNT: usize = 2;
    const MOVE_FRAME_COUNT: usize = 4;
    const EXPLOSION_FRAME_COUNT: usize = 4;

    fn explode(&mut self) {
        self.phase = BlastPhase::Exploding;
        self.elapsed = 0.0;
        self.frame = 0;
    }

    fn atlas_index(&self) -> usize {
        match self.phase {
            BlastPhase::Manifest => self.frame,
            BlastPhase::Moving => Self::MANIFEST_FRAME_COUNT * 2 + self.frame,
            BlastPhase::Exploding => {
                Self::MANIFEST_FRAME_COUNT * 2 + Self::MOVE_FRAME_COUNT + self.frame
            }
        }
    }

    fn advance(&mut self, dt: f32) -> bool {
        self.elapsed += dt;
        while self.elapsed >= Self::FRAME_STEP {
            self.elapsed -= Self::FRAME_STEP;
            match self.phase {
                BlastPhase::Manifest if self.frame + 1 < Self::MANIFEST_FRAME_COUNT => {
                    self.frame += 1;
                }
                BlastPhase::Manifest => {
                    self.phase = BlastPhase::Moving;
                    self.frame = 0;
                }
                BlastPhase::Moving => {
                    self.frame = (self.frame + 1) % Self::MOVE_FRAME_COUNT;
                }
                BlastPhase::Exploding if self.frame + 1 < Self::EXPLOSION_FRAME_COUNT => {
                    self.frame += 1;
                }
                BlastPhase::Exploding => return true,
            }
        }
        false
    }
}

pub struct FxPlugin;

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ScreenShake>()
            .init_resource::<FxOutbox>()
            .init_resource::<FxInbox>()
            .add_systems(
                Update,
                (
                    enemy_death_fx,
                    update_particles,
                    fade_effects,
                    apply_blast_detonations,
                    animate_blasts,
                )
                    .chain()
                    .in_set(GameSet::Effects)
                    .run_if(gameplay_active),
            );
    }
}

pub fn spawn_burst(
    commands: &mut Commands,
    assets: &GameAssets,
    position: Vec2,
    color: Color,
    count: usize,
    speed: f32,
    size: f32,
) {
    for _ in 0..count {
        let dir = Vec2::from_angle(fastrand::f32() * std::f32::consts::TAU);
        let spd = speed * (0.25 + fastrand::f32() * 0.75);
        let life = 0.15 + fastrand::f32() * 0.3;
        commands.spawn((
            Sprite {
                image: assets.spark.clone(),
                custom_size: Some(Vec2::splat(size)),
                color,
                ..default()
            },
            Transform::from_xyz(position.x, position.y, Z_BRIGHT),
            Particle {
                velocity: dir * spd,
                drag: 5.0,
            },
            FadeOut {
                timer: life,
                duration: life,
            },
            DespawnOnExit(GameState::Playing),
        ));
    }
}

pub fn spawn_impact(commands: &mut Commands, assets: &GameAssets, position: Vec2) {
    for _ in 0..5 {
        let direction = Vec2::from_angle(fastrand::f32() * std::f32::consts::TAU);
        let speed = 90.0 + fastrand::f32() * 150.0;
        let lifetime = 0.12 + fastrand::f32() * 0.33;
        let offset = Vec2::new((fastrand::f32() - 0.5) * 7.0, (fastrand::f32() - 0.5) * 7.0);
        let size = 2.0 + fastrand::f32() * 4.0;

        commands.spawn((
            Sprite {
                image: assets.spark.clone(),
                custom_size: Some(Vec2::splat(size)),
                color: Color::srgb(1.0, 0.82, 0.35),
                ..default()
            },
            Transform::from_xyz(position.x + offset.x, position.y + offset.y, Z_BRIGHT),
            Particle {
                velocity: direction * speed,
                drag: 5.0,
            },
            FadeOut {
                timer: lifetime,
                duration: lifetime,
            },
            DespawnOnExit(GameState::Playing),
        ));
    }
}

/// Brief hit confirmation tick shown where a player round landed.
pub fn spawn_hit_marker(commands: &mut Commands, assets: &GameAssets, position: Vec2) {
    commands.spawn((
        Sprite {
            image: assets.hit_marker.clone(),
            custom_size: Some(Vec2::splat(18.0)),
            color: Color::srgb(1.0, 0.12, 0.12),
            ..default()
        },
        Transform::from_xyz(position.x, position.y, Z_BRIGHT + 3.0),
        FadeOut {
            timer: 0.28,
            duration: 0.28,
        },
        DespawnOnExit(GameState::Playing),
    ));
}

/// Explosion animation for a blast that detonated on the host.
pub fn spawn_blast_explosion(commands: &mut Commands, assets: &GameAssets, position: Vec2) {
    let animation = BlastAnimation {
        phase: BlastPhase::Exploding,
        elapsed: 0.0,
        frame: 0,
    };
    commands.spawn((
        Sprite {
            image: assets.blast_sprite_sheet.clone(),
            texture_atlas: Some(TextureAtlas {
                layout: assets.blast_sprite_atlas.clone(),
                index: animation.atlas_index(),
            }),
            custom_size: Some(Vec2::splat(18.0)),
            ..default()
        },
        Transform::from_xyz(position.x, position.y, Z_BRIGHT),
        animation,
        DespawnOnExit(GameState::Playing),
    ));
}

/// Red droplets + a lingering ground pool.
pub fn spawn_blood(commands: &mut Commands, assets: &GameAssets, position: Vec2) {
    spawn_burst(
        commands,
        assets,
        position,
        Color::srgb(0.72, 0.14, 0.12),
        10,
        150.0,
        5.0,
    );

    commands.spawn((
        Sprite {
            image: assets.blood_splat.clone(),
            custom_size: Some(Vec2::splat(28.0 + fastrand::f32() * 16.0)),
            color: Color::srgba(1.0, 1.0, 1.0, 0.95),
            ..default()
        },
        Transform::from_xyz(position.x, position.y, Z_DECAL).with_rotation(Quat::from_rotation_z(
            fastrand::f32() * std::f32::consts::TAU,
        )),
        FadeOut {
            timer: 24.0,
            duration: 24.0,
        },
        DespawnOnExit(GameState::Playing),
    ));
}

/// Footfall dust puff for sprinting.
pub fn spawn_dust(commands: &mut Commands, assets: &GameAssets, position: Vec2) {
    commands.spawn((
        Sprite {
            image: assets.dust_puff.clone(),
            custom_size: Some(Vec2::splat(14.0 + fastrand::f32() * 8.0)),
            color: Color::srgba(0.82, 0.76, 0.62, 0.55),
            ..default()
        },
        Transform::from_xyz(
            position.x + (fastrand::f32() - 0.5) * 6.0,
            position.y + (fastrand::f32() - 0.5) * 6.0,
            Z_BRIGHT - 2.0,
        ),
        Particle {
            velocity: Vec2::from_angle(fastrand::f32() * std::f32::consts::TAU) * 14.0,
            drag: 3.0,
        },
        FadeOut {
            timer: 0.4,
            duration: 0.4,
        },
        DespawnOnExit(GameState::Playing),
    ));
}

pub fn spawn_tracer(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    assets: &GameAssets,
    start: Vec2,
    end: Vec2,
    color: Color,
    width: f32,
    life: f32,
) {
    let delta = end - start;
    let length = delta.length();
    if length < 1.0 {
        return;
    }
    let angle = delta.y.atan2(delta.x);
    let mid = (start + end) * 0.5;
    let target = images.add(Image::new_target_texture(
        TRACER_RENDER_SIZE,
        TRACER_RENDER_SIZE,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));

    let tracer = commands
        .spawn((
            Sprite {
                image: target.clone(),
                custom_size: Some(Vec2::splat(TRACER_RENDER_SIZE as f32)),
                color,
                ..default()
            },
            Transform::from_xyz(mid.x, mid.y, Z_BRIGHT + 1.0),
            FadeOut {
                timer: life,
                duration: life,
            },
            DespawnOnExit(GameState::Playing),
        ))
        .id();

    let render_layer = RenderLayers::from_layers(&[tracer.index_u32() as usize + 2]);
    commands.entity(tracer).with_children(|parent| {
        parent.spawn((
            Sprite {
                image: assets.tracer.clone(),
                custom_size: Some(Vec2::new(length, width)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 0.1).with_rotation(Quat::from_rotation_z(angle)),
            render_layer.clone(),
        ));
        parent.spawn((
            Camera2d,
            Camera {
                order: -1,
                clear_color: ClearColorConfig::Custom(Color::srgba(0.0, 0.0, 0.0, 0.0)),
                ..default()
            },
            RenderTarget::Image(target.into()),
            Projection::Orthographic(OrthographicProjection {
                scale: 1.0,
                ..OrthographicProjection::default_2d()
            }),
            Transform::from_xyz(0.0, 0.0, 100.0),
            Msaa::Off,
            render_layer,
            OffscreenRenderCamera,
        ));
    });
}

pub fn spawn_casing(
    commands: &mut Commands,
    casing: Handle<Image>,
    position: Vec2,
    rotation: f32,
    velocity: Vec2,
    life: f32,
) {
    // Casings are frequent effects; draw them directly instead of creating a camera per shot.
    commands.spawn((
        Sprite {
            image: casing,
            custom_size: Some(Vec2::new(5.0, 3.0)),
            ..default()
        },
        Transform::from_xyz(position.x, position.y, Z_BRIGHT)
            .with_rotation(Quat::from_rotation_z(rotation)),
        Particle {
            velocity,
            drag: 4.0,
        },
        FadeOut {
            timer: life,
            duration: life,
        },
        DespawnOnExit(GameState::Playing),
    ));
}

fn enemy_death_fx(
    mut kills: MessageReader<EnemyKilled>,
    mut commands: Commands,
    assets: Res<GameAssets>,
    mut shake: ResMut<ScreenShake>,
    mut fx: ResMut<FxOutbox>,
) {
    for kill in kills.read() {
        let color = Color::srgb(0.78, 0.16, 0.13);
        spawn_burst(&mut commands, &assets, kill.position, color, 6, 120.0, 4.0);
        shake.add(0.08);
        fx.add(FxEvent::burst(kill.position, color, 6, 120.0, 4.0));
        fx.add(FxEvent::shake(0.08));
    }
}

fn update_particles(time: Res<Time>, mut particles: Query<(&mut Transform, &mut Particle)>) {
    let dt = time.delta_secs();
    for (mut transform, mut particle) in &mut particles {
        transform.translation.x += particle.velocity.x * dt;
        transform.translation.y += particle.velocity.y * dt;
        let drag = particle.drag;
        particle.velocity *= 1.0 - (drag * dt).min(1.0);
    }
}

fn fade_effects(
    time: Res<Time>,
    mut commands: Commands,
    mut effects: Query<(Entity, &mut FadeOut, &mut Sprite)>,
) {
    for (entity, mut fade, mut sprite) in &mut effects {
        fade.timer -= time.delta_secs();
        let alpha = (fade.timer / fade.duration).clamp(0.0, 1.0);
        sprite.color.set_alpha(alpha);
        if fade.timer <= 0.0 {
            commands.entity(entity).despawn();
        }
    }
}

fn apply_blast_detonations(
    mut detonations: MessageReader<BlastDetonated>,
    mut blasts: Query<(&mut BlastAnimation, &mut Transform)>,
) {
    for detonation in detonations.read() {
        if let Ok((mut animation, mut transform)) = blasts.get_mut(detonation.entity) {
            animation.explode();
            transform.translation.x = detonation.position.x;
            transform.translation.y = detonation.position.y;
        }
    }
}

fn animate_blasts(
    time: Res<Time>,
    mut commands: Commands,
    mut blasts: Query<(Entity, &mut BlastAnimation, &mut Sprite)>,
) {
    for (entity, mut animation, mut sprite) in &mut blasts {
        if animation.advance(time.delta_secs()) {
            commands.entity(entity).despawn();
        } else if let Some(atlas) = &mut sprite.texture_atlas {
            atlas.index = animation.atlas_index();
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/fx.rs"]
mod tests;
