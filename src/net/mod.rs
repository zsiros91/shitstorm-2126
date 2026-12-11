use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::time::SystemTime;

use bevy::prelude::*;
use bevy_replicon::prelude::*;
use bevy_replicon::shared::replication::registry::receive_fns::default_remove;
use bevy_replicon_renet::{
    RenetChannelsExt, RenetClient, RenetServer, RepliconRenetPlugins,
    netcode::{
        ClientAuthentication, ConnectToken, NetcodeClientTransport, NetcodeServerTransport,
        ServerAuthentication, ServerConfig,
    },
    renet::ConnectionConfig,
};

use crate::combat::{Bullet, Dead, Health, ProjectileLaunch, ProjectileVisual, Velocity};
use crate::enemy::{Enemy, EnemyVisual};
use crate::fx::{FxEvent, FxInbox, FxOutbox};
use crate::gameplay::{ActiveGameMode, MatchStats, ObjectiveStatus};
use crate::interaction::{InteractIntent, InteractProgress};
use crate::inventory::Inventory;
use crate::inventory::InventoryNotice;
use crate::items::{GroundItem, GroundWeapon};
use crate::player::{
    Aim, InputQueue, MoveIntent, Player, PlayerOwner, QueuedInput, Stamina, WalkAnim,
};
use crate::session::{
    InputAck, InviteKey, MAX_CLIENTS, MAX_INPUT_DT, MatchFinished, MatchResult, PROTOCOL_ID,
    PlayerAction, PlayerInput, PlayerSlot, SessionPhase, SessionRole, SessionState, SlotAction,
};
use crate::states::{GameSet, GameState};
use crate::turret::{Battery, Turret, TurretState};
use crate::turret_inventory::TurretInventory;
use crate::weapon::WeaponState;

mod client;
mod protocol;

pub(crate) use client::{ClientPrediction, Interpolated, PredictedLocal};
pub use protocol::{LobbySnapshot, MatchEnded, MatchStarted, MatchStatsUpdate, ObjectiveUpdate};

const CONNECT_TIMEOUT: f32 = 10.0;
const CLIENT_INPUT_TIMEOUT_SECONDS: f32 = 0.25;

#[derive(Resource, Default)]
struct ClientTracking {
    was_connected: bool,
    elapsed: f32,
}

#[derive(Resource, Default)]
struct ClientInputWatchdog {
    seconds_since_input: f32,
}

#[derive(Component)]
pub(crate) struct DisconnectedPlayer {
    was_dead: bool,
}

pub struct NetPlugin;

