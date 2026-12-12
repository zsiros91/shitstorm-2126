//! Proximity interactions: turret maintenance, partner healing and revives.
//!
//! The flow is the same for every role:
//! 1. `input` turns E / B / C / H into the local player's [`InteractIntent`].
//! 2. `focus` picks the single nearest target in reach for the local player;
//!    `outline` highlights it.
//! 3. `apply` (host / offline only) turns each player's intent into changes on the
//!    nearest valid target. A guest's intent travels inside `PlayerInput`, and the
//!    results come back through replicated `Health`, `Inventory`, `TurretState` and
//!    `Battery`.

mod apply;
mod channel;
mod focus;
mod input;
pub(crate) mod outline;
mod progress_bar;
mod prompt;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::session::authority_active;
use crate::states::{GameSet, GameState, gameplay_active};

pub(crate) use channel::Channel;
pub(crate) use focus::InteractionFocus;
pub(crate) use input::capture_interact_input;

/// How close (centre to centre, in world units) a target must be to be usable.
pub(crate) const INTERACT_RADIUS: f32 = 40.0;

/// How close a ground item must be to be picked up. Smaller than [`INTERACT_RADIUS`] on
/// purpose: a dropped item lands just outside it, so it does not pop its prompt up
/// again (or get picked straight back up) the moment it is thrown.
pub(crate) const PICKUP_RADIUS: f32 = 28.0;

/// The closest candidate within `radius` of `origin`. Shared by turret / partner focus
/// and by item pickup, so both always agree on what "nearest" means.
pub(crate) fn nearest_within<T>(
    origin: Vec2,
    radius: f32,
    candidates: impl Iterator<Item = (T, Vec2)>,
) -> Option<T> {
    candidates
        .map(|(item, position)| (item, origin.distance_squared(position)))
        .filter(|(_, distance_squared)| *distance_squared <= radius * radius)
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .map(|(item, _)| item)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum InteractKind {
    /// Restore a turret's health.
    Repair,
    /// Restore a turret's battery.
    Recharge,
    /// Restore a turret's ammo.
    Reload,
    /// Heal a nearby partner, revive a downed one, or heal yourself.
    Heal,
}

/// What a player is currently holding down. It is set by the local input system
/// (or, for a guest on the host, from the received `PlayerInput`).
#[derive(Component, Default, Clone, Copy, Debug, PartialEq)]
#[require(InteractProgress, Channel)]
pub struct InteractIntent(pub Option<InteractKind>);

/// Percent complete of the interaction a player is holding, 0 when idle. The host
/// writes it and it is replicated so both screens can draw the progress bar.
#[derive(Component, Default, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct InteractProgress(pub u8);

pub struct InteractionPlugin;

impl Plugin for InteractionPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            outline::OutlinePlugin,
            progress_bar::ProgressBarPlugin,
            prompt::PromptPlugin,
        ))
        .init_resource::<InteractionFocus>()
        .add_systems(
            Update,
            (
                capture_interact_input.after(crate::player::capture_player_input),
                focus::update_interaction_focus.after(crate::player::player_move),
            )
                .in_set(GameSet::Input)
                .run_if(gameplay_active),
        )
        .add_systems(
            Update,
            apply::apply_interactions
                .after(capture_interact_input)
                .in_set(GameSet::Input)
                .run_if(authority_active),
        )
        .add_systems(OnExit(GameState::Playing), focus::clear_focus);
    }
}

#[cfg(test)]
#[path = "../../tests/unit/interaction.rs"]
mod tests;
