use std::net::UdpSocket;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy_replicon::prelude::{ConnectedClient, DisconnectRequest, Replicated};

use super::client::ServerTransform;
use super::{
    CLIENT_INPUT_TIMEOUT_SECONDS, ClientInputWatchdog, NetPlugin, PredictedLocal, RenetClient,
    RenetServer, lobby_snapshot,
};
use crate::arena::Arena;
use crate::collision::StaticColliders;
use crate::combat::{
    Bullet, Dead, Health, ProjectileKind, ProjectileLaunch, ProjectileVisual, Velocity,
};
use crate::fx::{FxEvent, FxInbox, FxOutbox};
use crate::gameplay::{ActiveGameMode, MatchStats, ObjectiveStatus};
use crate::inventory::{
    Inventory, InventoryNotice, SLOT_COUNT, TURRET_SLOT_BASE, TURRET_WEAPON_INDEX,
    WEAPON_SLOT_BASE, process_inventory_ops,
};
use crate::items::{GroundItem, GroundWeapon, ItemDefs, ItemId, ItemStack, spawn_ground_item};
use crate::pickup::process_pickups;
use crate::player::{Aim, InputQueue, MoveIntent, Player, PlayerOwner, Stamina};
use crate::rate_limit::ActionLimits;
use crate::session::{
    InputAck, InviteKey, MatchFinished, MatchResult, PlayerAction, PlayerInput, PlayerSlot,
    SessionCommand, SessionRole, SessionState, SlotAction,
};
use crate::states::{GameState, Paused};
use crate::turret::Turret;
use crate::turret_inventory::TurretInventory;
use crate::weapon::{Weapon, WeaponItem, WeaponKind};

fn lobby_app(session: SessionState) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin))
        .insert_state(GameState::Lobby)
        .init_resource::<Paused>()
        .init_resource::<ActiveGameMode>()
        .init_resource::<ObjectiveStatus>()
        .init_resource::<MatchStats>()
        .add_message::<SessionCommand>()
        .add_message::<MatchFinished>()
        .add_message::<SlotAction>()
        .insert_resource(session)
        .add_plugins(NetPlugin);
    app.finish();
    app
}

/// A free local UDP port, never the same one twice in this test process. The probe
/// socket is released before the host binds the port, so without the bookkeeping two
/// parallel tests could be handed the same port and connect to each other's host.
fn unused_port() -> u16 {
    static HANDED_OUT: std::sync::Mutex<Vec<u16>> = std::sync::Mutex::new(Vec::new());
    loop {
        let socket = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
        let port = socket.local_addr().unwrap().port();
        let mut handed_out = HANDED_OUT.lock().unwrap();
        if !handed_out.contains(&port) {
            handed_out.push(port);
            return port;
        }
    }
}

#[test]
fn server_bind_address_matches_the_advertised_ip_family() {
    assert_eq!(
        super::server_bind_address("192.168.1.10:7777".parse().unwrap()),
        "0.0.0.0:7777".parse().unwrap()
    );
    assert_eq!(
        super::server_bind_address("[2001:db8::1]:7777".parse().unwrap()),
        "[::]:7777".parse().unwrap()
    );
}

fn connected_lobby_apps() -> (App, App) {
    let endpoint = format!("127.0.0.1:{}", unused_port()).parse().unwrap();
    let mut host = SessionState::default();
    host.begin_host(
        "Dustwind".to_string(),
        endpoint,
        InviteKey(" shared 🔐 test key ".repeat(128)),
    );
    let mut server_app = lobby_app(host);
    server_app.update();
    let invite_key = server_app
        .world()
        .resource::<SessionState>()
        .invite_key
        .clone()
        .expect("host should create an invite key");

    let mut client = SessionState::default();
    client.begin_join(endpoint, invite_key);

    let mut client_app = lobby_app(client);

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut connected = false;
    while Instant::now() < deadline {
        server_app.update();
        client_app.update();

        connected |= client_app.world().resource::<RenetClient>().is_connected();
        let client_session = client_app.world().resource::<SessionState>();
        if connected && client_session.roster.len() == 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    assert!(connected, "client did not connect");
    (server_app, client_app)
}

fn spawn_test_player(app: &mut App, slot: PlayerSlot, health: f32) {
    app.world_mut().spawn((
        Replicated,
        Transform::default(),
        Player,
        PlayerOwner(slot),
        Health::new(health),
        Stamina::default(),
        Aim::default(),
        MoveIntent::default(),
        InputAck::default(),
    ));
}

fn enter_playing(app: &mut App) {
    app.world_mut()
        .resource_mut::<NextState<GameState>>()
        .set(GameState::Playing);
    app.update();
    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::Playing
    );
}