impl Plugin for NetPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((RepliconPlugins, RepliconRenetPlugins))
            // Projectiles fly in a straight line, so clients get their launch state once
            // (`ProjectileLaunch`) instead of a `Transform` update every tick.
            .replicate_filtered::<Transform, Without<Bullet>>()
            .replicate::<ProjectileLaunch>()
            .replicate::<Player>()
            .replicate::<PlayerOwner>()
            .replicate::<Health>()
            .replicate::<Dead>()
            .replicate::<Stamina>()
            .replicate::<Aim>()
            .replicate::<WalkAnim>()
            .replicate::<WeaponState>()
            .replicate::<EnemyVisual>()
            .replicate::<ProjectileVisual>()
            .replicate::<TurretState>()
            .replicate::<Battery>()
            .replicate::<TurretInventory>()
            .replicate::<Inventory>()
            .replicate::<GroundItem>()
            .replicate::<GroundWeapon>()
            .replicate::<InteractProgress>()
            .replicate::<InputAck>()
            .register_marker::<PredictedLocal>()
            .set_marker_fns::<PredictedLocal, Transform>(
                client::write_server_transform,
                default_remove::<Transform>,
            )
            .set_marker_fns::<PredictedLocal, Stamina>(
                client::ignore_server_write::<Stamina>,
                default_remove::<Stamina>,
            )
            .set_marker_fns::<PredictedLocal, WalkAnim>(
                client::ignore_server_write::<WalkAnim>,
                default_remove::<WalkAnim>,
            )
            .register_marker::<Interpolated>()
            .set_marker_fns::<Interpolated, Transform>(
                client::write_server_transform,
                default_remove::<Transform>,
            )
            .add_client_message::<PlayerInput>(Channel::Unreliable)
            .add_client_message::<PlayerAction>(Channel::Ordered)
            .add_server_message::<LobbySnapshot>(Channel::Ordered)
            .add_server_message::<MatchStarted>(Channel::Ordered)
            .add_server_message::<MatchEnded>(Channel::Ordered)
            .add_server_message::<ObjectiveUpdate>(Channel::Ordered)
            .add_server_message::<MatchStatsUpdate>(Channel::Ordered)
            .add_server_message::<InventoryNotice>(Channel::Ordered)
            .add_server_message::<FxEvent>(Channel::Unordered)
            .init_resource::<ClientTracking>()
            .init_resource::<ClientInputWatchdog>()
            .init_resource::<FxOutbox>()
            .init_resource::<FxInbox>()
            .add_systems(
                Update,
                (ensure_transport, cleanup_transport, sync_client_state),
            )
            .add_systems(Update, receive_lobby_snapshot)
            .add_systems(Update, receive_match_started)
            .add_systems(Update, receive_match_ended)
            .add_systems(Update, receive_objective_update)
            .add_systems(Update, receive_match_stats)
            .add_systems(Update, receive_fx_events.in_set(GameSet::Input))
            .add_systems(Update, broadcast_fx_events.in_set(GameSet::Ui))
            .add_systems(OnEnter(GameState::Lobby), send_lobby_snapshot)
            .add_systems(Update, broadcast_lobby_snapshot)
            .add_systems(OnEnter(GameState::Playing), send_match_started)
            .add_systems(Update, broadcast_objective)
            .add_systems(Update, broadcast_match_stats)
            .add_systems(Update, broadcast_match_end)
            .add_systems(Update, handle_authorized_clients)
            .add_systems(Update, handle_disconnected_clients)
            .add_systems(
                Update,
                (apply_client_input, apply_client_action).before(GameSet::Input),
            )
            .add_systems(
                Update,
                (
                    mark_players,
                    mark_enemies,
                    mark_projectiles,
                    mark_turrets,
                    mark_ground_items,
                )
                    .run_if(is_host),
            );
        client::add_systems(app);
    }
}

fn ensure_transport(
    mut commands: Commands,
    channels: Res<RepliconChannels>,
    mut session: ResMut<SessionState>,
    mut tracking: ResMut<ClientTracking>,
    server: Option<Res<RenetServer>>,
    client: Option<Res<RenetClient>>,
) {
    if session.is_host()
        && session.phase == SessionPhase::Hosting
        && server.is_none()
        && let (Some(endpoint), Some(invite_key)) = (session.endpoint, session.invite_key.clone())
    {
        match create_server(&channels, endpoint, invite_key) {
            Ok((server, transport)) => {
                commands.insert_resource(server);
                commands.insert_resource(transport);
                info!("hosting on {}", endpoint_label(&session));
            }
            Err(error) => {
                error!("could not host: {error}");
                session.phase = SessionPhase::Failed;
                session.notice = "COULD NOT HOST".to_string();
            }
        }
    }

    if session.role == SessionRole::Client
        && session.phase == SessionPhase::Connecting
        && client.is_none()
        && let Some(endpoint) = session.endpoint
        && let Some(invite_key) = session.invite_key.clone()
    {
        match create_client(&channels, endpoint, invite_key) {
            Ok((client, transport, client_id)) => {
                commands.insert_resource(client);
                commands.insert_resource(transport);
                tracking.was_connected = false;
                tracking.elapsed = 0.0;
                info!("connecting to {endpoint} as {client_id}");
            }
            Err(error) => {
                error!("could not connect: {error}");
                session.phase = SessionPhase::Failed;
                session.notice = "COULD NOT CONNECT".to_string();
            }
        }
    }
}

