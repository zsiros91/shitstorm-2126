use crate::arena::{ACTOR_SORT_OFFSET, Arena, Z_BRIGHT, y_sort};
use crate::assets::GameAssets;
use crate::collision::{Collider, StaticColliders, move_circle_with_collisions};
use crate::combat::{
    BlastProjectile, Bullet, Damage, Dead, Health, HitFlash, Hurtbox, Lifetime, ProjectileKind,
    ProjectileVisual, Velocity,
};
use crate::fx::{BlastAnimation, FxEvent, FxOutbox, ScreenShake, spawn_burst, spawn_dust};
use crate::healthbar::spawn_health_bar;
use crate::player::{Player, WalkAnim};
use crate::session::authority_active;
use crate::spatial::SpatialGrid;
use crate::states::{GameSet, GameState};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use vleue_navigator::prelude::{ManagedNavMesh, NavMesh, NavMeshStatus};

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnemyKind {
    /// Floating ranged monster that fires animated blasts.
    FloatingMonster,
    /// Melee soldier that closes distance and attacks.
    MonsterSoldier,
}

impl EnemyKind {
    fn knockback_resistance(self) -> f32 {
        match self {
            Self::FloatingMonster => 0.9,
            Self::MonsterSoldier => 1.0,
        }
    }

    fn max_knockback_speed(self) -> f32 {
        match self {
            Self::FloatingMonster => 460.0,
            Self::MonsterSoldier => 500.0,
        }
    }

    fn knockback_friction(self) -> f32 {
        match self {
            Self::FloatingMonster => 1700.0,
            Self::MonsterSoldier => 1300.0,
        }
    }

    fn stagger_seconds(self) -> f32 {
        match self {
            Self::FloatingMonster => 0.09,
            Self::MonsterSoldier => 0.12,
        }
    }

    fn stagger_immunity(self) -> f32 {
        match self {
            Self::FloatingMonster => 0.15,
            Self::MonsterSoldier => 0.13,
        }
    }
}

#[derive(Component, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct EnemyVisual {
    pub kind: EnemyKind,
    pub moving: bool,
    pub dir: usize,
    pub attacking: bool,
    pub flinch: f32,
}

