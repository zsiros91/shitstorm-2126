use bevy::prelude::*;

use crate::arena::{ACTOR_SORT_OFFSET, Arena, Z_BRIGHT, random_edge_point, y_sort};
use crate::assets::GameAssets;
use crate::collision::{Collider, StaticCollider, line_blocked, move_circle_with_collisions};
use crate::combat::{
    BlastProjectile, Bullet, Damage, Health, HitFlash, Hurtbox, Lifetime, Velocity,
};
use crate::fx::{BlastAnimation, ScreenShake, spawn_burst};
use crate::healthbar::spawn_health_bar;
use crate::player::{Player, WalkAnim};
use crate::states::{GameSet, GameState, gameplay_active};
use vleue_navigator::prelude::{ManagedNavMesh, NavMesh, NavMeshStatus};

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnemyKind {
    /// Floating ranged monster that fires animated blasts.
    FloatingMonster,
    /// Melee soldier that closes distance and attacks.
    MonsterSoldier,
}

#[derive(Component, Default)]
struct EnemyAnimation {
    state: EnemyAnimationState,
    elapsed: f32,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum EnemyAnimationState {
    #[default]
    Idle,
    Walking,
    Attacking,
}

const MONSTER_ATLAS_COLUMNS: usize = 14;
const MONSTER_IDLE_FRAME_COUNT: usize = 2;
const MONSTER_WALK_FRAME_COUNT: usize = 4;
const MONSTER_ATTACK_FRAME_COUNT: usize = 10;
const FLOATING_MONSTER_IDLE_FRAMES: usize = 2;
const FLOATING_MONSTER_ATLAS_COLUMNS: usize = 6;
const FLOATING_MONSTER_MOVE_FRAMES: usize = 6;
const FLOATING_MONSTER_IDLE_FRAME_STEP: f32 = 0.45;
const FLOATING_MONSTER_MOVE_FRAME_STEP: f32 = 0.12;
const FLOATING_MONSTER_ATTACK_RANGE: f32 = 350.0;
const MONSTER_WALK_START: usize = 0;
const MONSTER_ATTACK_START: usize = MONSTER_WALK_FRAME_COUNT;
const MONSTER_IDLE_FRAME_STEP: f32 = 0.45;
const MONSTER_WALK_FRAME_STEP: f32 = 0.12;
const MONSTER_ATTACK_FRAME_STEP: f32 = 0.06;
const ENEMY_KNOCKBACK_DECAY: f32 = 7.0;
const ENEMY_MAX_KNOCKBACK_SPEED: f32 = 420.0;

fn monster_atlas_index(state: EnemyAnimationState, elapsed: f32) -> usize {
    let (row, frame) = match state {
        EnemyAnimationState::Idle => (
            0,
            (elapsed / MONSTER_IDLE_FRAME_STEP) as usize % MONSTER_IDLE_FRAME_COUNT,
        ),
        EnemyAnimationState::Walking => (
            1,
            MONSTER_WALK_START
                + (elapsed / MONSTER_WALK_FRAME_STEP) as usize % MONSTER_WALK_FRAME_COUNT,
        ),
        EnemyAnimationState::Attacking => (
            1,
            MONSTER_ATTACK_START
                + ((elapsed / MONSTER_ATTACK_FRAME_STEP) as usize)
                    .min(MONSTER_ATTACK_FRAME_COUNT - 1),
        ),
    };
    row * MONSTER_ATLAS_COLUMNS + frame
}

fn floating_monster_atlas_index(moving: bool, frame: usize) -> usize {
    if moving {
        FLOATING_MONSTER_ATLAS_COLUMNS + frame % FLOATING_MONSTER_MOVE_FRAMES
    } else {
        frame % FLOATING_MONSTER_IDLE_FRAMES
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Enemy {
    pub kind: EnemyKind,
    pub speed: f32,
    pub damage: f32,
    /// Distance from the enemy origin to its barrel tip, in world units.
    pub muzzle_offset: f32,
    pub attack_range: f32,
    pub attack_interval: f32,
    pub attack_cooldown: f32,
    pub ranged: bool,
    pub bullet_speed: f32,
    pub knockback_velocity: Vec2,
}

impl Enemy {
    pub fn apply_knockback(&mut self, impulse: Vec2) {
        self.knockback_velocity =
            (self.knockback_velocity + impulse).clamp_length_max(ENEMY_MAX_KNOCKBACK_SPEED);
    }
}

#[derive(Resource, Default)]
pub struct EnemySnapshot {
    pub list: Vec<(Entity, Vec2, f32)>,
}

/// Waves of edge-spawning raids that tighten over time.
#[derive(Resource)]
pub struct EnemySpawner {
    pub enabled: bool,
    pub timer: f32,
    pub interval: f32,
    pub min_interval: f32,
    pub wave_size: usize,
    pub max_alive: usize,
    pub elapsed: f32,
}

impl Default for EnemySpawner {
    fn default() -> Self {
        Self {
            enabled: true,
            timer: 1.5,
            interval: 2.6,
            min_interval: 0.75,
            wave_size: 5,
            max_alive: 50,
            elapsed: 0.0,
        }
    }
}

pub struct EnemyPlugin;

impl Plugin for EnemyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EnemySnapshot>()
            .init_resource::<EnemySpawner>()
            .add_systems(OnEnter(GameState::Playing), reset_spawner)
            .add_systems(
                Update,
                (
                    report_navmesh_status,
                    spawn_edge_enemies,
                    snapshot_enemies,
                    enemy_ai,
                    animate_enemies,
                )
                    .chain()
                    .in_set(GameSet::Ai)
                    .run_if(gameplay_active),
            );
    }
}

fn reset_spawner(mut spawner: ResMut<EnemySpawner>) {
    *spawner = EnemySpawner::default();
}

fn report_navmesh_status(
    mut previous_statuses: Local<HashMap<Entity, NavMeshStatus>>,
    statuses: Query<(Entity, &NavMeshStatus), Changed<NavMeshStatus>>,
) {
    for (entity, status) in &statuses {
        let previous = previous_statuses.insert(entity, *status);
        match (previous, *status) {
            (_, NavMeshStatus::Built) => info!("Enemy navigation mesh is ready"),
            (_, NavMeshStatus::Failed) => {
                warn!("Enemy navigation mesh update failed; using fallback steering")
            }
            (Some(NavMeshStatus::Building), NavMeshStatus::Invalid) => {
                warn!("Enemy navigation mesh is invalid; using fallback steering")
            }
            (_, NavMeshStatus::Cancelled) => {
                debug!("Enemy navigation mesh update was cancelled")
            }
            _ => {}
        }
    }
}

pub fn spawn_enemy(
    commands: &mut Commands,
    assets: &GameAssets,
    kind: EnemyKind,
    position: Vec2,
) -> Entity {
    let (size, base_hp, stats, radius) = match kind {
        EnemyKind::FloatingMonster => (
            Vec2::splat(32.0),
            25.0,
            (
                48.0,
                15.0,
                14.0,
                FLOATING_MONSTER_ATTACK_RANGE,
                1.0,
                true,
                100.0,
            ),
            9.0,
        ),
        EnemyKind::MonsterSoldier => (
            Vec2::splat(32.0),
            14.0,
            (65.0, 12.0, 0.0, 2.0, 0.7, false, 0.0),
            9.0,
        ),
    };

    let (speed, damage, muzzle_offset, attack_range, attack_interval, ranged, bullet_speed) = stats;
    let (image, texture_atlas) = match kind {
        EnemyKind::FloatingMonster => (
            assets.floating_monster_body_sheet.clone(),
            Some(TextureAtlas {
                layout: assets.floating_monster_body_atlas.clone(),
                index: 0,
            }),
        ),
        EnemyKind::MonsterSoldier => (
            assets.monster_body_sheet.clone(),
            Some(TextureAtlas {
                layout: assets.monster_body_atlas.clone(),
                index: 0,
            }),
        ),
    };

    let entity = commands
        .spawn((
            Sprite {
                image,
                texture_atlas,
                custom_size: Some(size),
                ..default()
            },
            Transform::from_xyz(
                position.x,
                position.y,
                y_sort(position.y - ACTOR_SORT_OFFSET),
            ),
            Enemy {
                kind,
                speed,
                damage,
                muzzle_offset,
                attack_range,
                attack_interval,
                attack_cooldown: fastrand::f32() * attack_interval,
                ranged,
                bullet_speed,
                knockback_velocity: Vec2::ZERO,
            },
            Health::new(base_hp),
            Collider::circle(radius),
            HitFlash::default(),
            WalkAnim::default(),
            EnemyAnimation::default(),
            EnemyPath::with_initial_jitter(),
            DespawnOnExit(GameState::Playing),
        ))
        .with_children(|parent| {
            parent.spawn((
                Sprite {
                    image: assets.shadow_small.clone(),
                    custom_size: Some(Vec2::new(24.0, 12.0)),
                    color: Color::srgba(1.0, 1.0, 1.0, 0.65),
                    ..default()
                },
                Transform::from_xyz(2.0, -14.0, -1.4),
            ));
        })
        .id();

    spawn_health_bar(commands, entity, position, 26.0, 25.0, true);
    entity
}

#[derive(Component, Default)]
struct EnemyPath {
    waypoints: Vec<Vec2>,
    next_waypoint: usize,
    target: Vec2,
    retry_timer: f32,
}

const PATH_REPATH_DISTANCE: f32 = 48.0;
const PATH_RETRY_INTERVAL: f32 = 0.4;
const WAYPOINT_REACHED_DISTANCE: f32 = 6.0;

impl EnemyPath {
    fn with_initial_jitter() -> Self {
        Self {
            retry_timer: fastrand::f32() * PATH_RETRY_INTERVAL,
            ..default()
        }
    }
}

fn refresh_enemy_path(
    path: &mut EnemyPath,
    navmesh: Option<&NavMesh>,
    start: Vec2,
    target: Vec2,
    dt: f32,
) {
    path.retry_timer = (path.retry_timer - dt).max(0.0);
    let route_exhausted = path.next_waypoint >= path.waypoints.len();
    let target_moved = path.target.distance_squared(target) >= PATH_REPATH_DISTANCE.powi(2);
    if path.retry_timer > 0.0 || (!route_exhausted && !target_moved) {
        return;
    }

    path.retry_timer = PATH_RETRY_INTERVAL;
    path.target = target;
    path.waypoints.clear();
    path.next_waypoint = 0;

    let Some(navmesh) = navmesh else {
        return;
    };
    let Some(route) = navmesh.transformed_path(start.extend(0.0), target.extend(0.0)) else {
        return;
    };

    path.waypoints = route
        .path
        .into_iter()
        .map(|point| point.truncate())
        .collect();
    if path.waypoints.len() > 1 {
        path.next_waypoint = 1;
    }
}

fn path_direction(path: &mut EnemyPath, position: Vec2) -> Option<Vec2> {
    while let Some(waypoint) = path.waypoints.get(path.next_waypoint).copied() {
        let delta = waypoint - position;
        if delta.length_squared() <= WAYPOINT_REACHED_DISTANCE.powi(2) {
            path.next_waypoint += 1;
        } else {
            return Some(delta.normalize_or_zero());
        }
    }
    None
}

/// 0=down 1=left 2=up 3=right, from a world-space aim angle.
fn dir_from_angle(angle: f32) -> usize {
    if angle.abs() < std::f32::consts::FRAC_PI_4 {
        3
    } else if angle > std::f32::consts::FRAC_PI_4 && angle < 3.0 * std::f32::consts::FRAC_PI_4 {
        2
    } else if angle < -std::f32::consts::FRAC_PI_4 && angle > -3.0 * std::f32::consts::FRAC_PI_4 {
        0
    } else {
        1
    }
}

fn spawn_edge_enemies(
    time: Res<Time>,
    mut commands: Commands,
    assets: Res<GameAssets>,
    arena: Res<Arena>,
    mut spawner: ResMut<EnemySpawner>,
    alive: Query<(), With<Enemy>>,
    player: Query<&Transform, With<Player>>,
) {
    if !spawner.enabled {
        return;
    }

    let Ok(player_transform) = player.single() else {
        return;
    };
    let player_position = player_transform.translation.xy();
    let alive_count = alive.iter().count();
    let dt = time.delta_secs();

    spawner.elapsed += dt;

    // ramp: interval shrinks toward the floor as the run goes on
    let ramp = (spawner.elapsed / 90.0).clamp(0.0, 1.0);
    let interval = spawner.interval + (spawner.min_interval - spawner.interval) * ramp;

    if !advance_wave_timer(&mut spawner.timer, dt, interval) {
        return;
    }
    let batch_size = spawn_batch_size(spawner.wave_size, alive_count, spawner.max_alive);
    if batch_size == 0 {
        return;
    }

    for _ in 0..batch_size {
        // Spawn on an edge, but never right on top of the player.
        let mut position = random_edge_point(&arena, 40.0);
        for _ in 0..6 {
            if position.distance(player_position) > 340.0 {
                break;
            }
            position = random_edge_point(&arena, 40.0);
        }

        let kind = if fastrand::f32() < 0.1 {
            EnemyKind::FloatingMonster
        } else {
            EnemyKind::MonsterSoldier
        };
        spawn_enemy(&mut commands, &assets, kind, position);
    }
}

fn advance_wave_timer(timer: &mut f32, dt: f32, interval: f32) -> bool {
    *timer -= dt;
    if *timer > 0.0 {
        return false;
    }

    *timer = interval;
    true
}

fn spawn_batch_size(wave_size: usize, alive_count: usize, max_alive: usize) -> usize {
    wave_size.min(max_alive.saturating_sub(alive_count))
}

fn snapshot_enemies(
    mut snapshot: ResMut<EnemySnapshot>,
    enemies: Query<(Entity, &Transform, &Collider), With<Enemy>>,
) {
    snapshot.list.clear();
    snapshot
        .list
        .extend(enemies.iter().map(|(entity, transform, collider)| {
            (entity, transform.translation.xy(), collider.radius())
        }));
}

fn effective_attack_distance(
    attack_range: f32,
    enemy_radius: f32,
    player_hurtbox: &Hurtbox,
    direction: Vec2,
) -> f32 {
    attack_range + enemy_radius + player_hurtbox.extent_along(direction)
}

#[allow(clippy::too_many_arguments)]
fn enemy_ai(
    time: Res<Time>,
    arena: Res<Arena>,
    snapshot: Res<EnemySnapshot>,
    player: Query<(Entity, &Transform, &Collider, &Hurtbox), (With<Player>, Without<Enemy>)>,
    navmeshes: Res<Assets<NavMesh>>,
    navmesh_entities: Query<(&ManagedNavMesh, &NavMeshStatus)>,
    mut enemies: Query<
        (
            Entity,
            &mut Transform,
            &mut Enemy,
            &mut WalkAnim,
            &mut EnemyAnimation,
            &Collider,
            &mut EnemyPath,
        ),
        With<Enemy>,
    >,
    statics: Query<(&Transform, &StaticCollider), Without<Enemy>>,
    mut static_colliders: Local<Vec<(Vec2, Collider)>>,
    mut damage: MessageWriter<Damage>,
    mut commands: Commands,
    assets: Res<GameAssets>,
    mut shake: ResMut<ScreenShake>,
) {
    let Ok((player_entity, player_transform, player_collider, player_hurtbox)) = player.single()
    else {
        return;
    };
    let player_position = player_transform.translation.xy();
    let dt = time.delta_secs();
    let navmesh = navmesh_entities.iter().find_map(|(managed, status)| {
        (*status == NavMeshStatus::Built)
            .then(|| navmeshes.get(managed))
            .flatten()
    });
    let list = &snapshot.list;
    static_colliders.clear();
    static_colliders.extend(
        statics
            .iter()
            .map(|(static_transform, collider)| (static_transform.translation.xy(), collider.0)),
    );

    for (entity, mut transform, mut enemy, mut walk, mut animation, collider, mut path) in
        &mut enemies
    {
        let position = transform.translation.xy();
        let radius = collider.radius();

        let to_player = player_position - position;
        let center_distance = to_player.length();
        let direction = to_player.normalize_or_zero();
        let attack_distance =
            effective_attack_distance(enemy.attack_range, radius, player_hurtbox, direction);
        let can_see = !line_blocked(position, player_position, static_colliders.iter().copied());

        let path_direction = if center_distance > attack_distance * 0.9 {
            refresh_enemy_path(&mut path, navmesh, position, player_position, dt);
            path_direction(&mut path, position)
        } else {
            None
        };

        // desired movement: close to attack range, else hold / strafe
        let mut desired = if center_distance > attack_distance * 0.9 {
            path_direction.unwrap_or(direction) * enemy.speed
        } else if enemy.ranged && center_distance < attack_distance * 0.6 {
            -direction * enemy.speed * 0.55
        } else {
            Vec2::ZERO
        };

        // separation from other enemies
        for &(other_entity, other_position, other_radius) in list {
            if other_entity == entity {
                continue;
            }
            let delta = position - other_position;
            let min_distance = radius + other_radius + 3.0;
            let distance_sq = delta.length_squared();
            if distance_sq < min_distance * min_distance && distance_sq > 0.0001 {
                let distance = distance_sq.sqrt();
                desired += delta / distance * (enemy.speed * 0.9 * (1.0 - distance / min_distance));
            }
        }

        // Keep the old steering fallback while the navmesh is building or if a path is unavailable.
        let mut steered = desired;
        if path_direction.is_none()
            && desired.length_squared() > 1.0
            && line_blocked(
                position,
                position + desired * 0.2,
                static_colliders.iter().copied(),
            )
        {
            let angle = desired.y.atan2(desired.x);
            let alt = [0.9, -0.9, 1.7, -1.7]
                .iter()
                .map(|&turn| Vec2::from_angle(angle + turn) * desired.length())
                .find(|candidate| {
                    !line_blocked(
                        position,
                        position + *candidate * 0.2,
                        static_colliders.iter().copied(),
                    )
                });
            if let Some(candidate) = alt {
                steered = candidate;
            } else {
                steered = Vec2::ZERO;
            }
        }

        let movement = steered + enemy.knockback_velocity;
        let mut next_position =
            move_circle_with_collisions(position, movement * dt, radius, &static_colliders);
        enemy.knockback_velocity *= (-ENEMY_KNOCKBACK_DECAY * dt).exp();

        for &(other_entity, other_position, other_radius) in list {
            if other_entity == entity {
                continue;
            }
            let delta = next_position - other_position;
            let min_distance = radius + other_radius;
            let distance_sq = delta.length_squared();
            if distance_sq < min_distance * min_distance && distance_sq > 0.0001 {
                let distance = distance_sq.sqrt();
                next_position += delta / distance * (min_distance - distance);
            }
        }

        // never stand inside the survivor: shove out to touching distance,
        // which still leaves melee well within its reach
        let delta = next_position - player_position;
        let min_distance = radius + player_collider.radius();
        let distance_sq = delta.length_squared();
        if distance_sq < min_distance * min_distance && distance_sq > 0.0001 {
            let distance = distance_sq.sqrt();
            next_position += delta / distance * (min_distance - distance);
        }

        let limit = arena.half - Vec2::splat(radius + 6.0);
        next_position.x = next_position.x.clamp(-limit.x, limit.x);
        next_position.y = next_position.y.clamp(-limit.y, limit.y);

        transform.translation.x = next_position.x;
        transform.translation.y = next_position.y;
        transform.translation.z = y_sort(next_position.y - ACTOR_SORT_OFFSET);

        // facing: aim at the player when engaged, else face movement
        let face_angle = if can_see && center_distance < enemy.attack_range * 1.4 {
            to_player.y.atan2(to_player.x)
        } else if movement.length_squared() > 1.0 {
            movement.y.atan2(movement.x)
        } else {
            to_player.y.atan2(to_player.x)
        };
        walk.dir = dir_from_angle(face_angle);

        let moving = movement.length_squared() > 100.0;
        if enemy.kind == EnemyKind::MonsterSoldier {
            if animation.state == EnemyAnimationState::Attacking {
                animation.elapsed += dt;
                if animation.elapsed
                    >= MONSTER_ATTACK_FRAME_STEP * MONSTER_ATTACK_FRAME_COUNT as f32
                {
                    animation.state = if moving {
                        EnemyAnimationState::Walking
                    } else {
                        EnemyAnimationState::Idle
                    };
                    animation.elapsed = 0.0;
                }
            } else {
                let next_state = if moving {
                    EnemyAnimationState::Walking
                } else {
                    EnemyAnimationState::Idle
                };
                if animation.state != next_state {
                    animation.state = next_state;
                    animation.elapsed = 0.0;
                } else {
                    animation.elapsed += dt;
                }
            }
        } else {
            let was_moving = walk.moving;
            walk.moving = moving;
            if moving {
                if !was_moving {
                    walk.timer = 0.0;
                    walk.frame = 0;
                }
                walk.timer += dt;
                if walk.timer >= FLOATING_MONSTER_MOVE_FRAME_STEP {
                    walk.timer %= FLOATING_MONSTER_MOVE_FRAME_STEP;
                    walk.frame = (walk.frame + 1) % FLOATING_MONSTER_MOVE_FRAMES;
                }
            } else {
                if was_moving {
                    walk.timer = 0.0;
                    walk.frame = 0;
                }
                walk.timer += dt;
                if walk.timer >= FLOATING_MONSTER_IDLE_FRAME_STEP {
                    walk.timer %= FLOATING_MONSTER_IDLE_FRAME_STEP;
                    walk.frame = (walk.frame + 1) % FLOATING_MONSTER_IDLE_FRAMES;
                }
            }
        }

        // attack
        enemy.attack_cooldown -= dt;
        if enemy.attack_cooldown > 0.0 {
            continue;
        }

        if enemy.ranged {
            if !can_see || center_distance > attack_distance {
                continue;
            }
            enemy.attack_cooldown = enemy.attack_interval;
            fire_floating_monster(
                &mut commands,
                &assets,
                position,
                face_angle,
                enemy.damage,
                enemy.bullet_speed,
                enemy.muzzle_offset,
                enemy.attack_range,
                &mut shake,
            );
        } else {
            if center_distance > attack_distance {
                continue;
            }
            if enemy.kind == EnemyKind::MonsterSoldier {
                animation.state = EnemyAnimationState::Attacking;
                animation.elapsed = 0.0;
            }
            enemy.attack_cooldown = enemy.attack_interval;
            damage.write(Damage {
                target: player_entity,
                amount: enemy.damage,
            });
            shake.add(0.06);
            spawn_burst(
                &mut commands,
                &assets,
                player_position,
                Color::srgb(0.85, 0.2, 0.16),
                5,
                130.0,
                4.0,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fire_floating_monster(
    commands: &mut Commands,
    assets: &GameAssets,
    position: Vec2,
    angle: f32,
    damage: f32,
    speed: f32,
    muzzle_offset: f32,
    range: f32,
    shake: &mut ScreenShake,
) {
    let spread = (fastrand::f32() - 0.5) * 0.07;
    let shot_angle = angle + spread;
    let direction = Vec2::from_angle(shot_angle);
    let muzzle = position + direction * muzzle_offset;

    commands.spawn((
        Sprite {
            image: assets.blast_sprite_sheet.clone(),
            texture_atlas: Some(TextureAtlas {
                layout: assets.blast_sprite_atlas.clone(),
                index: 0,
            }),
            custom_size: Some(Vec2::splat(18.0)),
            ..default()
        },
        Transform::from_xyz(muzzle.x, muzzle.y, Z_BRIGHT)
            .with_rotation(Quat::from_rotation_z(shot_angle)),
        BlastProjectile,
        BlastAnimation::default(),
        Velocity(direction * speed),
        Bullet {
            damage,
            radius: 7.0,
            knockback: 0.0,
            friendly: false,
        },
        Lifetime(range / speed),
        DespawnOnExit(GameState::Playing),
    ));
    shake.add(0.02);
}

fn animate_enemies(
    assets: Res<GameAssets>,
    mut enemies: Query<(
        &Enemy,
        &WalkAnim,
        &EnemyAnimation,
        &mut Sprite,
        &mut Transform,
    )>,
) {
    for (enemy, walk, animation, mut sprite, mut transform) in &mut enemies {
        match enemy.kind {
            EnemyKind::FloatingMonster => {
                sprite.image = assets.floating_monster_body_sheet.clone();
                if let Some(atlas) = &mut sprite.texture_atlas {
                    atlas.index = floating_monster_atlas_index(walk.moving, walk.frame);
                }
                sprite.custom_size = Some(Vec2::splat(32.0));
                sprite.flip_x = walk.dir == 1;
            }
            EnemyKind::MonsterSoldier => {
                let frame = monster_atlas_index(animation.state, animation.elapsed);
                sprite.image = assets.monster_body_sheet.clone();
                if let Some(atlas) = &mut sprite.texture_atlas {
                    atlas.index = frame;
                }
                sprite.custom_size = Some(Vec2::splat(32.0));
                sprite.flip_x = walk.dir == 1;
            }
        }
        transform.translation.z = y_sort(transform.translation.y - ACTOR_SORT_OFFSET);
    }
}

#[cfg(test)]
#[path = "../tests/unit/enemy.rs"]
mod tests;
