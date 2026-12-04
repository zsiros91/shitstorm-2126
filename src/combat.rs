use bevy::prelude::*;

use crate::arena::{Arena, Z_BRIGHT};
use crate::collision::{Collider, StaticCollider, segment_aabb_toi, segment_circle_toi};
use crate::debug::DebugFlags;
use crate::enemy::Enemy;
use crate::fx::{FadeOut, ScreenShake, spawn_blood, spawn_impact};
use crate::player::Player;
use crate::states::{GameSet, GameState, Paused, gameplay_active};
use std::collections::HashMap;

const PROJECTILE_GRID_CELL_SIZE: f32 = 64.0;
pub const BULLET_SPRITE_SIZE: Vec2 = Vec2::new(20.0, 3.5);

#[derive(Component, Clone, Copy, Debug)]
pub struct Health {
    pub current: f32,
    pub max: f32,
}

impl Health {
    pub fn new(max: f32) -> Self {
        Self { current: max, max }
    }

    pub fn fraction(&self) -> f32 {
        if self.max <= 0.0 {
            0.0
        } else {
            (self.current / self.max).clamp(0.0, 1.0)
        }
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct HitFlash {
    pub timer: f32,
    pub base: Color,
}

impl Default for HitFlash {
    fn default() -> Self {
        Self {
            timer: 0.0,
            base: Color::WHITE,
        }
    }
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Velocity(pub Vec2);

#[derive(Component, Clone, Copy, Debug)]
pub struct Lifetime(pub f32);

#[derive(Component, Clone, Copy, Debug)]
pub struct Bullet {
    pub damage: f32,
    pub radius: f32,
    /// `true` for player rounds (hit enemies), `false` for enemy rounds.
    pub friendly: bool,
}

/// Damage-receiving shape, independent of an entity's movement collider.
#[derive(Component, Clone, Copy, Debug)]
pub struct Hurtbox(pub Collider);

impl Hurtbox {
    pub fn extent_along(&self, direction: Vec2) -> f32 {
        let direction = direction.normalize_or_zero();
        match self.0 {
            Collider::Circle { radius } => radius,
            Collider::Aabb { half } => direction.abs().dot(half),
        }
    }
}

#[derive(Message, Debug)]
pub struct Damage {
    pub target: Entity,
    pub amount: f32,
}

#[derive(Clone, Copy)]
struct SpatialEntry {
    entity: Option<Entity>,
    position: Vec2,
    collider: Collider,
}

#[derive(Default)]
struct SpatialGrid {
    cells: HashMap<IVec2, Vec<usize>>,
    entries: Vec<SpatialEntry>,
    max_extent: Vec2,
}

impl SpatialGrid {
    fn clear(&mut self) {
        self.entries.clear();
        self.max_extent = Vec2::ZERO;
        for entries in self.cells.values_mut() {
            entries.clear();
        }
    }

    fn insert(&mut self, entity: Option<Entity>, position: Vec2, collider: Collider) {
        let index = self.entries.len();
        let extent = collider_half_extent(collider);
        self.max_extent = self.max_extent.max(extent);
        self.entries.push(SpatialEntry {
            entity,
            position,
            collider,
        });
        self.cells
            .entry(spatial_cell(position))
            .or_default()
            .push(index);
    }

    fn for_segment_candidates(
        &self,
        start: Vec2,
        end: Vec2,
        projectile_radius: f32,
        mut visit: impl FnMut(&SpatialEntry),
    ) {
        let padding = self.max_extent + Vec2::splat(projectile_radius);
        let min = start.min(end) - padding;
        let max = start.max(end) + padding;
        let min_cell = spatial_cell(min);
        let max_cell = spatial_cell(max);

        for y in min_cell.y..=max_cell.y {
            for x in min_cell.x..=max_cell.x {
                if let Some(indices) = self.cells.get(&IVec2::new(x, y)) {
                    for &index in indices {
                        visit(&self.entries[index]);
                    }
                }
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct ProjectileSpatialIndex {
    obstacles: SpatialGrid,
    enemies: SpatialGrid,
    players: SpatialGrid,
}

fn spatial_cell(position: Vec2) -> IVec2 {
    IVec2::new(
        (position.x / PROJECTILE_GRID_CELL_SIZE).floor() as i32,
        (position.y / PROJECTILE_GRID_CELL_SIZE).floor() as i32,
    )
}

fn collider_half_extent(collider: Collider) -> Vec2 {
    match collider {
        Collider::Circle { radius } => Vec2::splat(radius),
        Collider::Aabb { half } => half,
    }
}

#[derive(Message, Debug)]
pub struct EnemyKilled {
    pub position: Vec2,
}

#[derive(Message, Debug)]
pub struct PlayerDied;

pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Damage>()
            .add_message::<EnemyKilled>()
            .add_message::<PlayerDied>()
            .add_systems(
                Update,
                (
                    bullet_collision,
                    apply_damage,
                    handle_game_over,
                    move_bullets,
                    tick_hit_flash,
                )
                    .chain()
                    .in_set(GameSet::Combat)
                    .run_if(gameplay_active),
            );
    }
}

pub fn bullet_collision(
    time: Res<Time>,
    mut commands: Commands,
    assets: Res<crate::assets::GameAssets>,
    bullets: Query<(Entity, &Transform, &Velocity, &Bullet)>,
    enemies: Query<(Entity, &Transform, &Collider), With<Enemy>>,
    players: Query<(Entity, &Transform, &Hurtbox), (With<Player>, Without<Bullet>)>,
    statics: Query<
        (&Transform, &StaticCollider),
        (Without<Enemy>, Without<Player>, Without<Bullet>),
    >,
    mut spatial_index: Local<ProjectileSpatialIndex>,
    mut damage: MessageWriter<Damage>,
    mut shake: ResMut<ScreenShake>,
) {
    let dt = time.delta_secs();

    spatial_index.obstacles.clear();
    for (transform, collider) in &statics {
        spatial_index
            .obstacles
            .insert(None, transform.translation.xy(), collider.0);
    }
    spatial_index.enemies.clear();
    for (entity, transform, collider) in &enemies {
        spatial_index
            .enemies
            .insert(Some(entity), transform.translation.xy(), *collider);
    }
    spatial_index.players.clear();
    for (entity, transform, hurtbox) in &players {
        spatial_index
            .players
            .insert(Some(entity), transform.translation.xy(), hurtbox.0);
    }

    for (bullet_entity, bullet_tf, velocity, bullet) in &bullets {
        let start = bullet_tf.translation.xy();
        let end = start + velocity.0 * dt;

        let mut nearest_obstacle = None;
        spatial_index
            .obstacles
            .for_segment_candidates(start, end, bullet.radius, |obstacle| {
                let hit_t = match obstacle.collider {
                    Collider::Circle { radius } => {
                        segment_circle_toi(start, end, obstacle.position, radius + bullet.radius)
                    }
                    Collider::Aabb { half } => segment_aabb_toi(
                        start,
                        end,
                        obstacle.position,
                        half + Vec2::splat(bullet.radius),
                    ),
                };
                if let Some(hit_t) = hit_t {
                    if nearest_obstacle.map_or(true, |nearest| hit_t < nearest) {
                        nearest_obstacle = Some(hit_t);
                    }
                }
            });

        let mut nearest_target = None;
        if bullet.friendly {
            spatial_index
                .enemies
                .for_segment_candidates(start, end, bullet.radius, |target| {
                    let radius = target.collider.radius() + bullet.radius;
                    if let Some(hit_t) = segment_circle_toi(start, end, target.position, radius) {
                        if let Some(entity) = target.entity
                            && nearest_target.map_or(true, |(nearest, _)| hit_t < nearest)
                        {
                            nearest_target = Some((hit_t, entity));
                        }
                    }
                });
        } else {
            spatial_index
                .players
                .for_segment_candidates(start, end, bullet.radius, |target| {
                    if let Some(hit_t) = segment_hurtbox_toi(
                        start,
                        end,
                        target.position,
                        Hurtbox(target.collider),
                        bullet.radius,
                    ) {
                        if let Some(entity) = target.entity
                            && nearest_target.map_or(true, |(nearest, _)| hit_t < nearest)
                        {
                            nearest_target = Some((hit_t, entity));
                        }
                    }
                });
        }

        if let Some((hit_t, target)) = nearest_target
            .filter(|(target_t, _)| target_precedes_obstacle(*target_t, nearest_obstacle))
        {
            damage.write(Damage {
                target,
                amount: bullet.damage,
            });
            if bullet.friendly {
                let point = start.lerp(end, hit_t);
                spawn_impact(&mut commands, &assets, point);
                spawn_hit_marker(&mut commands, &assets, point);
                shake.add(0.02);
            } else {
                shake.add(0.06);
            }
            commands.entity(bullet_entity).despawn();
        } else if let Some(hit_t) = nearest_obstacle {
            spawn_impact(&mut commands, &assets, start.lerp(end, hit_t));
            commands.entity(bullet_entity).despawn();
        }
    }
}

fn segment_hurtbox_toi(
    start: Vec2,
    end: Vec2,
    center: Vec2,
    hurtbox: Hurtbox,
    projectile_radius: f32,
) -> Option<f32> {
    match hurtbox.0 {
        Collider::Circle { radius } => {
            segment_circle_toi(start, end, center, radius + projectile_radius)
        }
        Collider::Aabb { half } => {
            segment_aabb_toi(start, end, center, half + Vec2::splat(projectile_radius))
        }
    }
}

fn target_precedes_obstacle(target_t: f32, obstacle_t: Option<f32>) -> bool {
    obstacle_t.map_or(true, |obstacle_t| target_t < obstacle_t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projectile_does_not_hit_target_behind_obstacle() {
        assert!(!target_precedes_obstacle(0.8, Some(0.3)));
        assert!(target_precedes_obstacle(0.2, Some(0.3)));
        assert!(target_precedes_obstacle(0.2, None));
        assert!(!target_precedes_obstacle(0.3, Some(0.3)));
    }

    #[test]
    fn spatial_grid_finds_colliders_across_cell_boundaries_only_near_the_segment() {
        let mut grid = SpatialGrid::default();
        grid.insert(None, Vec2::new(67.0, 0.0), Collider::circle(5.0));
        grid.insert(None, Vec2::new(200.0, 0.0), Collider::circle(5.0));

        let mut candidates = Vec::new();
        grid.for_segment_candidates(Vec2::new(58.0, 0.0), Vec2::new(63.0, 0.0), 1.0, |entry| {
            candidates.push(entry.position)
        });

        assert_eq!(candidates, vec![Vec2::new(67.0, 0.0)]);
    }

    #[test]
    fn player_hurtbox_uses_torso_bounds_for_projectiles() {
        let hurtbox = Hurtbox(Collider::aabb(Vec2::new(5.0, 9.0)));
        assert!(
            segment_hurtbox_toi(
                Vec2::new(-20.0, 0.0),
                Vec2::new(20.0, 0.0),
                Vec2::ZERO,
                hurtbox,
                1.0,
            )
            .is_some()
        );
        assert!(
            segment_hurtbox_toi(
                Vec2::new(-20.0, 10.1),
                Vec2::new(20.0, 10.1),
                Vec2::ZERO,
                hurtbox,
                1.0,
            )
            .is_none()
        );
    }
}

fn apply_damage(
    mut damage_messages: MessageReader<Damage>,
    mut commands: Commands,
    assets: Res<crate::assets::GameAssets>,
    mut healths: Query<
        (
            &mut Health,
            &mut HitFlash,
            &Transform,
            Option<&Enemy>,
            Option<&Player>,
        ),
        Without<StaticCollider>,
    >,
    mut killed: MessageWriter<EnemyKilled>,
    mut player_died: MessageWriter<PlayerDied>,
    mut shake: ResMut<ScreenShake>,
    debug: Option<Res<DebugFlags>>,
) {
    for message in damage_messages.read() {
        let Ok((mut health, mut flash, transform, enemy, player)) = healths.get_mut(message.target)
        else {
            continue;
        };

        if health.current <= 0.0 {
            continue;
        }

        if player.is_some() && debug.as_ref().map(|d| d.god_mode).unwrap_or(false) {
            continue;
        }

        health.current = (health.current - message.amount).max(0.0);
        flash.timer = 0.1;

        if health.current > 0.0 {
            continue;
        }

        let position = transform.translation.xy();
        if enemy.is_some() {
            killed.write(EnemyKilled { position });
            spawn_blood(&mut commands, &assets, position);
            shake.add(0.1);
            commands.entity(message.target).despawn();
        } else if player.is_some() {
            player_died.write(PlayerDied);
            spawn_blood(&mut commands, &assets, position);
            shake.add(0.7);
            commands.entity(message.target).despawn();
        } else {
            commands.entity(message.target).despawn();
        }
    }
}

fn handle_game_over(
    mut died: MessageReader<PlayerDied>,
    mut next_state: ResMut<NextState<GameState>>,
    mut paused: ResMut<Paused>,
) {
    let mut over = false;
    for _ in died.read() {
        over = true;
    }
    if over {
        paused.0 = false;
        next_state.set(GameState::GameOver);
    }
}

fn move_bullets(
    time: Res<Time>,
    mut commands: Commands,
    arena: Res<Arena>,
    mut bullets: Query<(Entity, &mut Transform, &Velocity, &mut Lifetime)>,
) {
    let dt = time.delta_secs();

    for (entity, mut transform, velocity, mut lifetime) in &mut bullets {
        transform.translation.x += velocity.0.x * dt;
        transform.translation.y += velocity.0.y * dt;
        lifetime.0 -= dt;

        let position = transform.translation.xy();
        if lifetime.0 <= 0.0
            || position.x.abs() > arena.half.x + 80.0
            || position.y.abs() > arena.half.y + 80.0
        {
            commands.entity(entity).despawn();
        }
    }
}

fn tick_hit_flash(time: Res<Time>, mut flashes: Query<(&mut HitFlash, &mut Sprite)>) {
    for (mut flash, mut sprite) in &mut flashes {
        if flash.timer <= 0.0 {
            continue;
        }

        flash.timer -= time.delta_secs();
        if flash.timer <= 0.0 {
            sprite.color = flash.base;
        } else {
            sprite.color = Color::srgb(1.0, 0.42, 0.32);
        }
    }
}

/// Brief hit confirmation tick shown where a player round landed.
fn spawn_hit_marker(commands: &mut Commands, assets: &crate::assets::GameAssets, position: Vec2) {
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
