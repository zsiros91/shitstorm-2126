use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::channel::{Channel, Job};
use super::focus::{closest_in_reach, needs_help};
use super::{InteractIntent, InteractKind, InteractProgress};
use crate::combat::{Dead, Health};
use crate::inventory::Inventory;
use crate::items::ItemId;
use crate::net::DisconnectedPlayer;
use crate::player::{MoveIntent, Player};
use crate::turret::{
    BATTERY_ITEM_CHARGE, Battery, TURRET_AMMO_CALIBER, TURRET_AMMO_MAX, TURRET_ROUNDS_PER_BOX,
    Turret, TurretState,
};

const REVIVE_HEALTH_FRACTION: f32 = 0.4;

fn can_self_heal(health: &Health) -> bool {
    !health.is_full()
}

/// Everything an interaction can act on, and how to read and change it.
#[derive(SystemParam)]
pub(super) struct Targets<'w, 's> {
    turrets: Query<
        'w,
        's,
        (
            Entity,
            &'static Transform,
            &'static mut Health,
            &'static mut Battery,
            &'static mut TurretState,
        ),
        (With<Turret>, Without<Player>),
    >,
    players: Query<
        'w,
        's,
        (
            Entity,
            &'static Transform,
            &'static mut Health,
            &'static mut MoveIntent,
            &'static mut Inventory,
            Has<Dead>,
            Has<DisconnectedPlayer>,
        ),
        (With<Player>, Without<Turret>),
    >,
}

impl Targets<'_, '_> {
    fn nearest_turret(&self, origin: Vec2) -> Option<Entity> {
        closest_in_reach(
            origin,
            self.turrets
                .iter()
                .map(|(entity, transform, ..)| (entity, transform.translation.xy())),
        )
    }

    /// Nearest partner who is hurt or downed, and whether they are downed.
    fn nearest_partner(&self, actor: Entity, origin: Vec2) -> Option<(Entity, bool)> {
        closest_in_reach(
            origin,
            self.players
                .iter()
                .filter(|(entity, _, health, _, _, down, gone)| {
                    *entity != actor && needs_help(health, *down, *gone)
                })
                .map(|(entity, transform, _, _, _, down, _)| {
                    ((entity, down), transform.translation.xy())
                }),
        )
    }

    /// Picks what a held key does for the player standing at `origin`.
    fn job_for(&self, kind: InteractKind, actor: Entity, origin: Vec2) -> Option<Job> {
        if kind != InteractKind::Heal {
            return self
                .nearest_turret(origin)
                .map(|turret| Job::Service(kind, turret));
        }
        Some(match self.nearest_partner(actor, origin) {
            Some((partner, true)) => Job::Revive(partner),
            Some((partner, false)) => Job::HealPartner(partner),
            None => Job::SelfHeal,
        })
    }

    /// Fraction of the target's maximum that is still missing, or `None` when the job
    /// can no longer be done. Turret upkeep and healing also need the relevant item in
    /// the player's inventory.
    fn missing(&self, job: Job, actor: Entity) -> Option<f32> {
        match job {
            Job::Service(kind, entity) => {
                let (_, _, health, battery, state) = self.turrets.get(entity).ok()?;
                let (_, _, _, _, carried, ..) = self.players.get(actor).ok()?;
                match kind {
                    InteractKind::Repair => {
                        (carried.count(ItemId::MetalScrap) > 0).then(|| 1.0 - health.fraction())
                    }
                    InteractKind::Recharge => (carried.count(ItemId::Battery) > 0
                        && battery.charge < battery.max)
                        .then(|| 1.0 - battery.fraction()),
                    InteractKind::Reload => (carried.count(TURRET_AMMO_CALIBER.item_id()) > 0
                        && state.ammo < TURRET_AMMO_MAX)
                        .then(|| 1.0 - state.ammo as f32 / TURRET_AMMO_MAX as f32),
                    InteractKind::Heal => None,
                }
            }
            Job::HealPartner(entity) => {
                let (_, _, health, _, _, down, gone) = self.players.get(entity).ok()?;
                (self.has_medkit(actor) && !down && !gone && !health.is_full())
                    .then(|| 1.0 - health.fraction())
            }
            Job::SelfHeal => {
                let (_, _, health, ..) = self.players.get(actor).ok()?;
                (self.has_medkit(actor) && can_self_heal(health)).then(|| 1.0 - health.fraction())
            }
            Job::Revive(entity) => {
                let (.., down, gone) = self.players.get(entity).ok()?;
                (down && !gone && self.has_medkit(actor)).then_some(1.0)
            }
        }
    }