fn create_server(
    channels: &RepliconChannels,
    endpoint: SocketAddr,
    invite_key: InviteKey,
) -> Result<(RenetServer, NetcodeServerTransport), Box<dyn std::error::Error>> {
    let server_channels_config = channels.server_configs();
    let client_channels_config = channels.client_configs();
    let server = RenetServer::new(ConnectionConfig {
        server_channels_config,
        client_channels_config,
        ..Default::default()
    });
    let current_time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)?;
    let bind_address = server_bind_address(endpoint);
    let socket = UdpSocket::bind(bind_address)?;
    let config = ServerConfig {
        current_time,
        max_clients: MAX_CLIENTS,
        protocol_id: PROTOCOL_ID,
        authentication: ServerAuthentication::Secure {
            private_key: invite_key.derive_netcode_key(),
        },
        public_addresses: vec![endpoint],
    };
    let transport = NetcodeServerTransport::new(config, socket)?;
    Ok((server, transport))
}

fn server_bind_address(endpoint: SocketAddr) -> SocketAddr {
    match endpoint {
        SocketAddr::V4(_) => SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), endpoint.port()),
        SocketAddr::V6(_) => SocketAddr::new(Ipv6Addr::UNSPECIFIED.into(), endpoint.port()),
    }
}

fn create_client(
    channels: &RepliconChannels,
    endpoint: SocketAddr,
    invite_key: InviteKey,
) -> Result<(RenetClient, NetcodeClientTransport, u64), Box<dyn std::error::Error>> {
    let server_channels_config = channels.server_configs();
    let client_channels_config = channels.client_configs();
    let client = RenetClient::new(ConnectionConfig {
        server_channels_config,
        client_channels_config,
        ..Default::default()
    });
    let current_time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)?;
    let client_id = current_time.as_nanos() as u64;
    let connect_token = ConnectToken::generate(
        current_time,
        PROTOCOL_ID,
        300,
        client_id,
        15,
        vec![endpoint],
        None,
        &invite_key.derive_netcode_key(),
    )?;
    let authentication = ClientAuthentication::Secure { connect_token };
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    let transport = NetcodeClientTransport::new(current_time, authentication, socket)?;
    Ok((client, transport, client_id))
}

fn endpoint_label(session: &SessionState) -> String {
    session
        .endpoint
        .map(|endpoint| endpoint.to_string())
        .unwrap_or_else(|| format!("0.0.0.0:{}", crate::session::DEFAULT_PORT))
}

fn sync_client_state(
    time: Res<Time>,
    client_state: Option<Res<State<ClientState>>>,
    state: Res<State<GameState>>,
    mut session: ResMut<SessionState>,
    mut tracking: ResMut<ClientTracking>,
    mut next_state: ResMut<NextState<GameState>>,
    mut commands: Commands,
) {
    if session.role != SessionRole::Client {
        return;
    }
    let Some(client_state) = client_state else {
        return;
    };

    if *client_state.get() == ClientState::Connected {
        if !tracking.was_connected {
            tracking.was_connected = true;
            tracking.elapsed = 0.0;
            session.phase = SessionPhase::Connected;
            session.notice = "LINK ESTABLISHED".to_string();
        }
        return;
    }

    if tracking.was_connected {
        if *client_state.get() == ClientState::Disconnected {
            commands.remove_resource::<RenetClient>();
            commands.remove_resource::<NetcodeClientTransport>();
            tracking.was_connected = false;
            session.phase = SessionPhase::Failed;
            session.notice = "CONNECTION LOST - RETRY TO REJOIN".to_string();
            if *state.get() == GameState::Playing {
                next_state.set(GameState::Lobby);
            }
        }
        return;
    }

    if session.phase != SessionPhase::Connecting {
        return;
    }

    tracking.elapsed += time.delta_secs();
    if tracking.elapsed >= CONNECT_TIMEOUT {
        session.phase = SessionPhase::Failed;
        session.notice = "CONNECTION TIMED OUT".to_string();
        commands.remove_resource::<RenetClient>();
        commands.remove_resource::<NetcodeClientTransport>();
    }
}

