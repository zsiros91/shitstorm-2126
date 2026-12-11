use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::arena::{Arena, NavigationObstacle, Z_BRIGHT, y_sort};
use crate::assets::GameAssets;
use crate::collision::{Collider, StaticCollider, StaticColliders, circle_aabb_pushout};
use crate::combat::{
    BULLET_SPRITE_SIZE, Bullet, BulletPenetration, Dead, Health, HitFlash, Lifetime,
    ProjectileKind, ProjectileVisual, Velocity,
};
use crate::enemy::Enemy;
use crate::fx::{FadeOut, FxEvent, FxOutbox, spawn_casing};
use crate::healthbar::{BarFlash, spawn_health_bar};
use crate::items::ItemId;
use crate::player::{Aim, PlayerOwner};
use crate::session::{PlayerAction, SlotAction, authority_active};
use crate::states::{GameSet, GameState};
use crate::turret_inventory::{BATTERY_ITEM_CHARGE, ROUNDS_PER_AMMO, TurretInventory};
use crate::ui_theme::ui_font;
use crate::weapon::{Weapon, WeaponItem, shot_spread};
use vleue_navigator::prelude::PrimitiveObstacle;

pub(crate) const TURRET_SIZE: Vec2 = Vec2::splat(38.0);
pub(crate) const TURRET_HEAD_SIZE: Vec2 = Vec2::new(38.0, 20.0);
const TURRET_COLLISION_RADIUS: f32 = 17.0;
const TURRET_PLACEMENT_OFFSET: f32 = 36.0;
const TURRET_MAX_COUNT: usize = 4;
const TURRET_PLACEMENT_COOLDOWN: f32 = 0.25;
const TURRET_HEALTH: f32 = 180.0;
pub(crate) const TURRET_BATTERY_MAX: f32 = 100.0;
/// Charge one shot consumes. An empty battery stops the turret entirely.
const TURRET_BATTERY_PER_SHOT: f32 = 0.5;
/// A turret hatótávja; a fegyver hatótávja ezt csak csökkentheti.
pub(crate) const TURRET_RANGE: f32 = 420.0;
const TURRET_HEAD_TURN_SPEED: f32 = 1.5;
const TURRET_AIM_TOLERANCE: f32 = 0.08;
const TURRET_MUZZLE_OFFSET: f32 = 23.0;
/// A turret golyói a fegyvertől függetlenül ekkorák és nem lökik hátra a célt.
const TURRET_BULLET_RADIUS: f32 = 4.0;

const BAR_WIDTH: f32 = 32.0;
const HEALTH_BAR_OFFSET_Y: f32 = 38.0;
const AMMO_TEXT_OFFSET_Y: f32 = 31.0;
const BATTERY_BAR_OFFSET_Y: f32 = 24.0;
/// A szöveget nagy betűmérettel rajzoljuk, és a kamera nagyításával arányosan kicsinyítjük,
/// így a pixel art világban is éles marad.
const AMMO_TEXT_FONT_SIZE: f32 = 15.0;
const AMMO_TEXT_SCALE: f32 = 1.0 / 3.0;

#[derive(Component)]
#[require(Battery)]
pub(crate) struct Turret {
    /// A turret fegyvere: a sebzést, a tűzgyorsaságot, a szórást, a sörétek számát, az
    /// áttörést és a golyósebességet innen örökli. A tára itt nem számít.
    weapon: Weapon,
    /// A már betöltött lövések; ha elfogynak, a turret újabb dobozt nyit a rácsából.
    loaded: u32,
    range: f32,
    turn_speed: f32,
    muzzle_offset: f32,
}

/// Power cell that keeps a turret running. Replicated so clients can draw its bar.
#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Battery {
    pub charge: f32,
    pub max: f32,
}

impl Default for Battery {
    fn default() -> Self {
        Self {
            charge: TURRET_BATTERY_MAX,
            max: TURRET_BATTERY_MAX,
        }
    }
}

impl Battery {
    pub fn fraction(&self) -> f32 {
        if self.max <= 0.0 {
            0.0
        } else {
            (self.charge / self.max).clamp(0.0, 1.0)
        }
    }

