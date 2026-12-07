use bevy::prelude::*;

use crate::arena::{Arena, Z_BRIGHT};
use crate::collision::{Collider, StaticCollider, segment_aabb_toi, segment_circle_toi};
use crate::debug::DebugFlags;
use crate::enemy::Enemy;
use crate::fx::{FadeOut, ScreenShake, spawn_blood, spawn_burst, spawn_impact};
use crate::player::Player;
use crate::states::{GameSet, GameState, Paused, gameplay_active};
use crate::turret::Turret;
use std::collections::HashMap;

const PROJECTILE_GRID_CELL_SIZE: f32 = 64.0;
const BLAST_EXPLOSION_RADIUS: f32 = 32.0;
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
    pub knockback: f32,
    /// Friendly rounds hit enemies and turrets, and can intercept hostile blasts.
    pub friendly: bool,
}

#[derive(Component, Debug)]
pub struct BulletPenetration {
    remaining: u8,
    damage_scale: f32,
    hit_targets: Vec<Entity>,
}

impl BulletPenetration {
    pub(crate) fn new(additional_targets: u8) -> Self {
        Self {
            remaining: additional_targets,
            damage_scale: 1.0,
            hit_targets: Vec::new(),
        }
    }

    fn has_hit(&self, target: Entity) -> bool {
        self.hit_targets.contains(&target)
    }

    fn damage_scale(&self) -> f32 {
        self.damage_scale
    }

    fn continue_after_hit(&mut self, target: Entity) -> bool {
        if self.remaining == 0 || self.has_hit(target) {
            return false;
        }

        self.hit_targets.push(target);
        self.remaining -= 1;
        self.damage_scale *= BULLET_PENETRATION_DAMAGE_SCALE;
        true
    }
}

const BULLET_PENETRATION_DAMAGE_SCALE: f32 = 0.7;

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct BlastProjectile;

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

