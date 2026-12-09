use bevy::prelude::*;

use super::{InteractIntent, InteractKind};
use crate::combat::Dead;
use crate::player::{Player, PlayerOwner};
use crate::session::SessionState;
use crate::states::InputCaptureBlocked;

/// Highest priority first when several keys are down.
const BINDINGS: [(KeyCode, InteractKind); 4] = [
    (KeyCode::KeyE, InteractKind::Repair),
    (KeyCode::KeyB, InteractKind::Recharge),
    (KeyCode::KeyC, InteractKind::Reload),
    (KeyCode::KeyH, InteractKind::Heal),
];

/// Interactions are channelled, so only a held key counts.
#[allow(clippy::type_complexity)]
pub(crate) fn capture_interact_input(
    keys: Res<ButtonInput<KeyCode>>,
    blocked: Res<InputCaptureBlocked>,
    session: Res<SessionState>,
    mut players: Query<(&PlayerOwner, &mut InteractIntent), (With<Player>, Without<Dead>)>,
) {
    let held = (!blocked.0)
        .then(|| {
            BINDINGS
                .iter()
                .find(|(key, _)| keys.pressed(*key))
                .map(|(_, kind)| *kind)
        })
        .flatten();

    for (owner, mut intent) in &mut players {
        if owner.0 == session.local_slot {
            intent.set_if_neq(InteractIntent(held));
        }
    }
}