fn cleanup_transport(
    mut commands: Commands,
    session: Res<SessionState>,
    mut tracking: ResMut<ClientTracking>,
    mut client_transport: Option<ResMut<NetcodeClientTransport>>,
    server: Option<ResMut<RenetServer>>,
    mut server_transport: Option<ResMut<NetcodeServerTransport>>,
) {
    if session.role != SessionRole::Offline {
        return;
    }
    if let Some(client_transport) = client_transport.as_mut() {
        client_transport.disconnect();
    }
    if let (Some(mut server), Some(server_transport)) = (server, server_transport.as_mut()) {
        server_transport.disconnect_all(&mut server);
    }
    commands.remove_resource::<RenetServer>();
    commands.remove_resource::<NetcodeServerTransport>();
    commands.remove_resource::<RenetClient>();
    commands.remove_resource::<NetcodeClientTransport>();
    tracking.was_connected = false;
    tracking.elapsed = 0.0;
}

fn send_lobby_snapshot(
    mut snapshots: MessageWriter<ToClients<LobbySnapshot>>,
    session: Res<SessionState>,
) {
    if !session.is_host() {
        return;
    }
    snapshots.write(ToClients {
        targets: SendTargets::CLIENTS_ONLY,
        message: lobby_snapshot(&session),
    });
}

fn broadcast_lobby_snapshot(
    mut snapshots: MessageWriter<ToClients<LobbySnapshot>>,
    session: Res<SessionState>,
    state: Res<State<GameState>>,
) {
    if *state.get() != GameState::Lobby || !session.is_host() || !session.is_changed() {
        return;
    }
    snapshots.write(ToClients {
        targets: SendTargets::CLIENTS_ONLY,
        message: lobby_snapshot(&session),
    });
}

fn lobby_snapshot(session: &SessionState) -> LobbySnapshot {
    LobbySnapshot {
        server_name: session.server_name.clone(),
        roster: session.roster.clone(),
        can_start: session.can_start(),
    }
}

fn receive_lobby_snapshot(
    mut snapshots: MessageReader<LobbySnapshot>,
    mut session: ResMut<SessionState>,
) {
    if session.role != SessionRole::Client {
        return;
    }
    for snapshot in snapshots.read() {
        session.server_name = snapshot.server_name.clone();
        session.roster = snapshot.roster.clone();
        session.phase = SessionPhase::Connected;
        session.notice.clear();
    }
}

fn send_match_started(
    mut started: MessageWriter<ToClients<MatchStarted>>,
    session: Res<SessionState>,
    mode: Res<ActiveGameMode>,
) {
    if !session.is_host() {
        return;
    }
    started.write(ToClients {
        targets: SendTargets::CLIENTS_ONLY,
        message: MatchStarted { mode: mode.0 },
    });
}

fn receive_match_started(
    mut started: MessageReader<MatchStarted>,
    mut session: ResMut<SessionState>,
    mut mode: ResMut<ActiveGameMode>,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    if session.role != SessionRole::Client || *state.get() != GameState::Lobby {
        return;
    }
    if let Some(message) = started.read().last() {
        session.mode = message.mode;
        mode.0 = message.mode;
        next_state.set(GameState::Playing);
    }
}

fn broadcast_objective(
    mut update: MessageWriter<ToClients<ObjectiveUpdate>>,
    objective: Res<ObjectiveStatus>,
    session: Res<SessionState>,
    state: Res<State<GameState>>,
) {
    if !session.is_host() || *state.get() != GameState::Playing || !objective.is_changed() {
        return;
    }
    update.write(ToClients {
        targets: SendTargets::CLIENTS_ONLY,
        message: ObjectiveUpdate {
            text: objective.text.clone(),
        },
    });
}