impl EnemyVisual {
    fn idle(kind: EnemyKind) -> Self {
        Self {
            kind,
            moving: false,
            dir: 0,
            attacking: false,
            flinch: 0.0,
        }
    }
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
const ENEMY_FLINCH_DURATION: f32 = 0.12;
const ENEMY_FLINCH_FULL_SPEED: f32 = 280.0;
const ENEMY_WALL_DUST_SPEED: f32 = 160.0;
const ENEMY_BODY_SIZE: f32 = 32.0;

pub(crate) fn enemy_sprite_size(flinch: f32) -> Vec2 {
    let flinch = flinch.clamp(0.0, 1.0);
    Vec2::new(
        ENEMY_BODY_SIZE * (1.0 + 0.12 * flinch),
        ENEMY_BODY_SIZE * (1.0 - 0.09 * flinch),
    )
}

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

pub(crate) fn enemy_atlas_index_for_visual(
    visual: &EnemyVisual,
    walk_frame: usize,
    elapsed: f32,
) -> usize {
    match visual.kind {
        EnemyKind::FloatingMonster => floating_monster_atlas_index(visual.moving, walk_frame),
        EnemyKind::MonsterSoldier => {
            let state = if visual.attacking {
                EnemyAnimationState::Attacking
            } else if visual.moving {
                EnemyAnimationState::Walking
            } else {
                EnemyAnimationState::Idle
            };
            monster_atlas_index(state, elapsed)
        }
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
    pub stagger_timer: f32,
    pub stagger_cooldown: f32,
    pub hit_flinch: f32,
}

impl Enemy {
    pub fn apply_knockback(&mut self, impulse: Vec2) -> f32 {
        let effective = impulse / self.kind.knockback_resistance();
        let speed = effective.length();
        if speed > 0.0 && self.stagger_cooldown <= 0.0 {
            let stagger = self.kind.stagger_seconds();
            self.stagger_timer = stagger;
            self.stagger_cooldown = stagger + self.kind.stagger_immunity();
        }
        self.knockback_velocity =
            (self.knockback_velocity + effective).clamp_length_max(self.kind.max_knockback_speed());
        if speed > 0.0 {
            self.hit_flinch = self
                .hit_flinch
                .max((speed / ENEMY_FLINCH_FULL_SPEED).clamp(0.35, 1.0));
        }
        speed
    }

    pub fn tick_knockback(&mut self, dt: f32) {
        let speed = self.knockback_velocity.length();
        let friction = self.kind.knockback_friction() * dt;
        if speed > 0.0 {
            if speed <= friction {
                self.knockback_velocity = Vec2::ZERO;
            } else {
                self.knockback_velocity *= (speed - friction) / speed;
            }
        }
        self.stagger_timer = (self.stagger_timer - dt).max(0.0);
        self.stagger_cooldown = (self.stagger_cooldown - dt).max(0.0);
        self.hit_flinch = (self.hit_flinch - dt / ENEMY_FLINCH_DURATION).max(0.0);
    }
}

/// Enemies bucketed by position at the start of each AI pass, so separation only
/// looks at neighbours instead of every other enemy.
#[derive(Resource, Default)]
pub struct EnemySnapshot {
    grid: SpatialGrid,
}

pub struct EnemyPlugin;

impl Plugin for EnemyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EnemySnapshot>().add_systems(
            Update,
            (
                report_navmesh_status,
                snapshot_enemies,
                enemy_ai,
                sync_enemy_visuals,
                animate_enemies,
            )
                .chain()
                .in_set(GameSet::Ai)
                .run_if(authority_active),
        );
    }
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
                stagger_timer: 0.0,
                stagger_cooldown: 0.0,
                hit_flinch: 0.0,
            },
            Health::new(base_hp),
            Collider::circle(radius),
            HitFlash::default(),
            WalkAnim::default(),
            EnemyVisual::idle(kind),
            EnemyAnimation::default(),
            EnemyPath::with_initial_jitter(),
            EnemySight::with_initial_jitter(),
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
/// Extra slack on top of an enemy's radius and step when looking up nearby walls.
const COLLISION_QUERY_MARGIN: f32 = 8.0;
const SEPARATION_MARGIN: f32 = 3.0;
const SIGHT_REFRESH_SECONDS: f32 = 0.15;

/// Cached line of sight to the target. Walls never move, so refreshing a few times a
/// second (staggered per enemy) is indistinguishable from checking every frame.
#[derive(Component)]
struct EnemySight {
    visible: bool,
    timer: f32,
}

impl EnemySight {
    fn with_initial_jitter() -> Self {
        Self {
            visible: false,
            timer: fastrand::f32() * SIGHT_REFRESH_SECONDS,
        }
    }

    /// Returns whether the target is visible, running `check` only when the cache is stale.
    fn refresh(&mut self, dt: f32, check: impl FnOnce() -> bool) -> bool {
        self.timer -= dt;
        if self.timer <= 0.0 {
            self.timer = SIGHT_REFRESH_SECONDS;
            self.visible = check();
        }
        self.visible
    }
}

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

fn snapshot_enemies(
    mut snapshot: ResMut<EnemySnapshot>,
    enemies: Query<(Entity, &Transform, &Collider), With<Enemy>>,
) {
    snapshot.grid.clear();
    for (entity, transform, collider) in &enemies {
        snapshot
            .grid
            .insert(Some(entity), transform.translation.xy(), *collider);
    }
}

fn effective_attack_distance(
    attack_range: f32,
    enemy_radius: f32,
    player_hurtbox: &Hurtbox,
    direction: Vec2,
) -> f32 {
    attack_range + enemy_radius + player_hurtbox.extent_along(direction)
}