    fn has_medkit(&self, actor: Entity) -> bool {
        self.players
            .get(actor)
            .is_ok_and(|(_, _, _, _, carried, ..)| carried.count(ItemId::Medkit) > 0)
    }

    fn spend_medkit(&mut self, actor: Entity) -> bool {
        let Ok((_, _, _, _, mut carried, ..)) = self.players.get_mut(actor) else {
            return false;
        };
        carried.remove_one(ItemId::Medkit)
    }

    /// Carries out one finished step. `amount` is the fraction of the target's maximum
    /// it is worth. Every upkeep and healing step also consumes exactly one item.
    fn apply(
        &mut self,
        commands: &mut Commands,
        job: Job,
        actor: Entity,
        amount: f32,
        revived: &mut Vec<Entity>,
    ) {
        match job {
            Job::Service(kind, entity) => {
                let Ok((_, _, mut health, mut battery, mut state)) = self.turrets.get_mut(entity)
                else {
                    return;
                };
                let Ok((_, _, _, _, mut carried, ..)) = self.players.get_mut(actor) else {
                    return;
                };
                match kind {
                    InteractKind::Repair => {
                        if carried.remove_one(ItemId::MetalScrap) {
                            let max = health.max;
                            health.heal(max * amount);
                        }
                    }
                    InteractKind::Recharge => {
                        if carried.remove_one(ItemId::Battery) {
                            battery.recharge(BATTERY_ITEM_CHARGE);
                        }
                    }
                    InteractKind::Reload => {
                        if carried.remove_one(TURRET_AMMO_CALIBER.item_id()) {
                            state.ammo = (state.ammo + TURRET_ROUNDS_PER_BOX).min(TURRET_AMMO_MAX);
                        }
                    }
                    InteractKind::Heal => {}
                }
            }
            Job::HealPartner(entity) => self.heal(actor, entity, amount),
            Job::SelfHeal => self.heal(actor, actor, amount),
            Job::Revive(entity) => self.revive(commands, actor, entity, revived),
        }
    }

    fn heal(&mut self, actor: Entity, entity: Entity, amount: f32) {
        let needs_heal = self
            .players
            .get(entity)
            .is_ok_and(|(_, _, health, _, _, down, gone)| !health.is_full() && !down && !gone);
        if !needs_heal || !self.spend_medkit(actor) {
            return;
        }
        if let Ok((_, _, mut health, ..)) = self.players.get_mut(entity) {
            let max = health.max;
            health.heal(max * amount);
        }
    }

    fn revive(
        &mut self,
        commands: &mut Commands,
        actor: Entity,
        entity: Entity,
        revived: &mut Vec<Entity>,
    ) {
        let can_revive = !revived.contains(&entity)
            && self
                .players
                .get(entity)
                .is_ok_and(|(.., down, gone)| down && !gone);
        if !can_revive || !self.spend_medkit(actor) {
            return;
        }
        let Ok((_, _, mut health, mut intent, ..)) = self.players.get_mut(entity) else {
            return;
        };
        health.current = health.max * REVIVE_HEALTH_FRACTION;
        *intent = MoveIntent::default();
        commands.entity(entity).remove::<Dead>();
        revived.push(entity);
    }
}

pub(super) fn apply_interactions(
    time: Res<Time>,
    mut commands: Commands,
    mut actors: Query<
        (
            Entity,
            &Transform,
            &InteractIntent,
            &mut Channel,
            &mut InteractProgress,
            Has<Dead>,
        ),
        With<Player>,
    >,
    mut targets: Targets,
    mut jobs: Local<Vec<(Entity, Option<Job>)>>,
    mut revived: Local<Vec<Entity>>,
) {
    jobs.clear();
    revived.clear();
    for (actor, transform, intent, _, _, down) in &actors {
        let job = intent
            .0
            .filter(|_| !down)
            .and_then(|kind| targets.job_for(kind, actor, transform.translation.xy()));
        jobs.push((actor, job));
    }

    let dt = time.delta_secs();
    for &(actor, job) in jobs.iter() {
        let Ok((_, _, _, mut channel, mut progress, _)) = actors.get_mut(actor) else {
            continue;
        };
        let restored = match job.and_then(|job| Some((job, targets.missing(job, actor)?))) {
            Some((job, missing)) => channel.advance(job, job.rule(), missing, dt),
            None => {
                channel.cancel();
                0.0
            }
        };
        progress.set_if_neq(InteractProgress(channel.percent()));
        if restored > 0.0
            && let Some(job) = job
        {
            targets.apply(&mut commands, job, actor, restored, &mut revived);
        }
    }
}
