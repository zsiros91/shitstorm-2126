use std::collections::VecDeque;

use bevy::prelude::*;
use bevy_replicon::bytes::Bytes;
use bevy_replicon::prelude::ClientSystems;
use bevy_replicon::shared::replication::{
    deferred_entity::DeferredEntity,
    registry::{ctx::WriteCtx, rule_fns::RuleFns},
};

use crate::arena::{Arena, y_sort};
use crate::collision::{Collider, StaticColliders};
use crate::combat::Dead;
use crate::interaction::InteractIntent;
use crate::player::{
    Aim, MoveIntent, MoveVelocity, PLAYER_FOOT_OFFSET, PLAYER_FOOT_RADIUS, Player, PlayerOwner,
    Stamina, WalkAnim, advance_player_walk, step_player_motion,
};
use crate::session::{
    InputAck, MAX_INPUT_DT, PlayerAction, PlayerInput, SessionRole, SessionState, SlotAction,
};
use crate::states::{GameSet, gameplay_active};

const MAX_PENDING_INPUTS: usize = 120;
/// Time constant for easing remote entities toward their latest snapshot.
const REMOTE_SMOOTHING_SECONDS: f32 = 0.03;

/// Marks the local client player whose transform is simulated locally.
#[derive(Component)]
pub(crate) struct PredictedLocal;

/// Marks a replicated entity owned by someone else. It is drawn by easing
/// toward the latest snapshot instead of jumping to it.
#[derive(Component)]
pub(crate) struct Interpolated;

/// Latest authoritative transform of a predicted or interpolated entity.
///
/// Replication writes here instead of overwriting the displayed `Transform`.
#[derive(Component, Clone, Copy)]
pub(crate) struct ServerTransform(pub Transform);

/// Client-only local movement state. The host remains authoritative.
#[derive(Component, Default)]
pub(crate) struct ClientPrediction {
    /// Inputs the host has not acknowledged yet, oldest first.
    history: VecDeque<PlayerInput>,
}

#[derive(Resource, Default)]
struct ClientInputSeq(u32);

pub(super) fn write_server_transform(
    ctx: &mut WriteCtx,
    rule_fns: &RuleFns<Transform>,
    entity: &mut DeferredEntity,
    message: &mut Bytes,
) -> Result<()> {
    let transform = rule_fns.deserialize(ctx, message)?;
    if let Some(mut server) = entity.get_mut::<ServerTransform>() {
        server.0 = transform;
    } else {
        entity.insert(ServerTransform(transform));
    }
    Ok(())
}

/// Drops a replicated value for state the client predicts itself.
pub(super) fn ignore_server_write<C: Component>(
    ctx: &mut WriteCtx,
    rule_fns: &RuleFns<C>,
    _entity: &mut DeferredEntity,
    message: &mut Bytes,
) -> Result<()> {
    rule_fns.deserialize(ctx, message)?;
    Ok(())
}

pub(super) fn add_systems(app: &mut App) {
    // Prediction collides against the same static grid the host uses.
    app.init_resource::<StaticColliders>()
        .init_resource::<Arena>()
        .init_resource::<ClientInputSeq>()
        .add_systems(PreUpdate, interpolate_remote.after(ClientSystems::Receive))
        .add_systems(
            Update,
            send_client_input
                .after(crate::player::capture_player_input)
                .after(crate::interaction::capture_interact_input)
                .in_set(GameSet::Input)
                .run_if(gameplay_active)
                .run_if(is_client),
        )
        .add_systems(
            Update,
            send_client_actions
                .after(crate::player::capture_player_input)
                .in_set(GameSet::Input)
                .run_if(gameplay_active)
                .run_if(is_client),
        )
        .add_systems(
            Update,
            client_predict_player
                .after(send_client_input)
                .before(crate::player::player_aim_visual)
                .in_set(GameSet::Input)
                .run_if(gameplay_active)
                .run_if(is_client),
        );
}

fn is_client(session: Res<SessionState>) -> bool {
    session.role == SessionRole::Client
}

fn send_client_input(
    time: Res<Time>,
    session: Res<SessionState>,
    mut players: Query<
        (
            &PlayerOwner,
            &MoveIntent,
            &Aim,
            &InteractIntent,
            Option<&mut ClientPrediction>,
        ),
        (With<Player>, Without<Dead>),
    >,
    mut input_seq: ResMut<ClientInputSeq>,
    mut inputs: MessageWriter<PlayerInput>,
) {
    let Some((_, intent, aim, interact, prediction)) = players
        .iter_mut()
        .find(|(owner, _, _, _, _)| owner.0 == session.local_slot)
    else {
        return;
    };

    input_seq.0 = input_seq.0.wrapping_add(1);
    if input_seq.0 == 0 {
        input_seq.0 = 1;
    }
    let input = PlayerInput {
        seq: input_seq.0,
        dt: time.delta_secs().min(MAX_INPUT_DT),
        movement: intent.dir.clamp_length_max(1.0),
        sprint: intent.sprint,
        aim: aim.angle,
        fire: intent.fire,
        interact: interact.0,
    };
    inputs.write(input);

    if let Some(mut prediction) = prediction {
        prediction.history.push_back(input);
        while prediction.history.len() > MAX_PENDING_INPUTS {
            prediction.history.pop_front();
        }
    }
}