    pub fn recharge(&mut self, amount: f32) {
        self.charge = (self.charge + amount).min(self.max);
    }
}

#[derive(Component, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct TurretState {
    /// Az összes hátralévő lövés: a betöltött és a rácsban lévő dobozok együtt.
    pub ammo: u32,
    pub head_angle: f32,
}

impl TurretState {
    fn basic() -> Self {
        Self {
            ammo: crate::turret_inventory::AMMO_TARGET_BOXES * ROUNDS_PER_AMMO,
            head_angle: 0.0,
        }
    }
}

#[derive(Resource, Default)]
struct TurretPlacement {
    cooldown: f32,
}

impl Turret {
    pub(crate) fn new(weapon: WeaponItem) -> Self {
        let weapon = Weapon::equipped(weapon);
        Self {
            range: Self::range_with(&weapon),
            weapon,
            loaded: 0,
            turn_speed: TURRET_HEAD_TURN_SPEED,
            muzzle_offset: TURRET_MUZZLE_OFFSET,
        }
    }

    pub(crate) fn basic() -> Self {
        Self::new(TurretInventory::starting().weapon)
    }

    /// Fegyvercsere: a turret az új fegyver tulajdonságait örökli.
    fn set_weapon(&mut self, weapon: WeaponItem) {
        *self = Self {
            loaded: self.loaded,
            ..Self::new(weapon)
        };
    }

    /// A turret hatótávja a fegyverével: a turret saját határáig.
    pub(crate) fn range_with(weapon: &Weapon) -> f32 {
        TURRET_RANGE.min(weapon.range)
    }

    /// Az összes hátralévő lövés a betöltött és a rácsban tárolt dobozokkal együtt.
    fn rounds(&self, inventory: &TurretInventory) -> u32 {
        self.loaded + inventory.ammo_boxes() * ROUNDS_PER_AMMO
    }

    #[cfg(test)]
    pub(crate) fn loaded(&self) -> u32 {
        self.loaded
    }

    #[cfg(test)]
    pub(crate) fn damage(&self) -> f32 {
        self.weapon.damage
    }
}

#[derive(Component)]
pub(crate) struct TurretHead;

/// A turret feletti akkumulátor-sáv (a lőszert szám mutatja).
#[derive(Component)]
struct TurretBar {
    owner: Entity,
    fill: bool,
}

/// A turret feletti lőszerszám.
#[derive(Component)]
struct TurretAmmoText {
    owner: Entity,
}

fn battery_color() -> Color {
    Color::srgb(0.42, 0.92, 0.26)
}

fn ammo_text_color(rounds: u32) -> Color {
    if rounds == 0 {
        Color::srgb(0.95, 0.3, 0.22)
    } else if rounds < ROUNDS_PER_AMMO {
        Color::srgb(0.95, 0.72, 0.2)
    } else {
        Color::srgb(0.9, 0.9, 0.86)
    }
}

pub struct TurretPlugin;