fn disconnect_the_client(server_app: &mut App) {
    let mut clients = server_app
        .world_mut()
        .query_filtered::<Entity, With<ConnectedClient>>();
    let client = clients
        .single(server_app.world())
        .expect("server should have a connected client");
    server_app
        .world_mut()
        .write_message(DisconnectRequest { client });
}

fn client_player_is_dormant(app: &mut App) -> bool {
    let mut players = app.world_mut().query::<(
        &PlayerOwner,
        Option<&Dead>,
        Option<&super::DisconnectedPlayer>,
    )>();
    players
        .iter(app.world())
        .any(|(owner, dead, disconnected)| {
            owner.0 == PlayerSlot::Client && dead.is_some() && disconnected.is_some()
        })
}

#[test]
fn lobby_snapshot_matches_the_hosted_session() {
    let mut session = SessionState::default();
    session.begin_host(
        "Dustwind".to_string(),
        "192.168.1.10:7777".parse().unwrap(),
        InviteKey("shared test key".to_string()),
    );

    let empty = lobby_snapshot(&session);
    assert_eq!(empty.server_name, "Dustwind");
    assert_eq!(empty.roster.len(), 1);
    assert!(!empty.can_start);

    session.add_client();
    let ready = lobby_snapshot(&session);
    assert_eq!(ready.roster.len(), 2);
    assert!(ready.can_start);
}

#[test]
fn match_stats_update_copies_the_kill_count() {
    let stats = MatchStats { kills: 12 };

    assert_eq!(super::MatchStatsUpdate::from(&stats).kills, 12);
}

#[test]
fn host_lobby_boots_the_network_stack() {
    let mut session = SessionState::default();
    session.begin_host(
        "Dustwind".to_string(),
        "127.0.0.1:0".parse().unwrap(),
        InviteKey("shared test key".to_string()),
    );
    let mut app = lobby_app(session);

    app.update();
    app.update();

    assert!(app.world().get_resource::<RenetServer>().is_some());
    assert!(app.world().resource::<SessionState>().invite_key.is_some());
}

#[test]
fn server_rejects_a_client_with_the_wrong_invite_key() {
    let endpoint = format!("127.0.0.1:{}", unused_port()).parse().unwrap();
    let mut host = SessionState::default();
    host.begin_host(
        "Dustwind".to_string(),
        endpoint,
        InviteKey("correct key".to_string()),
    );
    let mut server_app = lobby_app(host);
    server_app.update();

    let mut client = SessionState::default();
    client.begin_join(endpoint, InviteKey("wrong key".to_string()));
    let mut client_app = lobby_app(client);

    let deadline = Instant::now() + Duration::from_millis(250);
    while Instant::now() < deadline {
        server_app.update();
        client_app.update();
        std::thread::sleep(Duration::from_millis(5));
    }

    assert!(!client_app.world().resource::<RenetClient>().is_connected());
    assert!(server_app.world().resource::<SessionState>().roster.len() == 1);
}

#[test]
fn stale_client_input_is_cleared_after_timeout() {
    let (mut server_app, _client_app) = connected_lobby_apps();
    server_app.world_mut().spawn((
        Transform::default(),
        Player,
        PlayerOwner(PlayerSlot::Client),
        Health::new(100.0),
        Stamina::default(),
        Aim::default(),
        MoveIntent {
            dir: Vec2::X,
            sprint: true,
            fire: true,
        },
        InputAck::default(),
    ));
    server_app
        .world_mut()
        .resource_mut::<ClientInputWatchdog>()
        .seconds_since_input = CLIENT_INPUT_TIMEOUT_SECONDS;

    server_app.update();

    let mut players = server_app
        .world_mut()
        .query::<(&PlayerOwner, &MoveIntent)>();
    let (_, intent) = players
        .iter(server_app.world())
        .find(|(owner, _)| owner.0 == PlayerSlot::Client)
        .expect("client player should remain present");
    assert_eq!(intent.dir, Vec2::ZERO);
    assert!(!intent.sprint);
    assert!(!intent.fire);
}