fn receive_objective_update(
    mut updates: MessageReader<ObjectiveUpdate>,
    mut objective: ResMut<ObjectiveStatus>,
    session: Res<SessionState>,
) {
    if session.role != SessionRole::Client {
        return;
    }
    if let Some(update) = updates.read().last() {
        objective.text = update.text.clone();
    }
}

fn broadcast_match_stats(
    mut update: MessageWriter<ToClients<MatchStatsUpdate>>,
    stats: Res<MatchStats>,
    session: Res<SessionState>,
    state: Res<State<GameState>>,
) {
    if !session.is_host() || *state.get() != GameState::Playing || !stats.is_changed() {
        return;
    }
    update.write(ToClients {
        targets: SendTargets::CLIENTS_ONLY,
        message: MatchStatsUpdate::from(&*stats),
    });
}

fn receive_match_stats(
    mut updates: MessageReader<MatchStatsUpdate>,
    stats: ResMut<MatchStats>,
    session: Res<SessionState>,
) {
    if session.role != SessionRole::Client {
        return;
    }
    let mut stats = stats;
    if let Some(update) = updates.read().last() {
        stats.kills = update.kills;
    }
}

fn broadcast_fx_events(
    mut fx: ResMut<FxOutbox>,
    mut events: MessageWriter<ToClients<FxEvent>>,
    session: Res<SessionState>,
) {
    for event in fx.events.drain(..) {
        if !session.is_host() {
            continue;
        }
        events.write(ToClients {
            targets: SendTargets::CLIENTS_ONLY,
            message: event,
        });
    }
}

fn receive_fx_events(
    mut events: MessageReader<FxEvent>,
    mut inbox: ResMut<FxInbox>,
    session: Res<SessionState>,
    state: Res<State<GameState>>,
) {
    if session.role != SessionRole::Client {
        inbox.events.clear();
        return;
    }
    if *state.get() != GameState::Playing {
        inbox.events.clear();
        return;
    }
    for event in events.read() {
        inbox.events.push(event.clone());
    }
}

fn broadcast_match_end(
    mut ended: MessageWriter<ToClients<MatchEnded>>,
    mut finished: MessageReader<MatchFinished>,
    session: Res<SessionState>,
) {
    if !session.is_host() {
        return;
    }
    for result in finished.read() {
        ended.write(ToClients {
            targets: SendTargets::CLIENTS_ONLY,
            message: MatchEnded {
                result: result.result,
            },
        });
    }
}

fn receive_match_ended(
    mut ended: MessageReader<MatchEnded>,
    mut session: ResMut<SessionState>,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    if session.role != SessionRole::Client || *state.get() != GameState::Playing {
        return;
    }
    if let Some(message) = ended.read().last() {
        session.last_result = Some(message.result);
        next_state.set(GameState::Lobby);
    }
}