impl Plugin for TurretPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TurretPlacement>()
            .add_systems(
                Update,
                place_turret
                    .after(crate::player::capture_player_input)
                    .in_set(GameSet::Input)
                    .run_if(authority_active),
            )
            .add_systems(
                Update,
                update_turrets
                    .in_set(GameSet::Combat)
                    .before(crate::combat::bullet_collision)
                    .run_if(authority_active),
            )
            .add_systems(
                Update,
                remove_orphan_nav_obstacles
                    .in_set(GameSet::Combat)
                    .run_if(authority_active),
            )
            .add_systems(
                Update,
                update_turret_bars
                    .in_set(GameSet::Ui)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

/// A turret navmesh-akadálya. A turret megsemmisülésekor ez is megszűnik.
#[derive(Component)]
struct TurretNavObstacle {
    owner: Entity,
}

fn remove_orphan_nav_obstacles(
    mut commands: Commands,
    obstacles: Query<(Entity, &TurretNavObstacle)>,
    turrets: Query<(), With<Turret>>,
) {
    for (entity, obstacle) in &obstacles {
        if !turrets.contains(obstacle.owner) {
            commands.entity(entity).despawn();
        }
    }
}

fn place_turret(
    time: Res<Time>,
    mut actions: MessageReader<SlotAction>,
    mut commands: Commands,
    assets: Res<GameAssets>,
    arena: Res<Arena>,
    players: Query<(&Transform, &Aim, &PlayerOwner), Without<Dead>>,
    turrets: Query<(), With<Turret>>,
    statics: Query<(&Transform, &StaticCollider)>,
    mut placement: ResMut<TurretPlacement>,
) {
    placement.cooldown = (placement.cooldown - time.delta_secs()).max(0.0);
    let mut requested_slot = None;
    for action in actions.read() {
        if action.action == PlayerAction::PlaceTurret {
            requested_slot = Some(action.slot);
        }
    }
    let Some(slot) = requested_slot else {
        return;
    };
    if placement.cooldown > 0.0 || turrets.iter().count() >= TURRET_MAX_COUNT {
        return;
    }

    let Some((player_transform, aim, _)) = players.iter().find(|(_, _, owner)| owner.0 == slot)
    else {
        return;
    };
    let position = turret_position_next_to_player(player_transform.translation.xy(), aim.angle);
    let obstacles = statics
        .iter()
        .map(|(transform, collider)| (transform.translation.xy(), collider.0));
    if !turret_position_valid(position, arena.half, obstacles) {
        return;
    }

    spawn_turret(&mut commands, &assets, position);
    placement.cooldown = TURRET_PLACEMENT_COOLDOWN;
}

fn turret_position_next_to_player(player_position: Vec2, aim_angle: f32) -> Vec2 {
    player_position
        + Vec2::from_angle(aim_angle + std::f32::consts::FRAC_PI_2) * TURRET_PLACEMENT_OFFSET
}

fn turret_position_valid(
    position: Vec2,
    arena_half: Vec2,
    mut obstacles: impl Iterator<Item = (Vec2, Collider)>,
) -> bool {
    let limit = arena_half - Vec2::splat(TURRET_COLLISION_RADIUS);
    if position.abs().cmpgt(limit).any() {
        return false;
    }

    obstacles.all(|(obstacle_position, collider)| match collider {
        Collider::Circle { radius } => {
            position.distance_squared(obstacle_position)
                >= (TURRET_COLLISION_RADIUS + radius).powi(2)
        }
        Collider::Aabb { half } => {
            circle_aabb_pushout(position, TURRET_COLLISION_RADIUS, obstacle_position, half)
                .is_none()
        }
    })
}

fn spawn_turret(commands: &mut Commands, assets: &GameAssets, position: Vec2) -> Entity {
    let entity = commands
        .spawn((
            Sprite {
                image: assets.turret.clone(),
                custom_size: Some(TURRET_SIZE),
                ..default()
            },
            Transform::from_xyz(position.x, position.y, y_sort(position.y - 19.0)),
            Turret::basic(),
            TurretState::basic(),
            TurretInventory::starting(),
            Health::new(TURRET_HEALTH),
            HitFlash::default(),
            Collider::circle(TURRET_COLLISION_RADIUS),
            StaticCollider(Collider::circle(TURRET_COLLISION_RADIUS)),
            DespawnOnExit(GameState::Playing),
        ))
        .id();
    // A navmesh-akadály külön, mozdulatlan entitás: a turret fejének forgása miatt a
    // turret saját `GlobalTransform`-ja folyamatosan "változna", és a navmesh frissítő
    // ezt akadálymozgásnak venné (másodpercenként ~5 újraépítés turrettel).
    commands.spawn((
        TurretNavObstacle { owner: entity },
        Transform::from_xyz(position.x, position.y, 0.0),
        PrimitiveObstacle::Circle(Circle::new(TURRET_COLLISION_RADIUS)),
        NavigationObstacle,
        DespawnOnExit(GameState::Playing),
    ));
    commands.entity(entity).with_children(|parent| {
        // A world-space child sprite avoids allocating a render texture and camera per turret.
        parent.spawn((
            Sprite {
                image: assets.turret_head.clone(),
                custom_size: Some(TURRET_HEAD_SIZE),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 0.5),
            TurretHead,
        ));
    });

    spawn_turret_bars(commands, assets, entity, position);
    entity
}

/// Spawns the Health bar, the ammo count and the Battery bar stacked above a turret.
/// Shared by the host and by clients that attach views to replicated turrets.
pub(crate) fn spawn_turret_bars(
    commands: &mut Commands,
    assets: &GameAssets,
    owner: Entity,
    position: Vec2,
) {
    spawn_health_bar(
        commands,
        owner,
        position,
        BAR_WIDTH,
        HEALTH_BAR_OFFSET_Y,
        false,
    );
    commands.spawn((
        Text2d::new(""),
        ui_font(assets, AMMO_TEXT_FONT_SIZE, true),
        TextColor(ammo_text_color(u32::MAX)),
        Transform::from_xyz(position.x, position.y + AMMO_TEXT_OFFSET_Y, Z_BRIGHT + 4.0)
            .with_scale(Vec3::splat(AMMO_TEXT_SCALE)),
        TurretAmmoText { owner },
        DespawnOnExit(GameState::Playing),
    ));
    spawn_battery_bar(commands, owner, position);
}

fn spawn_battery_bar(commands: &mut Commands, owner: Entity, position: Vec2) {
    commands.spawn((
        Sprite::from_color(
            Color::srgba(0.03, 0.04, 0.05, 0.85),
            Vec2::new(BAR_WIDTH + 4.0, 6.0),
        ),
        Transform::from_xyz(
            position.x,
            position.y + BATTERY_BAR_OFFSET_Y,
            Z_BRIGHT + 3.0,
        ),
        TurretBar { owner, fill: false },
        DespawnOnExit(GameState::Playing),
    ));
    commands.spawn((
        Sprite::from_color(battery_color(), Vec2::new(BAR_WIDTH, 3.0)),
        Transform::from_xyz(
            position.x,
            position.y + BATTERY_BAR_OFFSET_Y,
            Z_BRIGHT + 4.0,
        ),
        TurretBar { owner, fill: true },
        BarFlash::default(),
        DespawnOnExit(GameState::Playing),
    ));
}

/// Elfér-e egy tárolt elem az akkumulátorban (ekkor a turret automatikusan felhasználja).
fn battery_wants_item(battery: &Battery, inventory: &TurretInventory) -> bool {
    inventory.batteries() > 0 && battery.charge + BATTERY_ITEM_CHARGE <= battery.max
}

fn feed_battery(battery: &mut Battery, inventory: &mut TurretInventory) {
    if inventory.take_one(ItemId::Battery) {
        battery.recharge(BATTERY_ITEM_CHARGE);
    }
}

/// Új dobozt nyit a rácsból, ha a betöltött lövések elfogytak.
fn reload_from_box(turret: &mut Turret, inventory: &mut TurretInventory) {
    if turret.loaded == 0 && inventory.take_one(ItemId::Ammo) {
        turret.loaded = ROUNDS_PER_AMMO;
    }
}

/// Kivesz egy lövést; ha a betöltöttek elfogytak, előbb új dobozt nyit. `false`, ha nincs
/// több lőszer.
fn take_round(turret: &mut Turret, inventory: &mut TurretInventory) -> bool {
    reload_from_box(turret, inventory);
    let Some(left) = turret.loaded.checked_sub(1) else {
        return false;
    };
    turret.loaded = left;
    true
}

fn update_turrets(
    time: Res<Time>,
    assets: Res<GameAssets>,
    mut commands: Commands,
    mut fx: ResMut<FxOutbox>,
    enemies: Query<(Entity, &Transform), With<Enemy>>,
    mut turrets: Query<
        (
            &Transform,
            &mut Turret,
            &mut TurretState,
            &mut Battery,
            &mut TurretInventory,
        ),
        (Without<TurretHead>, Without<Enemy>),
    >,
    colliders: Res<StaticColliders>,
    mut heads: Query<
        (&ChildOf, &mut Transform),
        (With<TurretHead>, Without<Turret>, Without<Enemy>),
    >,
) {
    let dt = time.delta_secs();
    // Process each head with its parent turret directly, avoiding a head scan per turret.
    for (parent, mut head_transform) in &mut heads {
        let Ok((turret_transform, mut turret, mut state, mut battery, mut inventory)) =
            turrets.get_mut(parent.parent())
        else {
            continue;
        };
        turret.weapon.cooldown = (turret.weapon.cooldown - dt).max(0.0);
        if turret.weapon.kind != inventory.weapon.kind {
            let weapon = inventory.weapon;
            turret.set_weapon(weapon);
        }
        // A rácsban tárolt elem automatikusan az akkumulátorba kerül, ha belefér. A rácsot
        // csak tényleges változáskor érintjük, hogy ne replikálódjon feleslegesen.
        if battery_wants_item(&battery, &inventory) {
            feed_battery(&mut battery, &mut inventory);
        }
        // Maintenance changes the authoritative values; mirror them for replication.
        let rounds = turret.rounds(&inventory);
        if state.ammo != rounds {
            state.ammo = rounds;
        }
        if battery.charge < TURRET_BATTERY_PER_SHOT {
            continue;
        }
        let origin = turret_transform.translation.xy();
        let turret_entity = parent.parent();
        let target = closest_target(
            origin,
            enemies
                .iter()
                .map(|(entity, transform)| (entity, transform.translation.xy())),
            turret.range,
            |target| !colliders.line_blocked_ignoring(origin, target, Some(turret_entity)),
        );
        let Some((_, target_position)) = target else {
            continue;
        };

        let delta = target_position - origin;
        let target_angle = delta.y.atan2(delta.x);
        let current_angle = head_transform.rotation.to_euler(EulerRot::XYZ).2;
        let angle = rotate_angle_towards(current_angle, target_angle, turret.turn_speed * dt);
        head_transform.rotation = Quat::from_rotation_z(angle);
        state.head_angle = angle;

        if turret.weapon.cooldown > 0.0
            || rounds == 0
            || shortest_angle_difference(angle, target_angle).abs() > TURRET_AIM_TOLERANCE
        {
            continue;
        }

        // A rács csak akkor módosul (és replikálódik), ha új dobozt kell nyitni.
        let fired = if turret.loaded > 0 {
            turret.loaded -= 1;
            true
        } else {
            take_round(&mut turret, &mut inventory)
        };
        if !fired {
            continue;
        }
        state.ammo = turret.rounds(&inventory);
        battery.charge -= TURRET_BATTERY_PER_SHOT;
        turret.weapon.cooldown = turret.weapon.fire_interval;
        fire_turret(&mut commands, &assets, &mut fx, origin, angle, &turret);
    }
}

fn shortest_angle_difference(current: f32, target: f32) -> f32 {
    (target - current + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI
}

fn rotate_angle_towards(current: f32, target: f32, max_delta: f32) -> f32 {
    current + shortest_angle_difference(current, target).clamp(-max_delta, max_delta)
}

fn closest_target(
    origin: Vec2,
    candidates: impl Iterator<Item = (Entity, Vec2)>,
    range: f32,
    mut has_line_of_sight: impl FnMut(Vec2) -> bool,
) -> Option<(Entity, Vec2)> {
    candidates
        .filter_map(|(entity, position)| {
            let distance_squared = origin.distance_squared(position);
            (distance_squared <= range * range && has_line_of_sight(position)).then_some((
                entity,
                position,
                distance_squared,
            ))
        })
        .min_by(|left, right| left.2.total_cmp(&right.2))
        .map(|(entity, position, _)| (entity, position))
}

fn fire_turret(
    commands: &mut Commands,
    assets: &GameAssets,
    fx: &mut FxOutbox,
    origin: Vec2,
    angle: f32,
    turret: &Turret,
) {
    let weapon = &turret.weapon;
    let muzzle = origin + Vec2::from_angle(angle) * turret.muzzle_offset;
    for _ in 0..weapon.pellet_count {
        let pellet_angle =
            angle + shot_spread(weapon.kind, weapon.spread, fastrand::f32(), fastrand::f32());
        let direction = Vec2::from_angle(pellet_angle);
        let pellet_muzzle = origin + direction * turret.muzzle_offset;
        commands.spawn((
            Sprite {
                image: assets.bullet.clone(),
                custom_size: Some(BULLET_SPRITE_SIZE),
                color: Color::srgb(0.55, 0.9, 1.0),
                ..default()
            },
            Transform::from_xyz(pellet_muzzle.x, pellet_muzzle.y, Z_BRIGHT)
                .with_rotation(Quat::from_rotation_z(pellet_angle)),
            Velocity(direction * weapon.bullet_speed),
            Bullet {
                damage: weapon.damage,
                radius: TURRET_BULLET_RADIUS,
                knockback: 0.0,
                friendly: true,
            },
            BulletPenetration::new(weapon.penetration),
            ProjectileVisual {
                kind: ProjectileKind::Turret,
            },
            // A round cannot reach a target beyond this turret's range.
            Lifetime(turret.range / weapon.bullet_speed),
            DespawnOnExit(GameState::Playing),
        ));
    }
    let muzzle_color = Color::srgb(0.65, 0.9, 1.0);
    commands.spawn((
        Sprite {
            image: assets.muzzle_flash.clone(),
            custom_size: Some(Vec2::splat(18.0)),
            color: muzzle_color,
            ..default()
        },
        Transform::from_xyz(muzzle.x, muzzle.y, Z_BRIGHT + 1.0)
            .with_rotation(Quat::from_rotation_z(angle)),
        FadeOut {
            timer: 0.045,
            duration: 0.045,
        },
        DespawnOnExit(GameState::Playing),
    ));
    fx.add(FxEvent::muzzle_flash(muzzle, angle, muzzle_color, 18.0));

    let eject = Vec2::from_angle(angle + std::f32::consts::FRAC_PI_2);
    let speed = 40.0 + fastrand::f32() * 45.0;
    let casing_rotation = fastrand::f32() * std::f32::consts::TAU;
    let casing_velocity = eject * speed;
    spawn_casing(
        commands,
        assets.casing.clone(),
        origin,
        casing_rotation,
        casing_velocity,
        0.5,
    );
    fx.add(FxEvent::casing(
        origin,
        casing_rotation,
        casing_velocity,
        0.5,
    ));
}

fn update_turret_bars(
    mut commands: Commands,
    owners: Query<(&Transform, &TurretState, &Battery), Without<TurretBar>>,
    mut bars: Query<
        (Entity, &TurretBar, &mut Transform, &mut Sprite),
        (Without<TurretAmmoText>, Without<TurretState>),
    >,
    mut texts: Query<
        (
            Entity,
            &TurretAmmoText,
            &mut Transform,
            &mut Text2d,
            &mut TextColor,
        ),
        (Without<TurretBar>, Without<TurretState>),
    >,
) {
    for (entity, bar, mut transform, mut sprite) in &mut bars {
        let Ok((owner_transform, _, battery)) = owners.get(bar.owner) else {
            // Replicated components can arrive after the entity; only a gone owner ends the bar.
            if commands.get_entity(bar.owner).is_err() {
                commands.entity(entity).despawn();
            }
            continue;
        };

        let position = owner_transform.translation.xy();
        let fraction = battery.fraction();
        transform.translation.x = position.x;
        transform.translation.y = position.y + BATTERY_BAR_OFFSET_Y;
        if bar.fill {
            let width = BAR_WIDTH * fraction.max(0.001);
            sprite.custom_size = Some(Vec2::new(width, 3.0));
            transform.translation.x = position.x - BAR_WIDTH * 0.5 + width * 0.5;
        }
    }

    for (entity, label, mut transform, mut text, mut color) in &mut texts {
        let Ok((owner_transform, state, _)) = owners.get(label.owner) else {
            if commands.get_entity(label.owner).is_err() {
                commands.entity(entity).despawn();
            }
            continue;
        };
        let position = owner_transform.translation.xy();
        transform.translation.x = position.x;
        transform.translation.y = position.y + AMMO_TEXT_OFFSET_Y;
        let value = state.ammo.to_string();
        if text.0 != value {
            text.0 = value;
        }
        let tint = ammo_text_color(state.ammo);
        if color.0 != tint {
            color.0 = tint;
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/turret.rs"]
mod tests;
