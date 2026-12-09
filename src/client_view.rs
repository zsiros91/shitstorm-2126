use std::collections::{HashMap, HashSet};

use bevy::prelude::*;

use crate::assets::GameAssets;
use crate::combat::{
    BULLET_SPRITE_SIZE, Health, HitFlash, ProjectileKind, ProjectileLaunch, ProjectileVisual,
    Velocity, tick_hit_flash,
};
use crate::enemy::{EnemyKind, EnemyVisual, enemy_atlas_index_for_visual};
use crate::fx::{BlastAnimation, FxInbox, ScreenShake, apply_fx_event};
use crate::healthbar::{spawn_health_bar, spawn_partner_health_bar};
use crate::net::{ClientPrediction, Interpolated, PredictedLocal};
use crate::player::{
    MoveIntent, MoveVelocity, PLAYER_SIZE, Player, PlayerGun, PlayerHurt, PlayerOwner,
    PlayerVisual, WalkAnim,
};
use crate::session::{SessionRole, SessionState};
use crate::states::{GameState, gameplay_active};
use crate::turret::{TURRET_HEAD_SIZE, TURRET_SIZE, TurretHead, TurretState, spawn_turret_bars};
use crate::weapon::{WeaponKind, WeaponState};

#[derive(Component)]
struct ClientEnemyView {
    elapsed: f32,
}

pub struct ClientViewPlugin;

impl Plugin for ClientViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                attach_player_views,
                attach_enemy_views,
                launch_projectiles,
                attach_projectile_views,
                attach_turret_views,
                sync_enemy_views,
                sync_turret_views,
                client_damage_flash,
                tick_hit_flash,
            )
                .run_if(in_state(GameState::Playing))
                .run_if(is_client),
        )
        .add_systems(
            Update,
            fly_projectiles
                .run_if(in_state(GameState::Playing))
                .run_if(is_client),
        )
        .add_systems(
            Update,
            apply_client_fx
                .in_set(crate::states::GameSet::Effects)
                .run_if(in_state(GameState::Playing))
                .run_if(is_client)
                .run_if(gameplay_active),
        );
    }
}

fn is_client(session: Res<SessionState>) -> bool {
    session.role == SessionRole::Client
}

fn attach_player_views(
    mut commands: Commands,
    assets: Res<GameAssets>,
    session: Res<SessionState>,
    players: Query<
        (Entity, &WeaponState, &PlayerOwner, &Transform),
        (With<Player>, Without<Sprite>),
    >,
) {
    for (entity, weapon, owner, transform) in &players {
        let gun_image = gun_image(&assets, weapon.kind);
        if owner.0 == session.local_slot {
            commands.entity(entity).insert((
                PredictedLocal,
                ClientPrediction::default(),
                MoveIntent::default(),
                MoveVelocity::default(),
            ));
        } else {
            commands.entity(entity).insert(Interpolated);
            spawn_partner_health_bar(&mut commands, entity, transform.translation.xy());
        }
        commands
            .entity(entity)
            .insert((
                Sprite {
                    image: assets.player_body_sheet.clone(),
                    texture_atlas: Some(TextureAtlas {
                        layout: assets.player_body_atlas.clone(),
                        index: 0,
                    }),
                    custom_size: Some(PLAYER_SIZE),
                    ..default()
                },
                PlayerVisual,
                PlayerHurt::default(),
                HitFlash::default(),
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
                    Transform::from_xyz(2.0, -PLAYER_SIZE.y * 0.5 + 2.0, -1.4),
                ));
                parent.spawn((
                    Sprite::from_image(gun_image),
                    Transform::from_xyz(7.0, 0.0, 0.2),
                    PlayerGun,
                ));
            });
    }
}

fn gun_image(assets: &GameAssets, kind: WeaponKind) -> Handle<Image> {
    match kind {
        WeaponKind::RifleAutoG36 => assets.rifle_auto_g36.clone(),
        WeaponKind::RifleAutoAa12 => assets.rifle_auto_aa12.clone(),
        WeaponKind::SmgKrissVector => assets.smg_kriss_vector.clone(),
    }
}

fn attach_enemy_views(
    mut commands: Commands,
    assets: Res<GameAssets>,
    enemies: Query<(Entity, &EnemyVisual, &Transform), Without<Sprite>>,
) {
    for (entity, visual, transform) in &enemies {
        spawn_health_bar(
            &mut commands,
            entity,
            transform.translation.xy(),
            26.0,
            25.0,
            true,
        );
        let (image, layout) = match visual.kind {
            EnemyKind::FloatingMonster => (
                assets.floating_monster_body_sheet.clone(),
                assets.floating_monster_body_atlas.clone(),
            ),
            EnemyKind::MonsterSoldier => (
                assets.monster_body_sheet.clone(),
                assets.monster_body_atlas.clone(),
            ),
        };
        commands
            .entity(entity)
            .insert((
                Sprite {
                    image,
                    texture_atlas: Some(TextureAtlas { layout, index: 0 }),
                    custom_size: Some(Vec2::splat(32.0)),
                    ..default()
                },
                ClientEnemyView { elapsed: 0.0 },
                Interpolated,
                HitFlash::default(),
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
            });
    }
}