#[test]
fn client_lobby_boots_the_network_stack() {
    let mut session = SessionState::default();
    session.begin_join(
        "127.0.0.1:7777".parse().unwrap(),
        InviteKey("shared test key".to_string()),
    );
    let mut app = lobby_app(session);

    app.update();
    app.update();

    assert!(app.world().get_resource::<RenetClient>().is_some());
}

#[test]
fn host_and_client_exchange_a_lobby_snapshot() {
    let (server_app, client_app) = connected_lobby_apps();

    let host_session = server_app.world().resource::<SessionState>();
    let client_session = client_app.world().resource::<SessionState>();
    assert_eq!(host_session.roster.len(), 2);
    assert_eq!(client_session.roster.len(), 2);
    assert_eq!(client_session.server_name, "Dustwind");
    assert_eq!(client_session.role, SessionRole::Client);
}

#[test]
fn match_lifecycle_messages_move_the_client_between_states() {
    let (mut server_app, mut client_app) = connected_lobby_apps();

    server_app
        .world_mut()
        .resource_mut::<NextState<GameState>>()
        .set(GameState::Playing);

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut started = false;
    while Instant::now() < deadline {
        server_app.update();
        client_app.update();

        started = *client_app.world().resource::<State<GameState>>().get() == GameState::Playing;
        if started {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(started, "client did not receive MatchStarted");

    server_app.world_mut().write_message(MatchFinished {
        result: MatchResult::Victory,
    });

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut ended = false;
    while Instant::now() < deadline {
        server_app.update();
        client_app.update();

        ended = *client_app.world().resource::<State<GameState>>().get() == GameState::Lobby;
        if ended {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(ended, "client did not receive MatchEnded");
    assert_eq!(
        client_app.world().resource::<SessionState>().last_result,
        Some(MatchResult::Victory)
    );
}

#[test]
fn host_replicates_players_and_applies_client_input() {
    let (mut server_app, mut client_app) = connected_lobby_apps();

    server_app.world_mut().spawn((
        Replicated,
        Transform::from_xyz(40.0, -12.0, 0.0),
        Player,
        PlayerOwner(PlayerSlot::Client),
        Health::new(100.0),
        Stamina::default(),
        Aim::default(),
        MoveIntent::default(),
        InputAck::default(),
        InputQueue::default(),
    ));

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut replicated = false;
    while Instant::now() < deadline {
        server_app.update();
        client_app.update();

        let mut owners = client_app.world_mut().query::<&PlayerOwner>();
        replicated = owners
            .iter(client_app.world())
            .any(|owner| owner.0 == PlayerSlot::Client);
        if replicated {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(replicated, "client did not receive the player");

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut applied = false;
    while Instant::now() < deadline {
        client_app.world_mut().write_message(PlayerInput {
            seq: 1,
            dt: 1.0 / 60.0,
            movement: Vec2::X,
            sprint: true,
            aim: 0.5,
            fire: true,
            interact: None,
        });
        server_app.update();
        client_app.update();

        let mut players = server_app.world_mut().query::<&MoveIntent>();
        applied = players
            .iter(server_app.world())
            .any(|intent| intent.dir == Vec2::X && intent.sprint && intent.fire);
        if applied {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(applied, "client input did not reach the host");

    let mut players = server_app
        .world_mut()
        .query::<(&PlayerOwner, &Aim, &MoveIntent, &InputAck)>();
    let (_, aim, intent, ack) = players
        .iter(server_app.world())
        .find(|(owner, _, _, _)| owner.0 == PlayerSlot::Client)
        .unwrap();
    assert_eq!(aim.angle, 0.5);
    assert!(intent.sprint);
    assert!(intent.fire);
    assert_eq!(ack.seq, 1);
    let mut queues = server_app.world_mut().query::<&InputQueue>();
    let queue = queues.single(server_app.world()).unwrap();
    assert_eq!(queue.0.len(), 1, "each input is queued once for simulation");
    assert_eq!(queue.0[0].dt, 1.0 / 60.0);
    assert_eq!(
        server_app
            .world()
            .resource::<ClientInputWatchdog>()
            .seconds_since_input,
        0.0
    );
}

#[test]
fn leaving_the_lobby_notifies_the_host() {
    let (mut server_app, mut client_app) = connected_lobby_apps();

    client_app
        .world_mut()
        .resource_mut::<SessionState>()
        .reset();

    let deadline = Instant::now() + Duration::from_secs(2);
    let mut removed = false;
    while Instant::now() < deadline {
        server_app.update();
        client_app.update();

        let session = server_app.world().resource::<SessionState>();
        removed = session.roster.len() == 1 && !session.can_start();
        if removed {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    assert!(
        removed,
        "host did not clear the departed guest from the lobby"
    );
    assert_eq!(
        *server_app.world().resource::<State<GameState>>().get(),
        GameState::Lobby
    );
    assert!(server_app.world().get_resource::<RenetServer>().is_some());
}

#[test]
fn client_disconnect_keeps_the_host_playing_solo() {
    let (mut server_app, _client_app) = connected_lobby_apps();
    spawn_test_player(&mut server_app, PlayerSlot::Host, 100.0);
    spawn_test_player(&mut server_app, PlayerSlot::Client, 100.0);
    enter_playing(&mut server_app);

    disconnect_the_client(&mut server_app);

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut solo = false;
    while Instant::now() < deadline {
        server_app.update();

        let client_is_dormant = client_player_is_dormant(&mut server_app);
        let session = server_app.world().resource::<SessionState>();
        solo = client_is_dormant && session.roster.len() == 1 && session.last_result.is_none();
        if solo {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    assert!(
        solo,
        "host did not deactivate the disconnected player and continue"
    );
    assert_eq!(
        *server_app.world().resource::<State<GameState>>().get(),
        GameState::Playing
    );
    assert!(server_app.world().get_resource::<RenetServer>().is_some());
    assert_eq!(
        server_app.world().resource::<SessionState>().notice,
        "SURVIVOR 2 DISCONNECTED - CONTINUING SOLO"
    );
}

#[test]
fn disconnected_client_can_rejoin_the_active_match() {
    let (mut server_app, mut old_client_app) = connected_lobby_apps();
    let server_session = server_app.world().resource::<SessionState>();
    let endpoint = server_session.endpoint.unwrap();
    let invite_key = server_session.invite_key.clone().unwrap();
    spawn_test_player(&mut server_app, PlayerSlot::Host, 100.0);
    spawn_test_player(&mut server_app, PlayerSlot::Client, 64.0);
    enter_playing(&mut server_app);

    let initial_deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < initial_deadline {
        server_app.update();
        old_client_app.update();
        if *old_client_app.world().resource::<State<GameState>>().get() == GameState::Playing {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    disconnect_the_client(&mut server_app);
    let disconnect_deadline = Instant::now() + Duration::from_secs(5);
    let mut old_client_can_retry = false;
    while Instant::now() < disconnect_deadline {
        server_app.update();
        old_client_app.update();
        let session = old_client_app.world().resource::<SessionState>();
        old_client_can_retry = session.phase == crate::session::SessionPhase::Failed
            && session.endpoint == Some(endpoint)
            && *old_client_app.world().resource::<State<GameState>>().get() == GameState::Lobby;
        if old_client_can_retry && server_app.world().resource::<SessionState>().roster.len() == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        old_client_can_retry,
        "disconnected client did not return to retry UI"
    );
    server_app
        .world_mut()
        .resource_mut::<ObjectiveStatus>()
        .set("WAVE 05 // REJOIN STATE");
    server_app.world_mut().resource_mut::<MatchStats>().kills = 42;

    let mut reconnecting = SessionState::default();
    reconnecting.begin_join(endpoint, invite_key);
    let mut rejoining_client_app = lobby_app(reconnecting);
    let rejoin_deadline = Instant::now() + Duration::from_secs(5);
    let mut rejoined_playing = false;
    while Instant::now() < rejoin_deadline {
        server_app.update();
        rejoining_client_app.update();
        rejoined_playing = *rejoining_client_app
            .world()
            .resource::<State<GameState>>()
            .get()
            == GameState::Playing
            && rejoining_client_app
                .world()
                .resource::<SessionState>()
                .server_name
                == "Dustwind"
            && rejoining_client_app
                .world()
                .resource::<ObjectiveStatus>()
                .text
                == "WAVE 05 // REJOIN STATE"
            && rejoining_client_app.world().resource::<MatchStats>().kills == 42;
        if rejoined_playing {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    assert!(
        rejoined_playing,
        "rejoining client did not resume the match"
    );
    assert_eq!(
        server_app.world().resource::<SessionState>().roster.len(),
        2
    );
    let mut players = server_app.world_mut().query::<(
        &PlayerOwner,
        &Health,
        Option<&Dead>,
        Option<&super::DisconnectedPlayer>,
    )>();
    let (_, health, dead, disconnected) = players
        .iter(server_app.world())
        .find(|(owner, _, _, _)| owner.0 == PlayerSlot::Client)
        .expect("client player should be restored");
    assert_eq!(health.current, 64.0);
    assert!(dead.is_none());
    assert!(disconnected.is_none());
    assert_eq!(
        *server_app.world().resource::<State<GameState>>().get(),
        GameState::Playing
    );
}

#[test]
fn client_disconnect_after_host_death_ends_the_match() {
    let (mut server_app, _client_app) = connected_lobby_apps();
    spawn_test_player(&mut server_app, PlayerSlot::Host, 0.0);
    spawn_test_player(&mut server_app, PlayerSlot::Client, 100.0);
    enter_playing(&mut server_app);

    disconnect_the_client(&mut server_app);

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut ended = false;
    while Instant::now() < deadline {
        server_app.update();

        ended = *server_app.world().resource::<State<GameState>>().get() == GameState::Lobby;
        if ended {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    assert!(
        ended,
        "host did not end the match after losing its only survivor"
    );
    assert_eq!(
        server_app.world().resource::<SessionState>().last_result,
        Some(MatchResult::Defeat)
    );
}

#[test]
fn fx_events_reach_the_client() {
    let (mut server_app, mut client_app) = connected_lobby_apps();

    server_app
        .world_mut()
        .resource_mut::<NextState<GameState>>()
        .set(GameState::Playing);

    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        server_app.update();
        client_app.update();
        if *client_app.world().resource::<State<GameState>>().get() == GameState::Playing {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    server_app
        .world_mut()
        .resource_mut::<FxOutbox>()
        .add(FxEvent::impact(Vec2::new(8.0, 4.0)));

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut received = false;
    while Instant::now() < deadline {
        server_app.update();
        client_app.update();
        received = client_app
            .world()
            .resource::<FxInbox>()
            .events
            .iter()
            .any(|event| matches!(event, FxEvent::Impact { position } if *position == Vec2::new(8.0, 4.0)));
        if received {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    assert!(received, "client did not receive the FX event");
}

#[test]
fn projectiles_replicate_their_launch_once_and_not_their_movement() {
    let (mut server_app, mut client_app) = connected_lobby_apps();
    enter_playing(&mut server_app);

    let launch_transform =
        Transform::from_xyz(10.0, 20.0, 150.0).with_rotation(Quat::from_rotation_z(0.5));
    let bullet = server_app
        .world_mut()
        .spawn((
            launch_transform,
            Velocity(Vec2::new(100.0, 0.0)),
            Bullet {
                damage: 1.0,
                radius: 2.0,
                knockback: 0.0,
                friendly: true,
            },
            ProjectileVisual {
                kind: ProjectileKind::Player,
            },
        ))
        .id();

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut received = None;
    while Instant::now() < deadline {
        server_app.update();
        client_app.update();

        let mut launches = client_app
            .world_mut()
            .query::<(Entity, &ProjectileLaunch)>();
        received = launches
            .iter(client_app.world())
            .next()
            .map(|(entity, launch)| (entity, *launch));
        if received.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let (client_bullet, launch) = received.expect("client did not receive the projectile");
    assert_eq!(
        launch,
        ProjectileLaunch::new(&launch_transform, Vec2::new(100.0, 0.0))
    );

    // The host keeps moving the bullet, but clients are not told about it.
    for step in 1..=20 {
        server_app
            .world_mut()
            .entity_mut(bullet)
            .insert(Transform::from_xyz(10.0 + step as f32 * 30.0, 20.0, 150.0));
        server_app.update();
        client_app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        client_app.world().get::<Transform>(client_bullet).is_none(),
        "bullet movement must not be replicated"
    );
}

#[test]
fn predicted_local_redirects_replicated_transform() {
    let (mut server_app, mut client_app) = connected_lobby_apps();

    let server_entity = server_app
        .world_mut()
        .spawn((
            Replicated,
            Transform::from_xyz(40.0, -12.0, 0.0),
            Player,
            PlayerOwner(PlayerSlot::Client),
        ))
        .id();

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut client_entity = None;
    while Instant::now() < deadline {
        server_app.update();
        client_app.update();

        let mut players = client_app.world_mut().query::<(Entity, &PlayerOwner)>();
        client_entity = players
            .iter(client_app.world())
            .find(|(_, owner)| owner.0 == PlayerSlot::Client)
            .map(|(entity, _)| entity);
        if client_entity.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let client_entity = client_entity.expect("client did not receive the player");

    client_app.world_mut().entity_mut(client_entity).insert((
        PredictedLocal,
        ServerTransform(Transform::from_xyz(40.0, -12.0, 0.0)),
    ));
    client_app
        .world_mut()
        .entity_mut(client_entity)
        .insert(Transform::from_xyz(900.0, 900.0, 0.0));

    server_app
        .world_mut()
        .entity_mut(server_entity)
        .insert(Transform::from_xyz(70.0, 5.0, 0.0));

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut redirected = false;
    while Instant::now() < deadline {
        server_app.update();
        client_app.update();

        let entity_ref = client_app.world().entity(client_entity);
        let server = entity_ref.get::<ServerTransform>().unwrap();
        let local = entity_ref.get::<Transform>().unwrap();
        redirected = server.0.translation.xy() == Vec2::new(70.0, 5.0)
            && local.translation.xy() == Vec2::new(900.0, 900.0);
        if redirected {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    assert!(
        redirected,
        "replicated transform overwrote the predicted transform"
    );
}

// --- A vendég oldali inventory útvonalak valódi hálózaton -----------------------

#[derive(Resource, Default)]
struct GuestNotices(Vec<InventoryNotice>);

fn collect_guest_notices(
    mut notices: MessageReader<InventoryNotice>,
    mut seen: ResMut<GuestNotices>,
) {
    seen.0.extend(notices.read().copied());
}

/// Mindkét appot addig lépteti, amíg a feltétel teljesül (vagy lejár az idő).
fn pump_until(
    server_app: &mut App,
    client_app: &mut App,
    what: &str,
    mut done: impl FnMut(&mut App, &mut App) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        server_app.update();
        client_app.update();
        if done(server_app, client_app) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out: {what}");
}

/// Host + vendég, a host oldalon a felvétel/inventory rendszerekkel és egy-egy játékossal.
fn inventory_apps() -> (App, App, Entity) {
    let (mut server_app, mut client_app) = connected_lobby_apps();
    server_app
        .init_resource::<ItemDefs>()
        .init_resource::<Arena>()
        .init_resource::<StaticColliders>()
        .init_resource::<ActionLimits>()
        .add_systems(Update, (process_pickups, process_inventory_ops));
    client_app
        .init_resource::<GuestNotices>()
        .add_systems(Update, collect_guest_notices);

    spawn_test_player(&mut server_app, PlayerSlot::Host, 100.0);
    let rifle = WeaponItem::full(WeaponKind::RifleAutoG36);
    let guest = server_app
        .world_mut()
        .spawn((
            Replicated,
            Transform::default(),
            Player,
            PlayerOwner(PlayerSlot::Client),
            Health::new(100.0),
            Aim::default(),
            Inventory::with_weapons([
                Some(rifle),
                Some(WeaponItem::full(WeaponKind::SmgKrissVector)),
            ]),
            Weapon::equipped(rifle),
        ))
        .id();
    pump_until(
        &mut server_app,
        &mut client_app,
        "guest player replicated",
        |_, client| guest_inventory(client).is_some(),
    );
    (server_app, client_app, guest)
}

fn guest_inventory(app: &mut App) -> Option<Inventory> {
    let mut players = app.world_mut().query::<(&PlayerOwner, &Inventory)>();
    players
        .iter(app.world())
        .find(|(owner, _)| owner.0 == PlayerSlot::Client)
        .map(|(_, inventory)| inventory.clone())
}

fn ground_stacks(app: &mut App) -> Vec<ItemStack> {
    let mut items = app.world_mut().query::<&GroundItem>();
    items.iter(app.world()).map(|item| item.stack).collect()
}

#[test]
fn a_guest_pickup_request_fills_its_replicated_inventory() {
    let (mut server_app, mut client_app, _) = inventory_apps();
    spawn_ground_item(
        &mut server_app.world_mut().commands(),
        ItemStack::new(ItemId::Battery, 3),
        Vec2::new(6.0, 0.0),
    );
    pump_until(
        &mut server_app,
        &mut client_app,
        "item replicated",
        |_, c| !ground_stacks(c).is_empty(),
    );

    client_app.world_mut().write_message(PlayerAction::Pickup);

    pump_until(&mut server_app, &mut client_app, "pickup result", |_, c| {
        guest_inventory(c)
            .is_some_and(|inv| inv.slots[0] == Some(ItemStack::new(ItemId::Battery, 3)))
    });
    pump_until(&mut server_app, &mut client_app, "item removed", |_, c| {
        ground_stacks(c).is_empty()
    });
}

#[test]
fn a_guest_with_a_full_inventory_is_told_so() {
    let (mut server_app, mut client_app, guest) = inventory_apps();
    server_app
        .world_mut()
        .get_mut::<Inventory>(guest)
        .unwrap()
        .slots = [Some(ItemStack::new(ItemId::Battery, 5)); SLOT_COUNT];
    spawn_ground_item(
        &mut server_app.world_mut().commands(),
        ItemStack::new(ItemId::Battery, 1),
        Vec2::new(6.0, 0.0),
    );
    pump_until(
        &mut server_app,
        &mut client_app,
        "item replicated",
        |_, c| !ground_stacks(c).is_empty(),
    );

    client_app.world_mut().write_message(PlayerAction::Pickup);

    pump_until(&mut server_app, &mut client_app, "full notice", |_, c| {
        c.world()
            .resource::<GuestNotices>()
            .0
            .contains(&InventoryNotice::Full)
    });
    assert_eq!(
        ground_stacks(&mut server_app).len(),
        1,
        "a tárgy a földön marad"
    );
}

#[test]
fn guest_drag_and_drop_moves_and_throws_items_through_the_host() {
    let (mut server_app, mut client_app, guest) = inventory_apps();
    server_app
        .world_mut()
        .get_mut::<Inventory>(guest)
        .unwrap()
        .slots[0] = Some(ItemStack::new(ItemId::Battery, 4));
    pump_until(
        &mut server_app,
        &mut client_app,
        "inventory replicated",
        |_, c| guest_inventory(c).is_some_and(|inv| inv.slots[0].is_some()),
    );

    client_app
        .world_mut()
        .write_message(PlayerAction::MoveItem {
            from: 0,
            to: 7,
            amount: 4,
        });
    pump_until(&mut server_app, &mut client_app, "move result", |_, c| {
        guest_inventory(c).is_some_and(|inv| {
            inv.slots[0].is_none() && inv.slots[7] == Some(ItemStack::new(ItemId::Battery, 4))
        })
    });

    client_app
        .world_mut()
        .write_message(PlayerAction::DropItem { slot: 7, amount: 3 });
    pump_until(&mut server_app, &mut client_app, "drop result", |_, c| {
        guest_inventory(c)
            .is_some_and(|inv| inv.slots[7] == Some(ItemStack::new(ItemId::Battery, 1)))
            && ground_stacks(c) == [ItemStack::new(ItemId::Battery, 3)]
    });
}

fn ground_weapons(app: &mut App) -> Vec<WeaponItem> {
    let mut weapons = app.world_mut().query::<&GroundWeapon>();
    weapons
        .iter(app.world())
        .map(|ground| ground.weapon)
        .collect()
}

#[test]
fn a_guest_drops_a_weapon_but_never_the_last_one() {
    let (mut server_app, mut client_app, _) = inventory_apps();
    let drop_first = PlayerAction::DropItem {
        slot: WEAPON_SLOT_BASE as u8,
        amount: 1,
    };

    client_app.world_mut().write_message(drop_first);
    pump_until(
        &mut server_app,
        &mut client_app,
        "weapon on the ground",
        |_, c| {
            ground_weapons(c) == [WeaponItem::full(WeaponKind::RifleAutoG36)]
                && guest_inventory(c)
                    .is_some_and(|inv| inv.weapons[0].is_none() && inv.active_weapon == 1)
        },
    );

    client_app
        .world_mut()
        .write_message(PlayerAction::DropItem {
            slot: WEAPON_SLOT_BASE as u8 + 1,
            amount: 1,
        });
    pump_until(
        &mut server_app,
        &mut client_app,
        "last weapon notice",
        |_, c| {
            c.world()
                .resource::<GuestNotices>()
                .0
                .contains(&InventoryNotice::LastWeapon)
        },
    );
    assert_eq!(
        ground_weapons(&mut server_app).len(),
        1,
        "a Kriss a vendégnél marad"
    );
}

fn guest_turret(app: &mut App) -> Option<TurretInventory> {
    let mut turrets = app.world_mut().query::<&TurretInventory>();
    turrets.iter(app.world()).next().cloned()
}

#[test]
fn a_guest_loads_ammo_into_a_turret_and_swaps_its_gun_over_the_network() {
    let (mut server_app, mut client_app, guest) = inventory_apps();
    server_app
        .world_mut()
        .get_mut::<Inventory>(guest)
        .unwrap()
        .slots[0] = Some(ItemStack::new(ItemId::Ammo, 3));
    server_app.world_mut().spawn((
        Replicated,
        Turret::basic(),
        TurretInventory::starting(),
        Transform::from_xyz(20.0, 0.0, 0.0),
    ));
    pump_until(
        &mut server_app,
        &mut client_app,
        "turret replicated",
        |_, c| {
            guest_turret(c).is_some()
                && guest_inventory(c).is_some_and(|inv| inv.slots[0].is_some())
        },
    );
    let turret_cell = TURRET_SLOT_BASE as u8 + 1;

    client_app
        .world_mut()
        .write_message(PlayerAction::MoveItem {
            from: 0,
            to: turret_cell,
            amount: 3,
        });
    pump_until(
        &mut server_app,
        &mut client_app,
        "ammo in the turret",
        |_, c| {
            guest_turret(c)
                .is_some_and(|turret| turret.slots[1] == Some(ItemStack::new(ItemId::Ammo, 3)))
                && guest_inventory(c).is_some_and(|inv| inv.slots[0].is_none())
        },
    );

    client_app
        .world_mut()
        .write_message(PlayerAction::MoveItem {
            from: WEAPON_SLOT_BASE as u8 + 1,
            to: TURRET_WEAPON_INDEX as u8,
            amount: 1,
        });
    pump_until(&mut server_app, &mut client_app, "weapon swap", |_, c| {
        guest_turret(c).is_some_and(|turret| turret.weapon.kind == WeaponKind::SmgKrissVector)
            && guest_inventory(c)
                .is_some_and(|inv| inv.weapons[1].map(|w| w.kind) == Some(WeaponKind::RifleAutoG36))
    });
}