fn handle_authorized_clients(
    clients: Query<Entity, Added<AuthorizedClient>>,
    mut commands: Commands,
    mut session: ResMut<SessionState>,
    state: Res<State<GameState>>,
    mode: Res<ActiveGameMode>,
    objective: Res<ObjectiveStatus>,
    stats: Res<MatchStats>,
    mut players: Query<(
        Entity,
        &PlayerOwner,
        &mut MoveIntent,
        Option<&DisconnectedPlayer>,
    )>,
    mut snapshots: MessageWriter<ToClients<LobbySnapshot>>,
    mut started: MessageWriter<ToClients<MatchStarted>>,
    mut objective_updates: MessageWriter<ToClients<ObjectiveUpdate>>,
    mut stats_updates: MessageWriter<ToClients<MatchStatsUpdate>>,
) {
    if !session.is_host() {
        return;
    }
    for entity in &clients {
        info!("client {entity} joined the lobby");
        session.add_client();
        if let Some((player_entity, _, mut intent, disconnected)) = players
            .iter_mut()
            .find(|(_, owner, _, _)| owner.0 == PlayerSlot::Client)
        {
            intent.dir = Vec2::ZERO;
            intent.sprint = false;
            intent.fire = false;
            if let Some(disconnected) = disconnected {
                if !disconnected.was_dead {
                    commands.entity(player_entity).remove::<Dead>();
                }
                commands
                    .entity(player_entity)
                    .remove::<DisconnectedPlayer>();
            }
        }
        snapshots.write(ToClients {
            targets: SendTargets::CLIENTS_ONLY,
            message: lobby_snapshot(&session),
        });
        if *state.get() == GameState::Playing {
            started.write(ToClients {
                targets: SendTargets::CLIENTS_ONLY,
                message: MatchStarted { mode: mode.0 },
            });
            objective_updates.write(ToClients {
                targets: SendTargets::CLIENTS_ONLY,
                message: ObjectiveUpdate {
                    text: objective.text.clone(),
                },
            });
            stats_updates.write(ToClients {
                targets: SendTargets::CLIENTS_ONLY,
                message: MatchStatsUpdate::from(&*stats),
            });
        }
    }
}

fn handle_disconnected_clients(
    mut removed: RemovedComponents<ConnectedClient>,
    mut commands: Commands,
    mut session: ResMut<SessionState>,
    state: Res<State<GameState>>,
    mut players: Query<(
        Entity,
        &PlayerOwner,
        &Health,
        &mut MoveIntent,
        Option<&Dead>,
    )>,
    mut finished: MessageWriter<MatchFinished>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    if !session.is_host() {
        return;
    }

    let mut disconnected = false;
    for _ in removed.read() {
        disconnected = true;
        session.remove_client();
    }
    if !disconnected {
        return;
    }

    for (entity, owner, health, mut intent, dead) in &mut players {
        if owner.0 == PlayerSlot::Client {
            intent.dir = Vec2::ZERO;
            intent.sprint = false;
            intent.fire = false;
            commands.entity(entity).insert((
                Dead,
                DisconnectedPlayer {
                    was_dead: dead.is_some() || health.current <= 0.0,
                },
            ));
        }
    }

    if *state.get() != GameState::Playing {
        session.notice = "SURVIVOR 2 LEFT".to_string();
        return;
    }

    let host_alive = players
        .iter()
        .any(|(_, owner, health, _, _)| owner.0 == PlayerSlot::Host && health.current > 0.0);
    if host_alive {
        info!("client disconnected; host continues solo");
        session.notice = "SURVIVOR 2 DISCONNECTED - CONTINUING SOLO".to_string();
        return;
    }

    let result = MatchResult::Defeat;
    session.last_result = Some(result);
    session.notice = "NO SURVIVORS REMAIN".to_string();
    finished.write(MatchFinished { result });
    next_state.set(GameState::Lobby);
}