fn enemy_ai(
    time: Res<Time>,
    arena: Res<Arena>,
    snapshot: Res<EnemySnapshot>,
    players: Query<
        (Entity, &Transform, &Collider, &Hurtbox),
        (With<Player>, Without<Enemy>, Without<Dead>),
    >,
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
            &mut EnemySight,
        ),
        With<Enemy>,
    >,
    colliders: Res<StaticColliders>,
    mut nearby: Local<Vec<(Vec2, Collider)>>,
    mut damage: MessageWriter<Damage>,
    mut commands: Commands,
    assets: Res<GameAssets>,
    mut shake: ResMut<ScreenShake>,
    mut fx: ResMut<FxOutbox>,
) {
    if players.is_empty() {
        return;
    }
    let dt = time.delta_secs();
    let navmesh = navmesh_entities.iter().find_map(|(managed, status)| {
        (*status == NavMeshStatus::Built)
            .then(|| navmeshes.get(managed))
            .flatten()
    });
    let neighbours = &snapshot.grid;

    for (
        entity,
        mut transform,
        mut enemy,
        mut walk,
        mut animation,
        collider,
        mut path,
        mut sight,
    ) in &mut enemies
    {
        let position = transform.translation.xy();
        let radius = collider.radius();
        let staggered = enemy.stagger_timer > 0.0;
        let Some((player_entity, player_transform, player_collider, player_hurtbox)) = players
            .iter()
            .min_by(|(_, left, _, _), (_, right, _, _)| {
                left.translation
                    .xy()
                    .distance_squared(position)
                    .total_cmp(&right.translation.xy().distance_squared(position))
            })
            .map(|(entity, transform, collider, hurtbox)| {
                (entity, *transform, *collider, *hurtbox)
            })
        else {
            return;
        };
        let player_position = player_transform.translation.xy();

        let to_player = player_position - position;
        let center_distance = to_player.length();
        let direction = to_player.normalize_or_zero();
        let attack_distance =
            effective_attack_distance(enemy.attack_range, radius, &player_hurtbox, direction);
        let can_see = sight.refresh(dt, || !colliders.line_blocked(position, player_position));

        let path_direction = if !staggered && center_distance > attack_distance * 0.9 {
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
        neighbours.for_circle_candidates(position, radius + SEPARATION_MARGIN, |other| {
            if other.entity == Some(entity) {
                return;
            }
            let delta = position - other.position;
            let min_distance = radius + other.collider.radius() + SEPARATION_MARGIN;
            let distance_sq = delta.length_squared();
            if distance_sq < min_distance * min_distance && distance_sq > 0.0001 {
                let distance = distance_sq.sqrt();
                desired += delta / distance * (enemy.speed * 0.9 * (1.0 - distance / min_distance));
            }
        });

        // Keep the old steering fallback while the navmesh is building or if a path is unavailable.
        let mut steered = if staggered { Vec2::ZERO } else { desired };
        if !staggered
            && path_direction.is_none()
            && desired.length_squared() > 1.0
            && colliders.line_blocked(position, position + desired * 0.2)
        {
            let angle = desired.y.atan2(desired.x);
            let alt = [0.9, -0.9, 1.7, -1.7]
                .iter()
                .map(|&turn| Vec2::from_angle(angle + turn) * desired.length())
                .find(|candidate| !colliders.line_blocked(position, position + *candidate * 0.2));
            if let Some(candidate) = alt {
                steered = candidate;
            } else {
                steered = Vec2::ZERO;
            }
        }

        let movement = if staggered {
            enemy.knockback_velocity
        } else {
            steered + enemy.knockback_velocity
        };
        let displacement = movement * dt;
        let intended_position = position + displacement;
        colliders.collect_near(
            position,
            radius + displacement.length() + COLLISION_QUERY_MARGIN,
            &mut nearby,
        );
        let mut next_position =
            move_circle_with_collisions(position, displacement, radius, &nearby);
        let blocked = intended_position - next_position;
        if blocked.length_squared() > 0.0001 {
            let wall_normal = blocked.normalize();
            let into_wall = enemy.knockback_velocity.dot(wall_normal);
            if into_wall > 0.0 {
                enemy.knockback_velocity -= wall_normal * into_wall;
                if enemy.kind == EnemyKind::MonsterSoldier && into_wall >= ENEMY_WALL_DUST_SPEED {
                    let dust_position = position - Vec2::Y * 10.0;
                    spawn_dust(&mut commands, &assets, dust_position);
                    fx.add(FxEvent::dust(dust_position));
                }
            }
        }
        enemy.tick_knockback(dt);

        let resolve_from = next_position;
        neighbours.for_circle_candidates(resolve_from, radius, |other| {
            if other.entity == Some(entity) {
                return;
            }
            let delta = next_position - other.position;
            let min_distance = radius + other.collider.radius();
            let distance_sq = delta.length_squared();
            if distance_sq < min_distance * min_distance && distance_sq > 0.0001 {
                let distance = distance_sq.sqrt();
                next_position += delta / distance * (min_distance - distance);
            }
        });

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

        let moving = !staggered && steered.length_squared() > 100.0;
        if enemy.kind == EnemyKind::MonsterSoldier {
            if staggered {
                if animation.state != EnemyAnimationState::Idle {
                    animation.state = EnemyAnimationState::Idle;
                    animation.elapsed = 0.0;
                } else {
                    animation.elapsed += dt;
                }
            } else if animation.state == EnemyAnimationState::Attacking {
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
        if enemy.attack_cooldown > 0.0 || staggered {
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
                &mut fx,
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
                direction,
            });
            shake.add(0.06);
            let color = Color::srgb(0.85, 0.2, 0.16);
            spawn_burst(
                &mut commands,
                &assets,
                player_position,
                color,
                5,
                130.0,
                4.0,
            );
            fx.add(FxEvent::burst(player_position, color, 5, 130.0, 4.0));
            fx.add(FxEvent::shake(0.06));
        }
    }
}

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
    fx: &mut FxOutbox,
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
        ProjectileVisual {
            kind: ProjectileKind::Blast,
        },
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
    fx.add(FxEvent::shake(0.02));
}

