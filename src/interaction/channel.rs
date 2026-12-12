use bevy::prelude::*;

use super::InteractKind;
use crate::turret::{
    BATTERY_ITEM_CHARGE, TURRET_AMMO_MAX, TURRET_BATTERY_MAX, TURRET_ROUNDS_PER_BOX,
};

/// Share of a turret's maximum restored by one repair step.
const REPAIR_STEP_FRACTION: f32 = 0.15;
/// Share of a player's maximum restored by one healing step.
const HEAL_STEP_FRACTION: f32 = 0.30;
const HEAL_STEP_SECONDS: f32 = 1.5;
const REVIVE_SECONDS: f32 = 2.0;

/// What a held interaction is working on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Job {
    Service(InteractKind, Entity),
    HealPartner(Entity),
    Revive(Entity),
    SelfHeal,
}

/// How much one step gives and how long it takes.
#[derive(Clone, Copy)]
pub(super) struct Rule {
    step: f32,
    tick_seconds: f32,
}

impl Rule {
    const fn stepped(step: f32, tick_seconds: f32) -> Self {
        Self { step, tick_seconds }
    }
}

impl Job {
    /// Step lengths are tuned so filling an empty target takes about as long as the
    /// old continuous rates did. A step is one item for repair, battery, ammo and
    /// healing: the step size is the share of the target that one item is worth.
    pub(super) fn rule(self) -> Rule {
        match self {
            Self::Service(InteractKind::Repair, _) => Rule::stepped(REPAIR_STEP_FRACTION, 0.7),
            Self::Service(InteractKind::Recharge, _) => Rule {
                step: BATTERY_ITEM_CHARGE / TURRET_BATTERY_MAX,
                tick_seconds: 0.4,
            },
            Self::Service(InteractKind::Reload, _) => Rule {
                step: TURRET_ROUNDS_PER_BOX as f32 / TURRET_AMMO_MAX as f32,
                tick_seconds: 0.3,
            },
            Self::Service(InteractKind::Heal, _) | Self::HealPartner(_) | Self::SelfHeal => {
                Rule::stepped(HEAL_STEP_FRACTION, HEAL_STEP_SECONDS)
            }
            Self::Revive(_) => Rule {
                step: 1.0,
                tick_seconds: REVIVE_SECONDS,
            },
        }
    }
}

struct Active {
    job: Job,
    timer: f32,
    /// Fraction of the target's maximum restored so far in this hold.
    applied: f32,
    /// Fraction that was missing when the hold began; 100% on the progress bar.
    needed: f32,
    /// Share of the step in flight that has elapsed, so the bar moves smoothly.
    pending: f32,
}

/// Host-side state of the interaction a player is currently holding.
///
/// Work is granted in discrete steps: each step finishes after its tick time and
/// restores its rule's share of the target. Releasing the key, leaving reach or
/// switching target throws the unfinished step away.
#[derive(Component, Default)]
pub(crate) struct Channel {
    active: Option<Active>,
}

impl Channel {
    /// Advances the hold on `job`, where `missing` is the fraction of the target's
    /// maximum still to restore. Returns the fraction to restore right now.
    pub(super) fn advance(&mut self, job: Job, rule: Rule, missing: f32, dt: f32) -> f32 {
        if missing <= f32::EPSILON {
            self.active = None;
            return 0.0;
        }
        if self.active.as_ref().is_some_and(|active| active.job != job) {
            self.active = None;
        }
        let active = self.active.get_or_insert(Active {
            job,
            timer: 0.0,
            applied: 0.0,
            needed: missing,
            pending: 0.0,
        });

        // The last step may be partial, and then it takes proportionally less time.
        let chunk = rule.step.min(missing);
        let threshold = rule.tick_seconds * chunk / rule.step;
        active.timer += dt;
        if active.timer < threshold {
            active.pending = active.timer / threshold * chunk;
            return 0.0;
        }
        active.timer -= threshold;
        active.applied += chunk;
        active.pending = 0.0;
        chunk
    }

    pub(super) fn cancel(&mut self) {
        self.active = None;
    }

    /// Whole-hold progress in percent, 0 when idle.
    pub(super) fn percent(&self) -> u8 {
        self.active.as_ref().map_or(0, |active| {
            let progress = (active.applied + active.pending) / active.needed;
            (progress.clamp(0.0, 1.0) * 100.0).round() as u8
        })
    }
}
