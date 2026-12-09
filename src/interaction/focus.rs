use bevy::prelude::*;

use super::INTERACT_RADIUS;
use crate::combat::{Dead, Health};
use crate::net::DisconnectedPlayer;
use crate::player::{Player, PlayerOwner};
use crate::session::SessionState;
use crate::turret::TurretState;

/// The one thing the local player could interact with right now. This is purely
/// local presentation state; the host decides what an interaction really affects.
#[derive(Resource, Default, PartialEq, Eq)]
pub(crate) struct InteractionFocus(pub Option<Entity>);

/// Closest candidate inside [`INTERACT_RADIUS`].
pub(super) fn closest_in_reach<T>(
    origin: Vec2,
    candidates: impl Iterator<Item = (T, Vec2)>,
) -> Option<T> {
    candidates
        .map(|(item, position)| (item, origin.distance_squared(position)))
        .filter(|(_, distance_squared)| *distance_squared <= INTERACT_RADIUS * INTERACT_RADIUS)
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .map(|(item, _)| item)
}

/// A partner is worth approaching when hurt or downed, unless they have left the match.
pub(super) fn needs_help(health: &Health, down: bool, disconnected: bool) -> bool {
    !disconnected && (down || !health.is_full())
}

#[allow(clippy::type_complexity)]
pub(super) fn update_interaction_focus(
    session: Res<SessionState>,
    mut focus: ResMut<InteractionFocus>,
    locals: Query<(Entity, &Transform, &PlayerOwner), (With<Player>, Without<Dead>)>,
    turrets: Query<(Entity, &Transform), With<TurretState>>,
    partners: Query<
        (
            Entity,
            &Transform,
            &Health,
            Has<Dead>,
            Has<DisconnectedPlayer>,
        ),
        With<Player>,
    >,
) {
    let next = locals
        .iter()
        .find(|(_, _, owner)| owner.0 == session.local_slot)
        .and_then(|(local, transform, _)| {
            let turrets = turrets
                .iter()
                .map(|(entity, transform)| (entity, transform.translation.xy()));
            let partners = partners
                .iter()
                .filter(|(entity, _, health, down, gone)| {
                    *entity != local && needs_help(health, *down, *gone)
                })
                .map(|(entity, transform, ..)| (entity, transform.translation.xy()));
            closest_in_reach(transform.translation.xy(), turrets.chain(partners))
        });
    focus.set_if_neq(InteractionFocus(next));
}

pub(super) fn clear_focus(mut focus: ResMut<InteractionFocus>) {
    focus.set_if_neq(InteractionFocus(None));
}