#[derive(Clone, Copy)]
enum ProjectileTarget {
    Damageable(Entity),
    Blast(Entity),
    Turret(Entity),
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
    turrets: SpatialGrid,
    blasts: SpatialGrid,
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
pub struct BlastDetonated {
    pub entity: Entity,
    pub position: Vec2,
}

#[derive(Message, Debug)]
pub struct PlayerDied;

pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Damage>()
            .add_message::<EnemyKilled>()
            .add_message::<BlastDetonated>()
            .add_message::<PlayerDied>()
            .add_systems(
                Update,
                (
                    bullet_collision,
                    move_bullets,
                    apply_damage,
                    handle_game_over,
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
    mut bullets: Query<(
        Entity,
        &Transform,
        &Velocity,
        &Bullet,
        Option<&BlastProjectile>,
        Option<&mut BulletPenetration>,
    )>,
    mut enemies: Query<(Entity, &Transform, &Collider, &mut Enemy), With<Enemy>>,
    turrets: Query<(Entity, &Transform, &Collider), With<Turret>>,
    players: Query<(Entity, &Transform, &Hurtbox), (With<Player>, Without<Bullet>)>,
    blast_targets: Query<(Entity, &Transform, &Bullet, &BlastProjectile)>,
    statics: Query<
        (&Transform, &StaticCollider),
        (
            Without<Enemy>,
            Without<Player>,
            Without<Bullet>,
            Without<Turret>,
        ),
    >,
    mut spatial_index: Local<ProjectileSpatialIndex>,
    mut damage: MessageWriter<Damage>,
    mut blast_detonated: MessageWriter<BlastDetonated>,
    mut shake: ResMut<ScreenShake>,
) {
    let dt = time.delta_secs();

    spatial_index.obstacles.clear();
    spatial_index.enemies.clear();
    spatial_index.players.clear();
    spatial_index.turrets.clear();
    spatial_index.blasts.clear();
    for (transform, collider) in &statics {
        spatial_index
            .obstacles
            .insert(None, transform.translation.xy(), collider.0);
    }
    for (entity, transform, collider, _) in &mut enemies {
        spatial_index
            .enemies
            .insert(Some(entity), transform.translation.xy(), *collider);
    }
    for (entity, transform, collider) in &turrets {
        spatial_index
            .enemies
            .insert(Some(entity), transform.translation.xy(), *collider);
        spatial_index
            .turrets
            .insert(Some(entity), transform.translation.xy(), *collider);
    }
    for (entity, transform, hurtbox) in &players {
        spatial_index
            .players
            .insert(Some(entity), transform.translation.xy(), hurtbox.0);
    }
    for (entity, transform, bullet, _) in &blast_targets {
        spatial_index.blasts.insert(
            Some(entity),
            transform.translation.xy(),
            Collider::circle(bullet.radius),
        );
    }

    let mut detonated_blasts = std::collections::HashSet::new();
    for (bullet_entity, bullet_tf, velocity, bullet, blast_projectile, mut penetration) in
        &mut bullets
    {
        if detonated_blasts.contains(&bullet_entity) {
            continue;
        }

        let start = bullet_tf.translation.xy();
        let end = start + velocity.0 * dt;
        let is_blast = blast_projectile.is_some();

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

        loop {
            let mut nearest_target = None;
            if bullet.friendly {
                spatial_index
                    .enemies
                    .for_segment_candidates(start, end, bullet.radius, |target| {
                        let Some(entity) = target.entity else {
                            return;
                        };
                        if penetration
                            .as_ref()
                            .is_some_and(|state| state.has_hit(entity))
                        {
                            return;
                        }

                        let radius = target.collider.radius() + bullet.radius;
                        if let Some(hit_t) = segment_circle_toi(start, end, target.position, radius)
                        {
                            consider_projectile_target(
                                &mut nearest_target,
                                hit_t,
                                ProjectileTarget::Damageable(entity),
                            );
                        }
                    });
                spatial_index
                    .blasts
                    .for_segment_candidates(start, end, bullet.radius, |target| {
                        if let Some(entity) = target.entity
                            && let Some(hit_t) = blast_projectile_toi(
                                start,
                                end,
                                target.position,
                                target.collider.radius(),
                                bullet.radius,
                            )
                        {
                            consider_projectile_target(
                                &mut nearest_target,
                                hit_t,
                                ProjectileTarget::Blast(entity),
                            );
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
                            if let Some(entity) = target.entity {
                                consider_projectile_target(
                                    &mut nearest_target,
                                    hit_t,
                                    ProjectileTarget::Damageable(entity),
                                );
                            }
                        }
                    });
                spatial_index
                    .turrets
                    .for_segment_candidates(start, end, bullet.radius, |target| {
                        let radius = target.collider.radius() + bullet.radius;
                        if let Some(hit_t) = segment_circle_toi(start, end, target.position, radius)
                            && let Some(entity) = target.entity
                        {
                            consider_projectile_target(
                                &mut nearest_target,
                                hit_t,
                                ProjectileTarget::Turret(entity),
                            );
                        }
                    });
            }

            if let Some((hit_t, target)) = nearest_target
                .filter(|(target_t, _)| target_precedes_obstacle(*target_t, nearest_obstacle))
            {
                let hit_position = start.lerp(end, hit_t);
                match target {
                    ProjectileTarget::Blast(target_blast) => {
                        commands.entity(bullet_entity).despawn();
                        if detonated_blasts.insert(target_blast)
                            && let Ok((_, _, blast_bullet, _)) = blast_targets.get(target_blast)
                        {
                            detonate_blast(
                                &mut commands,
                                target_blast,
                                hit_position,
                                blast_bullet.damage,
                                &turrets,
                                &mut damage,
                                &mut blast_detonated,
                            );
                        }
                        shake.add(0.02);
                        break;
                    }
                    ProjectileTarget::Turret(_) if is_blast => {
                        detonate_blast(
                            &mut commands,
                            bullet_entity,
                            hit_position,
                            bullet.damage,
                            &turrets,
                            &mut damage,
                            &mut blast_detonated,
                        );
                        shake.add(0.02);
                        break;
                    }
                    ProjectileTarget::Damageable(target) => {
                        let is_enemy = if bullet.friendly {
                            if let Ok((_, _, _, mut enemy)) = enemies.get_mut(target) {
                                enemy.apply_knockback(
                                    velocity.0.normalize_or_zero() * bullet.knockback,
                                );
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        let damage_scale = penetration
                            .as_ref()
                            .map_or(1.0, |state| state.damage_scale());
                        damage.write(Damage {
                            target,
                            amount: bullet.damage * damage_scale,
                        });
                        if bullet.friendly {
                            spawn_impact(&mut commands, &assets, hit_position);
                            spawn_hit_marker(&mut commands, &assets, hit_position);
                            shake.add(0.02);
                        } else {
                            shake.add(0.06);
                        }
                        if is_blast {
                            detonate_blast(
                                &mut commands,
                                bullet_entity,
                                hit_position,
                                bullet.damage,
                                &turrets,
                                &mut damage,
                                &mut blast_detonated,
                            );
                            break;
                        }

                        let continues = is_enemy
                            && penetration
                                .as_deref_mut()
                                .is_some_and(|state| state.continue_after_hit(target));
                        if continues {
                            continue;
                        }
                        commands.entity(bullet_entity).despawn();
                        break;
                    }
                    ProjectileTarget::Turret(target_turret) => {
                        damage.write(Damage {
                            target: target_turret,
                            amount: bullet.damage,
                        });
                        commands.entity(bullet_entity).despawn();
                        break;
                    }
                }
            } else if let Some(hit_t) = nearest_obstacle {
                let hit_position = start.lerp(end, hit_t);
                if is_blast {
                    detonate_blast(
                        &mut commands,
                        bullet_entity,
                        hit_position,
                        bullet.damage,
                        &turrets,
                        &mut damage,
                        &mut blast_detonated,
                    );
                } else {
                    spawn_impact(&mut commands, &assets, hit_position);
                    commands.entity(bullet_entity).despawn();
                }
                break;
            } else {
                break;
            }
        }
    }
}

fn consider_projectile_target(
    nearest: &mut Option<(f32, ProjectileTarget)>,
    hit_t: f32,
    target: ProjectileTarget,
) {
    if nearest.map_or(true, |(nearest_t, _)| hit_t < nearest_t) {
        *nearest = Some((hit_t, target));
    }
}

fn blast_projectile_toi(
    start: Vec2,
    end: Vec2,
    blast_position: Vec2,
    blast_radius: f32,
    projectile_radius: f32,
) -> Option<f32> {
    segment_circle_toi(start, end, blast_position, blast_radius + projectile_radius)
}

fn blast_overlaps_turret(blast_position: Vec2, turret_position: Vec2, turret_radius: f32) -> bool {
    let radius = BLAST_EXPLOSION_RADIUS + turret_radius;
    blast_position.distance_squared(turret_position) <= radius * radius
}

fn damage_turrets_in_blast(
    position: Vec2,
    amount: f32,
    turrets: &Query<(Entity, &Transform, &Collider), With<Turret>>,
    damage: &mut MessageWriter<Damage>,
) {
    for (entity, transform, collider) in turrets {
        if blast_overlaps_turret(position, transform.translation.xy(), collider.radius()) {
            damage.write(Damage {
                target: entity,
                amount,
            });
        }
    }
}

fn detonate_blast(
    commands: &mut Commands,
    entity: Entity,
    position: Vec2,
    damage_amount: f32,
    turrets: &Query<(Entity, &Transform, &Collider), With<Turret>>,
    damage: &mut MessageWriter<Damage>,
    blast_detonated: &mut MessageWriter<BlastDetonated>,
) {
    commands
        .entity(entity)
        .remove::<Bullet>()
        .remove::<Velocity>()
        .remove::<Lifetime>()
        .remove::<BlastProjectile>();
    blast_detonated.write(BlastDetonated { entity, position });
    damage_turrets_in_blast(position, damage_amount, turrets, damage);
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
#[path = "../tests/unit/combat.rs"]
mod tests;

fn apply_damage(
    mut damage_messages: MessageReader<Damage>,
    mut commands: Commands,
    assets: Res<crate::assets::GameAssets>,
    mut healths: Query<(
        &mut Health,
        &mut HitFlash,
        &Transform,
        Option<&Enemy>,
        Option<&Player>,
        Option<&Turret>,
    )>,
    mut killed: MessageWriter<EnemyKilled>,
    mut player_died: MessageWriter<PlayerDied>,
    mut shake: ResMut<ScreenShake>,
    debug: Option<Res<DebugFlags>>,
) {
    for message in damage_messages.read() {
        let Ok((mut health, mut flash, transform, enemy, player, turret)) =
            healths.get_mut(message.target)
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
        } else if turret.is_some() {
            spawn_burst(
                &mut commands,
                &assets,
                position,
                Color::srgb(0.95, 0.58, 0.18),
                12,
                190.0,
                5.0,
            );
            shake.add(0.15);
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
    turrets: Query<(Entity, &Transform, &Collider), With<Turret>>,
    mut damage: MessageWriter<Damage>,
    mut blast_detonated: MessageWriter<BlastDetonated>,
    mut bullets: Query<
        (
            Entity,
            &mut Transform,
            &Velocity,
            &mut Lifetime,
            &Bullet,
            Option<&BlastProjectile>,
        ),
        Without<Turret>,
    >,
) {
    let dt = time.delta_secs();

    for (entity, mut transform, velocity, mut lifetime, bullet, blast_projectile) in &mut bullets {
        transform.translation.x += velocity.0.x * dt;
        transform.translation.y += velocity.0.y * dt;
        lifetime.0 -= dt;

        let position = transform.translation.xy();
        if lifetime.0 <= 0.0
            || position.x.abs() > arena.half.x + 80.0
            || position.y.abs() > arena.half.y + 80.0
        {
            if blast_projectile.is_some() {
                detonate_blast(
                    &mut commands,
                    entity,
                    position,
                    bullet.damage,
                    &turrets,
                    &mut damage,
                    &mut blast_detonated,
                );
            } else {
                commands.entity(entity).despawn();
            }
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
