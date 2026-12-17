use bevy::prelude::*;

use super::{
    ClientPrediction, Interpolated, ServerTransform, client_predict_player, interpolate_remote,
    send_client_actions,
};
use crate::player::{
    MoveIntent, MoveVelocity, PLAYER_FOOT_RADIUS, Player, PlayerOwner, Stamina, WalkAnim,
    step_player_motion,
};
use crate::session::{
    InputAck, InviteKey, PlayerAction, PlayerInput, PlayerSlot, SessionState, SlotAction,
};

#[derive(Resource, Default)]
struct ObservedActions(Vec<PlayerAction>);

fn collect_actions(
    mut actions: MessageReader<PlayerAction>,
    mut observed: ResMut<ObservedActions>,
) {
    observed.0.extend(actions.read().copied());
}

fn walk_right(seq: u32) -> PlayerInput {
    PlayerInput {
        seq,
        dt: 0.1,
        movement: Vec2::X,
        ..default()
    }
}

fn joined_session() -> SessionState {
    let mut session = SessionState::default();
    session.begin_join(
        "127.0.0.1:7777".parse().unwrap(),
        InviteKey("invite".to_string()),
    );
    session
}

#[test]
fn reconciliation_restores_acked_state_and_replays_only_newer_inputs() {
    let ack = InputAck {
        seq: 2,
        velocity: Vec2::new(60.0, 0.0),
        stamina: 80.0,
        stamina_delay: 0.0,
    };
    let server_position = Vec2::new(10.0, 4.0);
    let mut history = ClientPrediction::default();
    history
        .history
        .extend([walk_right(1), walk_right(2), walk_right(3)]);

    let mut app = App::new();
    app.insert_resource(joined_session())
        .init_resource::<crate::collision::StaticColliders>()
        .init_resource::<crate::arena::Arena>()
        .add_systems(Update, client_predict_player);
    app.init_resource::<Time>();
    let player = app
        .world_mut()
        .spawn((
            Player,
            PlayerOwner(PlayerSlot::Client),
            Transform::from_xyz(500.0, 500.0, 0.0),
            Stamina::default(),
            MoveVelocity::default(),
            MoveIntent::default(),
            WalkAnim::default(),
            history,
            ack,
            ServerTransform(Transform::from_xyz(
                server_position.x,
                server_position.y,
                0.0,
            )),
        ))
        .id();

    app.update();

    let mut expected_transform = Transform::from_xyz(server_position.x, server_position.y, 0.0);
    let mut expected_stamina = Stamina {
        current: ack.stamina,
        ..default()
    };
    let mut expected_velocity = MoveVelocity(ack.velocity);
    step_player_motion(
        &mut expected_transform,
        &mut expected_stamina,
        &mut expected_velocity,
        &MoveIntent {
            dir: Vec2::X,
            ..default()
        },
        PLAYER_FOOT_RADIUS,
        0.1,
        crate::arena::Arena::default().half,
        &[],
    );

    let entity = app.world().entity(player);
    let transform = entity.get::<Transform>().unwrap();
    assert_eq!(
        transform.translation.xy(),
        expected_transform.translation.xy()
    );
    assert_eq!(entity.get::<MoveVelocity>().unwrap().0, expected_velocity.0);
    assert_eq!(entity.get::<ClientPrediction>().unwrap().history.len(), 1);
}

#[test]
fn remote_entities_ease_toward_the_latest_snapshot() {
    let mut app = App::new();
    app.init_resource::<Time>()
        .add_systems(Update, interpolate_remote);
    let entity = app
        .world_mut()
        .spawn((
            Interpolated,
            Transform::from_xyz(0.0, 0.0, 0.0),
            ServerTransform(Transform::from_xyz(10.0, 0.0, 0.0)),
        ))
        .id();

    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_millis(30));
    app.update();

    let x = app
        .world()
        .entity(entity)
        .get::<Transform>()
        .unwrap()
        .translation
        .x;
    assert!(x > 0.0 && x < 10.0, "expected partial progress, got {x}");
}

#[test]
fn client_actions_are_forwarded_from_transport_neutral_slot_actions() {
    let mut session = SessionState::default();
    session.begin_join(
        "127.0.0.1:7777".parse().unwrap(),
        InviteKey("invite".to_string()),
    );

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(session)
        .init_resource::<ObservedActions>()
        .add_message::<SlotAction>()
        .add_message::<PlayerAction>()
        .add_systems(Update, (send_client_actions, collect_actions).chain());

    app.world_mut().write_message(SlotAction {
        slot: PlayerSlot::Client,
        action: PlayerAction::Reload,
    });
    app.world_mut().write_message(SlotAction {
        slot: PlayerSlot::Host,
        action: PlayerAction::SwitchWeapon(2),
    });
    app.update();

    assert_eq!(
        app.world().resource::<ObservedActions>().0,
        vec![PlayerAction::Reload]
    );
}