/// Gives a replicated projectile its starting transform and velocity. Only the launch
/// state travels over the network; the client flies the projectile itself.
fn launch_projectiles(
    mut commands: Commands,
    launched: Query<(Entity, &ProjectileLaunch), Without<Velocity>>,
) {
    for (entity, launch) in &launched {
        commands
            .entity(entity)
            .insert((launch.transform(), Velocity(launch.velocity)));
    }
}

fn fly_projectiles(
    time: Res<Time>,
    mut projectiles: Query<(&mut Transform, &Velocity), With<ProjectileLaunch>>,
) {
    let dt = time.delta_secs();
    for (mut transform, velocity) in &mut projectiles {
        transform.translation += velocity.0.extend(0.0) * dt;
    }
}

fn attach_projectile_views(
    mut commands: Commands,
    assets: Res<GameAssets>,
    projectiles: Query<(Entity, &ProjectileVisual), (Without<Sprite>, With<Velocity>)>,
) {
    for (entity, visual) in &projectiles {
        match visual.kind {
            ProjectileKind::Player | ProjectileKind::Turret => {
                commands.entity(entity).insert((
                    Sprite {
                        image: assets.bullet.clone(),
                        custom_size: Some(BULLET_SPRITE_SIZE),
                        color: Color::srgb(1.0, 0.94, 0.72),
                        ..default()
                    },
                    DespawnOnExit(GameState::Playing),
                ));
            }
            ProjectileKind::Blast => {
                commands.entity(entity).insert((
                    Sprite {
                        image: assets.blast_sprite_sheet.clone(),
                        texture_atlas: Some(TextureAtlas {
                            layout: assets.blast_sprite_atlas.clone(),
                            index: 0,
                        }),
                        custom_size: Some(Vec2::splat(18.0)),
                        ..default()
                    },
                    BlastAnimation::default(),
                    DespawnOnExit(GameState::Playing),
                ));
            }
        }
    }
}

fn attach_turret_views(
    mut commands: Commands,
    assets: Res<GameAssets>,
    turrets: Query<(Entity, &TurretState, &Transform), Without<Sprite>>,
) {
    for (entity, _, transform) in &turrets {
        spawn_turret_bars(&mut commands, entity, transform.translation.xy());
        commands
            .entity(entity)
            .insert((
                Sprite {
                    image: assets.turret.clone(),
                    custom_size: Some(TURRET_SIZE),
                    ..default()
                },
                HitFlash::default(),
                DespawnOnExit(GameState::Playing),
            ))
            .with_children(|parent| {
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
    }
}

fn sync_enemy_views(
    time: Res<Time>,
    mut enemies: Query<(
        &EnemyVisual,
        &WalkAnim,
        &mut ClientEnemyView,
        &mut Sprite,
        &mut Transform,
    )>,
) {
    for (visual, walk, mut view, mut sprite, mut transform) in &mut enemies {
        view.elapsed += time.delta_secs();
        if let Some(atlas) = &mut sprite.texture_atlas {
            atlas.index = enemy_atlas_index_for_visual(visual, walk.frame, view.elapsed);
        }
        sprite.flip_x = walk.dir == 1;
        transform.translation.z = crate::arena::y_sort(transform.translation.y - 16.0);
    }
}

fn sync_turret_views(
    turrets: Query<(&TurretState, &Children), Without<TurretHead>>,
    mut heads: Query<&mut Transform, With<TurretHead>>,
) {
    for (state, children) in &turrets {
        for child in children.iter() {
            if let Ok(mut transform) = heads.get_mut(child) {
                transform.rotation = Quat::from_rotation_z(state.head_angle);
            }
        }
    }
}

fn apply_client_fx(
    mut inbox: ResMut<FxInbox>,
    mut commands: Commands,
    assets: Res<GameAssets>,
    mut shake: ResMut<ScreenShake>,
) {
    for event in inbox.events.drain(..) {
        apply_fx_event(&mut commands, &assets, &mut shake, event);
    }
}

fn client_damage_flash(
    mut previous: Local<HashMap<Entity, f32>>,
    entities: Query<(Entity, &Health), Or<(With<Player>, With<EnemyVisual>, With<TurretState>)>>,
    mut flashes: Query<&mut HitFlash>,
) {
    let mut seen = HashSet::new();
    for (entity, health) in &entities {
        seen.insert(entity);
        let previous_health = previous.insert(entity, health.current);
        if let Some(previous_health) = previous_health
            && health.current < previous_health - 0.01
            && let Ok(mut flash) = flashes.get_mut(entity)
        {
            flash.timer = 0.1;
        }
    }
    previous.retain(|entity, _| seen.contains(entity));
}

#[cfg(test)]
#[path = "../tests/unit/client_view.rs"]
mod tests;
