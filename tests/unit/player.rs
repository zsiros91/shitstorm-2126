use bevy::prelude::*;
use bevy::state::app::StatesPlugin;

use super::{
    MoveIntent, MoveVelocity, PLAYER_FOOT_OFFSET, PLAYER_FOOT_RADIUS, PLAYER_SIZE, Stamina,
    WalkAnim, is_host, player_atlas_index, spawn_rejoined_client, starting_inventory,
    step_player_motion,
};
use crate::collision::Collider;
use crate::combat::Health;
use crate::items::{AmmoCaliber, ItemDefs, ItemId};
use crate::session::{InviteKey, PlayerSlot, SessionState};
use crate::states::GameState;

fn rejoined_player_app(session: SessionState) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), StatesPlugin))
        .init_asset::<Image>()
        .init_asset::<Font>()
        .init_asset::<TextureAtlasLayout>()
        .insert_state(GameState::Playing)
        .insert_resource(session)
        .init_resource::<crate::assets::GameAssets>()
        .init_resource::<crate::arena::MapLayout>()
        .init_resource::<ItemDefs>()
        .add_systems(
            Update,
            spawn_rejoined_client
                .run_if(in_state(GameState::Playing))
                .run_if(is_host),
        );
    app.finish();
    app
}

#[test]
fn player_animation_frames_match_the_sheet_rows() {
    let columns = super::PLAYER_ATLAS_COLUMNS;
    let mut animation = WalkAnim::default();
    assert_eq!(player_atlas_index(&animation, None, false), 0);

    animation.frame = 1;
    assert_eq!(player_atlas_index(&animation, None, false), 1);

    animation.moving = true;
    for frame in 0..4 {
        animation.frame = frame;
        assert_eq!(player_atlas_index(&animation, None, false), columns + frame);
    }

    animation.sprinting = true;
    assert_eq!(player_atlas_index(&animation, None, false), 2 * columns + 3);

    assert_eq!(
        player_atlas_index(&animation, Some(1), false),
        3 * columns + 1
    );
    assert_eq!(player_atlas_index(&animation, Some(1), true), 4 * columns);
}

fn run_player_into(start: Vec2, dir: Vec2, statics: &[(Vec2, Collider)]) -> Transform {
    let mut transform = Transform::from_translation(start.extend(0.0));
    let mut stamina = Stamina::default();
    let mut velocity = MoveVelocity::default();
    let intent = MoveIntent { dir, ..default() };
    for _ in 0..300 {
        step_player_motion(
            &mut transform,
            &mut stamina,
            &mut velocity,
            &intent,
            PLAYER_FOOT_RADIUS,
            1.0 / 60.0,
            Vec2::splat(500.0),
            statics,
        );
    }
    transform
}

#[test]
fn foot_collider_stops_at_wall_edges_and_lets_body_overlap_from_the_south() {
    let half = Vec2::new(16.0, 16.0);
    let statics = [(Vec2::ZERO, Collider::aabb(half))];
    let body_half_height = PLAYER_SIZE.y * 0.5;

    let south = run_player_into(Vec2::new(0.0, -80.0), Vec2::Y, &statics);
    let expected_south = -half.y - PLAYER_FOOT_RADIUS - PLAYER_FOOT_OFFSET.y;
    assert!((south.translation.y - expected_south).abs() < 0.05);
    assert!(south.translation.y + body_half_height > -half.y);

    let north = run_player_into(Vec2::new(0.0, 80.0), -Vec2::Y, &statics);
    let expected_north = half.y + PLAYER_FOOT_RADIUS - PLAYER_FOOT_OFFSET.y;
    assert!((north.translation.y - expected_north).abs() < 0.05);
}

#[test]
fn hurt_pose_plays_after_damage_and_expires() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_systems(Update, super::update_player_hurt);
    let player = app
        .world_mut()
        .spawn((
            super::Player,
            Health::new(100.0),
            super::PlayerHurt::default(),
        ))
        .id();

    app.update();
    assert_eq!(
        app.world()
            .get::<super::PlayerHurt>(player)
            .unwrap()
            .frame(),
        None
    );

    app.world_mut().get_mut::<Health>(player).unwrap().current = 80.0;
    app.update();
    assert_eq!(
        app.world()
            .get::<super::PlayerHurt>(player)
            .unwrap()
            .frame(),
        Some(0)
    );

    app.world_mut()
        .get_mut::<super::PlayerHurt>(player)
        .unwrap()
        .timer = 0.01;
    assert_eq!(
        app.world()
            .get::<super::PlayerHurt>(player)
            .unwrap()
            .frame(),
        Some(1)
    );

    app.world_mut().get_mut::<Health>(player).unwrap().current = 0.0;
    app.world_mut()
        .get_mut::<super::PlayerHurt>(player)
        .unwrap()
        .timer = 0.0;
    app.update();
    assert_eq!(
        app.world()
            .get::<super::PlayerHurt>(player)
            .unwrap()
            .frame(),
        None
    );
}

#[test]
fn host_spawns_one_client_player_when_a_guest_rejoins_mid_match() {
    let mut session = SessionState::default();
    session.begin_host(
        "Dustwind".to_string(),
        "127.0.0.1:7777".parse().unwrap(),
        InviteKey("invite key".to_string()),
    );
    session.add_client();
    let mut app = rejoined_player_app(session);
    app.world_mut().spawn(super::PlayerOwner(PlayerSlot::Host));

    app.update();
    app.update();

    let mut players = app.world_mut().query::<&super::PlayerOwner>();
    let owners = players
        .iter(app.world())
        .map(|owner| owner.0)
        .collect::<Vec<_>>();
    assert_eq!(
        owners
            .iter()
            .filter(|&&slot| slot == PlayerSlot::Client)
            .count(),
        1
    );
    assert!(owners.contains(&PlayerSlot::Host));
}

#[test]
fn every_player_starts_with_five_medkits_and_ten_boxes_of_each_starting_caliber() {
    let inventory = starting_inventory(&ItemDefs::default());

    assert_eq!(inventory.count(ItemId::Medkit), 5);
    assert_eq!(inventory.count(ItemId::Ammo556), 10);
    assert_eq!(inventory.count(ItemId::Ammo45Acp), 10);
    assert_eq!(inventory.count(ItemId::Ammo12Gauge), 0);
    assert_eq!(inventory.ammo_reserve(AmmoCaliber::Rifle556), 300);
    assert_eq!(inventory.ammo_reserve(AmmoCaliber::Pistol45), 300);
    assert_eq!(inventory.ammo_reserve(AmmoCaliber::Shotgun12), 0);
}