fn send_client_actions(
    session: Res<SessionState>,
    mut actions: MessageReader<SlotAction>,
    mut client_actions: MessageWriter<PlayerAction>,
) {
    let actions = actions.read();
    if session.role != SessionRole::Client {
        return;
    }
    for action in actions.filter(|action| action.slot == session.local_slot) {
        client_actions.write(action.action);
    }
}

fn client_predict_player(
    time: Res<Time>,
    session: Res<SessionState>,
    mut players: Query<
        (
            &PlayerOwner,
            &mut Transform,
            &mut Stamina,
            &mut MoveVelocity,
            &MoveIntent,
            &mut WalkAnim,
            &mut ClientPrediction,
            Ref<InputAck>,
            Option<Ref<ServerTransform>>,
        ),
        (With<Player>, Without<Dead>),
    >,
    colliders: Res<StaticColliders>,
    arena: Res<Arena>,
    mut nearby: Local<Vec<(Vec2, Collider)>>,
) {
    for (
        owner,
        mut transform,
        mut stamina,
        mut velocity,
        intent,
        mut walk,
        mut prediction,
        ack,
        server,
    ) in &mut players
    {
        if owner.0 != session.local_slot {
            continue;
        }

        let mut animation_sprint = intent.sprint;
        let snapshot_arrived =
            ack.is_changed() || server.as_ref().is_some_and(|server| server.is_changed());

        // Before the host has acknowledged any input its state is just the spawn state.
        if ack.seq > 0 && snapshot_arrived {
            if let Some(server) = &server {
                let position = server.0.translation.xy();
                transform.translation.x = position.x;
                transform.translation.y = position.y;
                transform.translation.z = y_sort(position.y - crate::player::PLAYER_SIZE.y * 0.5);
            }
            velocity.0 = ack.velocity;
            stamina.current = ack.stamina;
            stamina.delay = ack.stamina_delay;

            prediction.history.retain(|input| input.seq > ack.seq);
            for input in &prediction.history {
                animation_sprint = predict_step(
                    &mut transform,
                    &mut stamina,
                    &mut velocity,
                    input,
                    &colliders,
                    arena.half,
                    &mut nearby,
                );
            }
        } else if let Some(latest) = prediction.history.back() {
            animation_sprint = predict_step(
                &mut transform,
                &mut stamina,
                &mut velocity,
                latest,
                &colliders,
                arena.half,
                &mut nearby,
            );
        }

        advance_player_walk(
            &mut walk,
            velocity.0.length(),
            animation_sprint && stamina.current > 0.0,
            time.delta_secs(),
        );
    }
}

/// Runs one recorded input through the same motion step the host uses.
fn predict_step(
    transform: &mut Transform,
    stamina: &mut Stamina,
    velocity: &mut MoveVelocity,
    input: &PlayerInput,
    colliders: &StaticColliders,
    arena_half: Vec2,
    nearby: &mut Vec<(Vec2, Collider)>,
) -> bool {
    let intent = MoveIntent {
        dir: input.movement.clamp_length_max(1.0),
        sprint: input.sprint,
        fire: input.fire,
    };
    colliders.collect_near(
        transform.translation.xy() + PLAYER_FOOT_OFFSET,
        crate::player::COLLISION_QUERY_RADIUS,
        nearby,
    );
    step_player_motion(
        transform,
        stamina,
        velocity,
        &intent,
        PLAYER_FOOT_RADIUS,
        input.dt,
        arena_half,
        nearby,
    )
    .sprinting
}

fn interpolate_remote(
    time: Res<Time>,
    mut entities: Query<(&mut Transform, &ServerTransform), With<Interpolated>>,
) {
    let blend = 1.0 - (-time.delta_secs() / REMOTE_SMOOTHING_SECONDS).exp();
    for (mut transform, server) in &mut entities {
        transform.translation = transform.translation.lerp(server.0.translation, blend);
        transform.rotation = server.0.rotation;
        transform.scale = server.0.scale;
    }
}

#[cfg(test)]
#[path = "../../tests/unit/net_client.rs"]
mod tests;