fn apply_client_input(
    time: Res<Time>,
    mut inputs: MessageReader<FromClient<PlayerInput>>,
    mut watchdog: ResMut<ClientInputWatchdog>,
    mut players: Query<
        (
            &Transform,
            &PlayerOwner,
            &mut MoveIntent,
            &mut Aim,
            Option<&mut InputAck>,
            Option<&mut InputQueue>,
        ),
        Without<Dead>,
    >,
    mut interactions: Query<(&PlayerOwner, &mut InteractIntent), (With<Player>, Without<Dead>)>,
) {
    watchdog.seconds_since_input =
        (watchdog.seconds_since_input + time.delta_secs()).min(CLIENT_INPUT_TIMEOUT_SECONDS);
    let mut accepted_input = false;

    for FromClient { client_id, message } in inputs.read() {
        if !matches!(client_id, ClientId::Client(_)) {
            continue;
        }
        if !message.movement.is_finite() || !message.aim.is_finite() || !message.dt.is_finite() {
            continue;
        }
        let Some((transform, _, mut intent, mut aim, ack, queue)) = players
            .iter_mut()
            .find(|(_, owner, _, _, _, _)| owner.0 == PlayerSlot::Client)
        else {
            continue;
        };
        if ack.as_deref().is_some_and(|ack| message.seq <= ack.seq) {
            continue;
        }
        intent.dir = message.movement.clamp_length_max(1.0);
        intent.sprint = message.sprint;
        intent.fire = message.fire;
        aim.angle = message.aim;
        aim.point = transform.translation.xy() + Vec2::from_angle(message.aim);
        if let Some(mut queue) = queue {
            queue.push(QueuedInput {
                intent: *intent,
                dt: message.dt.clamp(0.0, MAX_INPUT_DT),
            });
        }
        if let Some(mut ack) = ack {
            ack.seq = message.seq;
        }
        if let Some((_, mut interact)) = interactions
            .iter_mut()
            .find(|(owner, _)| owner.0 == PlayerSlot::Client)
        {
            interact.set_if_neq(InteractIntent(message.interact));
        }
        accepted_input = true;
    }

    if accepted_input {
        watchdog.seconds_since_input = 0.0;
    } else if watchdog.seconds_since_input >= CLIENT_INPUT_TIMEOUT_SECONDS {
        if let Some((_, _, mut intent, _, _, _)) = players
            .iter_mut()
            .find(|(_, owner, _, _, _, _)| owner.0 == PlayerSlot::Client)
            && (intent.dir != Vec2::ZERO || intent.sprint || intent.fire)
        {
            intent.dir = Vec2::ZERO;
            intent.sprint = false;
            intent.fire = false;
        }
        if let Some((_, mut interact)) = interactions
            .iter_mut()
            .find(|(owner, _)| owner.0 == PlayerSlot::Client)
        {
            interact.set_if_neq(InteractIntent::default());
        }
    }
}

fn apply_client_action(
    mut actions: MessageReader<FromClient<PlayerAction>>,
    mut slot_actions: MessageWriter<SlotAction>,
) {
    for FromClient { client_id, message } in actions.read() {
        if !matches!(client_id, ClientId::Client(_)) {
            continue;
        }
        slot_actions.write(SlotAction {
            slot: PlayerSlot::Client,
            action: *message,
        });
    }
}

fn is_host(session: Res<SessionState>) -> bool {
    session.is_host()
}

fn mark_players(mut commands: Commands, players: Query<(Entity, &PlayerOwner), Added<Player>>) {
    for (entity, owner) in &players {
        let mut player = commands.entity(entity);
        player.insert((Replicated, InputAck::default()));
        if owner.0 == PlayerSlot::Client {
            player.insert(InputQueue::default());
        }
    }
}

fn mark_enemies(mut commands: Commands, enemies: Query<Entity, (Added<Enemy>, With<EnemyVisual>)>) {
    for entity in &enemies {
        commands.entity(entity).insert(Replicated);
    }
}

fn mark_projectiles(
    mut commands: Commands,
    projectiles: Query<(Entity, &Transform, &Velocity), (Added<Bullet>, With<ProjectileVisual>)>,
) {
    for (entity, transform, velocity) in &projectiles {
        commands
            .entity(entity)
            .insert((Replicated, ProjectileLaunch::new(transform, velocity.0)));
    }
}

fn mark_ground_items(
    mut commands: Commands,
    items: Query<
        Entity,
        (
            Or<(Added<GroundItem>, Added<GroundWeapon>)>,
            Without<Replicated>,
        ),
    >,
) {
    for entity in &items {
        commands.entity(entity).insert(Replicated);
    }
}

fn mark_turrets(
    mut commands: Commands,
    turrets: Query<Entity, (Added<Turret>, With<TurretState>)>,
) {
    for entity in &turrets {
        commands.entity(entity).insert(Replicated);
    }
}

#[cfg(test)]
#[path = "../../tests/unit/net.rs"]
mod tests;
