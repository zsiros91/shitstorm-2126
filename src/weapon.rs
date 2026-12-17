use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::arena::Z_BRIGHT;
use crate::assets::GameAssets;
use crate::combat::{
    BULLET_SPRITE_SIZE, Bullet, Dead, Lifetime, ProjectileKind, ProjectileVisual, Velocity,
};
use crate::fx::{FadeOut, FxEvent, FxOutbox, ScreenShake, spawn_casing};
use crate::inventory::Inventory;
use crate::items::AmmoCaliber;
use crate::player::{Aim, MoveIntent, PLAYER_GUN_HEIGHT_OFFSET, Player, PlayerOwner};
use crate::session::{PlayerAction, SessionState, SlotAction, authority_active};
use crate::states::{GameSet, GameState};

const G36_MAG_SIZE: u32 = 30;
const AA12_MAG_SIZE: u32 = 20;
const KRISS_VECTOR_MAG_SIZE: u32 = 33;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeaponKind {
    RifleAutoG36,
    RifleAutoAa12,
    SmgKrissVector,
}

impl WeaponKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::RifleAutoG36 => "G36",
            Self::RifleAutoAa12 => "AA-12",
            Self::SmgKrissVector => "Kriss Vector",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::RifleAutoG36 => "Accurate assault rifle. Rounds pierce two targets.",
            Self::RifleAutoAa12 => "Automatic shotgun. Ten pellets, devastating up close.",
            Self::SmgKrissVector => "Very fast SMG. Rounds pierce one target.",
        }
    }

    pub fn mag_size(self) -> u32 {
        match self {
            Self::RifleAutoG36 => G36_MAG_SIZE,
            Self::RifleAutoAa12 => AA12_MAG_SIZE,
            Self::SmgKrissVector => KRISS_VECTOR_MAG_SIZE,
        }
    }

    pub(crate) fn ammo_caliber(self) -> AmmoCaliber {
        match self {
            Self::RifleAutoG36 => AmmoCaliber::Rifle556,
            Self::RifleAutoAa12 => AmmoCaliber::Shotgun12,
            Self::SmgKrissVector => AmmoCaliber::Pistol45,
        }
    }

    pub fn image(self, assets: &GameAssets) -> Handle<Image> {
        match self {
            Self::RifleAutoG36 => assets.rifle_auto_g36.clone(),
            Self::RifleAutoAa12 => assets.rifle_auto_aa12.clone(),
            Self::SmgKrissVector => assets.smg_kriss_vector.clone(),
        }
    }

    /// Native size of the weapon sprite, in pixels.
    pub fn sprite_size(self) -> Vec2 {
        match self {
            Self::RifleAutoAa12 => Vec2::new(32.0, 30.0),
            Self::RifleAutoG36 | Self::SmgKrissVector => Vec2::splat(32.0),
        }
    }
}

/// A weapon as it is carried in a weapon slot or lies on the ground: the type and the
/// rounds left in its magazine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeaponItem {
    pub kind: WeaponKind,
    pub mag: u32,
}

