use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::arena::Z_BRIGHT;
use crate::assets::GameAssets;
use crate::combat::{
    BULLET_SPRITE_SIZE, Bullet, Dead, Lifetime, ProjectileKind, ProjectileVisual, Velocity,
};
use crate::fx::{FadeOut, FxEvent, FxOutbox, ScreenShake, spawn_casing};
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
    pub fn slot(self) -> u8 {
        match self {
            Self::RifleAutoG36 => 1,
            Self::RifleAutoAa12 => 2,
            Self::SmgKrissVector => 3,
        }
    }

    pub fn hud_label(self) -> &'static str {
        match self {
            Self::RifleAutoG36 => "5.56 // G36",
            Self::RifleAutoAa12 => "12G // AA12 AUTO",
            Self::SmgKrissVector => ".45 // KRISS VECTOR",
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

#[derive(Component)]
pub struct Weapon {
    pub kind: WeaponKind,
    pub damage: f32,
    pub bullet_radius: f32,
    pub bullet_speed: f32,
    /// Number of additional enemies a round can pass through.
    pub penetration: u8,
    /// Impulse velocity applied to an enemy on impact.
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
    g36_mag: u32,
    aa12_mag: u32,
    kriss_vector_mag: u32,
}

impl Weapon {
    pub fn rifle_auto_g36() -> Self {
        Self {
            kind: WeaponKind::RifleAutoG36,
            damage: 22.0,
            bullet_radius: 4.0,
            bullet_speed: 940.0,
            penetration: 2,
            knockback: 180.0,
            muzzle_offset: 23.0,
            fire_interval: 0.11,
            cooldown: 0.0,
            mag: G36_MAG_SIZE,
            mag_size: G36_MAG_SIZE,
            reload_time: 1.5,
            reload_left: 0.0,
            reloading: false,
            spread: 0.05,
            pellet_count: 1,
            range: 1316.0,
            g36_mag: G36_MAG_SIZE,
            aa12_mag: AA12_MAG_SIZE,
            kriss_vector_mag: KRISS_VECTOR_MAG_SIZE,
        }
    }

    pub fn switch_to(&mut self, kind: WeaponKind) {
        if self.kind == kind {
            return;
        }

        match self.kind {
            WeaponKind::RifleAutoG36 => self.g36_mag = self.mag,
            WeaponKind::RifleAutoAa12 => self.aa12_mag = self.mag,
            WeaponKind::SmgKrissVector => self.kriss_vector_mag = self.mag,
        }

        self.kind = kind;
        match kind {
            WeaponKind::RifleAutoG36 => {
                self.damage = 22.0;
                self.bullet_radius = 4.0;
                self.bullet_speed = 940.0;
                self.penetration = 2;
                self.knockback = 180.0;
                self.muzzle_offset = 23.0;
                self.fire_interval = 0.11;
                self.mag_size = G36_MAG_SIZE;
                self.reload_time = 1.5;
                self.spread = 0.05;
                self.pellet_count = 1;
                self.range = 1316.0;
                self.mag = self.g36_mag;
            }
            WeaponKind::RifleAutoAa12 => {
                self.damage = 4.5;
                self.bullet_radius = 2.0;
                self.bullet_speed = 760.0;
                self.penetration = 0;
                self.knockback = 28.0;
                self.muzzle_offset = 22.0;
                self.fire_interval = 0.3;
                self.mag_size = AA12_MAG_SIZE;
                self.reload_time = 1.8;
                self.spread = 0.14;
                self.pellet_count = 10;
                self.range = 360.0;
                self.mag = self.aa12_mag;
            }
            WeaponKind::SmgKrissVector => {
                self.damage = 12.0;
                self.bullet_radius = 3.0;
                self.bullet_speed = 900.0;
                self.penetration = 1;
                self.knockback = 100.0;
                self.muzzle_offset = 22.0;
                self.fire_interval = 0.055;
                self.mag_size = KRISS_VECTOR_MAG_SIZE;
                self.reload_time = 1.4;
                self.spread = 0.18;
                self.pellet_count = 1;
                self.range = 850.0;
                self.mag = self.kriss_vector_mag;
            }
        }
        self.cooldown = 0.0;
        self.reloading = false;
        self.reload_left = 0.0;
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
    mut players: Query<(&PlayerOwner, &mut Weapon), Without<Dead>>,
) {
    for action in actions.read() {
        let Some((_, mut weapon)) = players.iter_mut().find(|(owner, _)| owner.0 == action.slot)
        else {
            continue;
        };
        match action.action {
            PlayerAction::Reload => start_reload(&mut weapon),
            PlayerAction::SwitchWeapon(slot) => {
                if let Some(kind) = weapon_kind_from_slot(slot) {
                    weapon.switch_to(kind);
                }
            }
            PlayerAction::PlaceTurret => {}
        }
    }
}

fn weapon_kind_from_slot(slot: u8) -> Option<WeaponKind> {
    match slot {
        1 => Some(WeaponKind::RifleAutoG36),
        2 => Some(WeaponKind::RifleAutoAa12),
        3 => Some(WeaponKind::SmgKrissVector),
        _ => None,
    }
}

fn start_reload(weapon: &mut Weapon) {
    if weapon.reloading || weapon.mag >= weapon.mag_size {
        return;
    }
    weapon.reloading = true;
    weapon.reload_left = weapon.reload_time;
}

#[allow(clippy::too_many_arguments)]
fn update_weapons(
    time: Res<Time>,
    assets: Res<GameAssets>,
    mut commands: Commands,
    mut shake: ResMut<ScreenShake>,
    mut fx: ResMut<FxOutbox>,
    mut players: Query<(&Transform, &Aim, &MoveIntent, &mut Weapon), (With<Player>, Without<Dead>)>,
) {
    let dt = time.delta_secs();

    for (transform, aim, intent, mut weapon) in &mut players {
        weapon.cooldown = (weapon.cooldown - dt).max(0.0);

        if weapon.reloading {
            weapon.reload_left -= dt;
            if weapon.reload_left <= 0.0 {
                weapon.reloading = false;
                weapon.reload_left = 0.0;
                weapon.mag = weapon.mag_size;
            }
        } else if weapon.mag == 0 {
            start_reload(&mut weapon);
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

fn shot_spread(kind: WeaponKind, spread: f32, sample_a: f32, sample_b: f32) -> f32 {
    match kind {
        WeaponKind::RifleAutoG36 => triangular_spread(spread, sample_a, sample_b),
        WeaponKind::RifleAutoAa12 | WeaponKind::SmgKrissVector => (sample_a * 2.0 - 1.0) * spread,
    }
}

#[cfg(test)]
#[path = "../tests/unit/weapon.rs"]
mod tests;