fn sync_enemy_visuals(mut enemies: Query<(&Enemy, &WalkAnim, &EnemyAnimation, &mut EnemyVisual)>) {
    for (enemy, walk, animation, mut visual) in &mut enemies {
        visual.kind = enemy.kind;
        visual.dir = walk.dir;
        visual.moving = match enemy.kind {
            EnemyKind::FloatingMonster => walk.moving,
            EnemyKind::MonsterSoldier => animation.state == EnemyAnimationState::Walking,
        };
        visual.attacking = animation.state == EnemyAnimationState::Attacking;
        visual.flinch = enemy.hit_flinch;
    }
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
        let sprite_size = enemy_sprite_size(enemy.hit_flinch);
        match enemy.kind {
            EnemyKind::FloatingMonster => {
                sprite.image = assets.floating_monster_body_sheet.clone();
                if let Some(atlas) = &mut sprite.texture_atlas {
                    atlas.index = floating_monster_atlas_index(walk.moving, walk.frame);
                }
                sprite.custom_size = Some(sprite_size);
                sprite.flip_x = walk.dir == 1;
            }
            EnemyKind::MonsterSoldier => {
                let frame = monster_atlas_index(animation.state, animation.elapsed);
                sprite.image = assets.monster_body_sheet.clone();
                if let Some(atlas) = &mut sprite.texture_atlas {
                    atlas.index = frame;
                }
                sprite.custom_size = Some(sprite_size);
                sprite.flip_x = walk.dir == 1;
            }
        }
        transform.translation.z = y_sort(transform.translation.y - ACTOR_SORT_OFFSET);
    }
}

#[cfg(test)]
#[path = "../tests/unit/enemy.rs"]
mod tests;