impl WeaponItem {
    pub fn full(kind: WeaponKind) -> Self {
        Self {
            kind,
            mag: kind.mag_size(),
        }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WeaponState {
    pub kind: WeaponKind,
    pub mag: u32,
    pub mag_size: u32,
    pub reloading: bool,
    pub reload_fraction: f32,
}

impl WeaponState {
    pub fn from_weapon(weapon: &Weapon) -> Self {
        Self {
            kind: weapon.kind,
            mag: weapon.mag,
            mag_size: weapon.mag_size,
            reloading: weapon.reloading,
            reload_fraction: weapon.reload_fraction(),
        }
    }
}

/// The weapon in the player's hands (host side). Which weapons the player carries is
/// in `Inventory::weapons`; this is the live state of the active one.
#[derive(Component)]
pub struct Weapon {
    pub kind: WeaponKind,
    pub damage: f32,
    pub bullet_radius: f32,
    pub bullet_speed: f32,
    /// Number of additional enemies a round can pass through.
    pub penetration: u8,
    /// Impulse applied to an enemy on impact, before target resistance.
    pub knockback: f32,
    /// Distance from the player origin to the barrel tip, in world units.
    pub muzzle_offset: f32,
    pub fire_interval: f32,
    pub cooldown: f32,
    pub mag: u32,
    pub mag_size: u32,
    pub reload_time: f32,
    pub reload_left: f32,
    pub reloading: bool,
    pub spread: f32,
    pub pellet_count: u8,
    /// Maximum distance a projectile can travel, in world units.
    pub range: f32,
}

impl Weapon {
    /// Takes a carried weapon in hand, with the rounds left in its magazine.
    pub fn equipped(item: WeaponItem) -> Self {
        let base = Self {
            kind: item.kind,
            damage: 0.0,
            bullet_radius: 0.0,
            bullet_speed: 0.0,
            penetration: 0,
            knockback: 0.0,
            muzzle_offset: 22.0,
            fire_interval: 0.0,
            cooldown: 0.0,
            mag: item.mag.min(item.kind.mag_size()),
            mag_size: item.kind.mag_size(),
            reload_time: 0.0,
            reload_left: 0.0,
            reloading: false,
            spread: 0.0,
            pellet_count: 1,
            range: 0.0,
        };
        match item.kind {
            WeaponKind::RifleAutoG36 => Self {
                damage: 22.0,
                bullet_radius: 4.0,
                bullet_speed: 940.0,
                penetration: 2,
                knockback: 300.0,
                muzzle_offset: 23.0,
                fire_interval: 0.11,
                reload_time: 1.5,
                spread: 0.05,
                range: 1316.0,
                ..base
            },
            WeaponKind::RifleAutoAa12 => Self {
                damage: 4.5,
                bullet_radius: 2.0,
                bullet_speed: 760.0,
                knockback: 34.0,
                fire_interval: 0.3,
                reload_time: 1.8,
                spread: 0.14,
                pellet_count: 10,
                range: 360.0,
                ..base
            },
            WeaponKind::SmgKrissVector => Self {
                damage: 12.0,
                bullet_radius: 3.0,
                bullet_speed: 900.0,
                penetration: 1,
                knockback: 130.0,
                fire_interval: 0.055,
                reload_time: 1.4,
                spread: 0.18,
                range: 850.0,
                ..base
            },
        }
    }

    /// The weapon in hand as a carried item (for storing it back in its slot).
    pub fn item(&self) -> WeaponItem {
        WeaponItem {
            kind: self.kind,
            mag: self.mag,
        }
    }

    /// 0.0..=1.0 progress of the current reload, for the HUD gauge.
    pub fn reload_fraction(&self) -> f32 {
        if self.reloading && self.reload_time > 0.0 {
            1.0 - (self.reload_left / self.reload_time).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }
}

/// Changes the carried weapons and keeps the weapon in hand in step with them. The live
/// magazine is written back to its slot first, and if the active weapon is different
/// afterwards, that one is taken in hand (with its own magazine; a reload is cancelled).
pub(crate) fn change_loadout<R>(
    inventory: &mut Inventory,
    weapon: &mut Weapon,
    change: impl FnOnce(&mut Inventory) -> R,
) -> R {
    inventory.store_active_weapon(weapon.item());
    let before = (inventory.active_weapon, inventory.active());
    let result = change(inventory);
    if (inventory.active_weapon, inventory.active()) != before
        && let Some(item) = inventory.active()
    {
        *weapon = Weapon::equipped(item);
    }
    result
}

pub struct WeaponPlugin;

impl Plugin for WeaponPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (apply_weapon_actions, update_weapons, sync_weapon_states)
                .chain()
                .in_set(GameSet::Combat)
                // spawn rounds before this frame's swept collision test, or
                // they take a full movement step un-checked and tunnel past
                // targets at point-blank range
                .before(crate::combat::bullet_collision)
                .run_if(authority_active),
        );
    }
}

fn apply_weapon_actions(
    mut actions: MessageReader<SlotAction>,
    mut players: Query<(&PlayerOwner, &mut Weapon, &mut Inventory), Without<Dead>>,
) {
    for action in actions.read() {
        let Some((_, mut weapon, mut inventory)) = players
            .iter_mut()
            .find(|(owner, _, _)| owner.0 == action.slot)
        else {
            continue;
        };
        match action.action {
            PlayerAction::Reload => start_reload(&mut weapon, &inventory),
            // 1-based weapon slot number, as on the keyboard and the hotbar.
            PlayerAction::SwitchWeapon(number) => {
                let Some(slot) = usize::from(number).checked_sub(1) else {
                    continue;
                };
                if inventory.weapons.get(slot).copied().flatten().is_some()
                    && usize::from(inventory.active_weapon) != slot
                {
                    change_loadout(&mut inventory, &mut weapon, |inventory| {
                        inventory.select_weapon(slot)
                    });
                }
            }
            PlayerAction::PlaceTurret
            | PlayerAction::Pickup
            | PlayerAction::MoveItem { .. }
            | PlayerAction::DropItem { .. } => {}
        }
    }
}

fn start_reload(weapon: &mut Weapon, inventory: &Inventory) {
    let reserve = inventory.ammo_reserve(weapon.kind.ammo_caliber());
    if weapon.reloading || weapon.mag >= weapon.mag_size || reserve == 0 {
        return;
    }
    weapon.reloading = true;
    weapon.reload_left = weapon.reload_time;
}

fn finish_reload(weapon: &mut Weapon, inventory: &mut Inventory) {
    let missing = weapon.mag_size.saturating_sub(weapon.mag);
    let loaded = inventory.take_ammo_rounds(weapon.kind.ammo_caliber(), missing);
    weapon.mag += loaded;
}

fn update_weapons(
    time: Res<Time>,
    assets: Res<GameAssets>,
    mut commands: Commands,
    mut shake: ResMut<ScreenShake>,
    mut fx: ResMut<FxOutbox>,
    mut players: Query<
        (&Transform, &Aim, &MoveIntent, &mut Weapon, &mut Inventory),
        (With<Player>, Without<Dead>),
    >,
) {
    let dt = time.delta_secs();

    for (transform, aim, intent, mut weapon, mut inventory) in &mut players {
        weapon.cooldown = (weapon.cooldown - dt).max(0.0);

        if weapon.reloading {
            weapon.reload_left -= dt;
            if weapon.reload_left <= 0.0 {
                weapon.reloading = false;
                weapon.reload_left = 0.0;
                finish_reload(&mut weapon, &mut inventory);
            }
        } else if weapon.mag == 0 {
            start_reload(&mut weapon, &inventory);
        }

        if weapon.reloading || weapon.cooldown > 0.0 || !intent.fire || weapon.mag == 0 {
            continue;
        }

        weapon.cooldown = weapon.fire_interval;
        weapon.mag -= 1;

        let origin = transform.translation.xy() + Vec2::Y * PLAYER_GUN_HEIGHT_OFFSET;
        let aim_direction = Vec2::from_angle(aim.angle);
        let muzzle = origin + aim_direction * weapon.muzzle_offset;

        for _ in 0..weapon.pellet_count {
            let spread = shot_spread(weapon.kind, weapon.spread, fastrand::f32(), fastrand::f32());
            let angle = aim.angle + spread;
            let direction = Vec2::from_angle(angle);
            let pellet_muzzle = origin + direction * weapon.muzzle_offset;

            commands.spawn((
                Sprite {
                    image: assets.bullet.clone(),
                    custom_size: Some(BULLET_SPRITE_SIZE),
                    color: Color::srgb(1.0, 0.94, 0.72),
                    ..default()
                },
                Transform::from_xyz(pellet_muzzle.x, pellet_muzzle.y, Z_BRIGHT)
                    .with_rotation(Quat::from_rotation_z(angle)),
                Velocity(direction * weapon.bullet_speed),
                Bullet {
                    damage: weapon.damage,
                    radius: weapon.bullet_radius,
                    knockback: weapon.knockback,
                    friendly: true,
                },
                crate::combat::BulletPenetration::new(weapon.penetration),
                ProjectileVisual {
                    kind: ProjectileKind::Player,
                },
                Lifetime(weapon.range / weapon.bullet_speed),
                DespawnOnExit(GameState::Playing),
            ));
        }

        // muzzle flash sprite
        let muzzle_color = Color::srgb(1.0, 0.86, 0.5);
        commands.spawn((
            Sprite {
                image: assets.muzzle_flash.clone(),
                custom_size: Some(Vec2::splat(26.0)),
                color: muzzle_color,
                ..default()
            },
            Transform::from_xyz(muzzle.x, muzzle.y, Z_BRIGHT + 1.0)
                .with_rotation(Quat::from_rotation_z(aim.angle)),
            FadeOut {
                timer: 0.05,
                duration: 0.05,
            },
            DespawnOnExit(GameState::Playing),
        ));
        fx.add(FxEvent::muzzle_flash(muzzle, aim.angle, muzzle_color, 26.0));
        // ejected casing
        let eject = Vec2::from_angle(aim.angle + std::f32::consts::FRAC_PI_2);
        let speed = 40.0 + fastrand::f32() * 45.0;
        let casing_rotation = fastrand::f32() * std::f32::consts::TAU;
        let casing_velocity = eject * speed;
        spawn_casing(
            &mut commands,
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

        let shot_shake = match weapon.kind {
            WeaponKind::RifleAutoG36 => 0.035,
            WeaponKind::RifleAutoAa12 => 0.075,
            WeaponKind::SmgKrissVector => 0.045,
        };
        shake.add(shot_shake);
        fx.add(FxEvent::shake(shot_shake));
    }
}

fn sync_weapon_states(
    session: Res<SessionState>,
    players: Query<(&Weapon, &mut WeaponState), Without<Dead>>,
) {
    if session.is_client() {
        return;
    }
    for (weapon, mut state) in players {
        let next = WeaponState::from_weapon(weapon);
        if *state != next {
            *state = next;
        }
    }
}

fn triangular_spread(spread: f32, sample_a: f32, sample_b: f32) -> f32 {
    (sample_a + sample_b - 1.0) * spread
}

pub(crate) fn shot_spread(kind: WeaponKind, spread: f32, sample_a: f32, sample_b: f32) -> f32 {
    match kind {
        WeaponKind::RifleAutoG36 => triangular_spread(spread, sample_a, sample_b),
        WeaponKind::RifleAutoAa12 | WeaponKind::SmgKrissVector => (sample_a * 2.0 - 1.0) * spread,
    }
}

#[cfg(test)]
#[path = "../tests/unit/weapon.rs"]
mod tests;
