use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::channel::{Channel, Job};
use super::focus::{closest_in_reach, needs_help};
use super::{InteractIntent, InteractKind, InteractProgress};
use crate::combat::{Dead, Health};
use crate::inventory::Inventory;
use crate::items::{ItemDefs, ItemId, ItemStack};
use crate::net::DisconnectedPlayer;
use crate::player::{MoveIntent, Player};
use crate::turret::{Battery, Turret};
use crate::turret_inventory::{TurretInventory, ammo_missing_fraction, battery_missing_fraction};

const REVIVE_HEALTH_FRACTION: f32 = 0.4;

/// Hook for self-heal rules such as a cooldown or a medkit cost. Today it is free
/// whenever the player is hurt.
fn can_self_heal(health: &Health) -> bool {
    !health.is_full()
}

/// Everything an interaction can act on, and how to read and change it.
#[derive(SystemParam)]
pub(super) struct Targets<'w, 's> {
    defs: Res<'w, ItemDefs>,
    turrets: Query<
        'w,
        's,
        (
            Entity,
            &'static Transform,
            &'static mut Health,
            &'static mut Battery,
            &'static mut TurretInventory,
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

/// One item from the player's inventory into the turret's, if it fits.
fn deposit(carried: &mut Inventory, turret: &mut TurretInventory, id: ItemId, defs: &ItemDefs) {
    if !turret.has_room_for(id, defs) || !carried.remove_one(id) {
        return;
    }
    turret.try_add(ItemStack::new(id, 1), defs);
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
    /// can no longer be done. Turret upkeep also needs the item in the player's
    /// inventory (scrap, battery, ammo) and, for the last two, room in the turret.
    fn missing(&self, job: Job, actor: Entity) -> Option<f32> {
        match job {
            Job::Service(kind, entity) => {
                let (_, _, health, battery, turret) = self.turrets.get(entity).ok()?;
                let (_, _, _, _, carried, ..) = self.players.get(actor).ok()?;
                let defs = &self.defs;
                match kind {
                    InteractKind::Repair => {
                        (carried.count(ItemId::MetalScrap) > 0).then(|| 1.0 - health.fraction())
                    }
                    InteractKind::Recharge => (carried.count(ItemId::Battery) > 0
                        && turret.has_room_for(ItemId::Battery, defs))
                    .then(|| battery_missing_fraction(battery, turret)),
                    InteractKind::Reload => (carried.count(ItemId::Ammo) > 0
                        && turret.has_room_for(ItemId::Ammo, defs))
                    .then(|| ammo_missing_fraction(turret)),
                    InteractKind::Heal => None,
                }
            }
            Job::HealPartner(entity) => {
                let (_, _, health, ..) = self.players.get(entity).ok()?;
                Some(1.0 - health.fraction())
            }
            Job::SelfHeal => {
                let (_, _, health, ..) = self.players.get(actor).ok()?;
                can_self_heal(health).then(|| 1.0 - health.fraction())
            }
            Job::Revive(entity) => {
                let (.., down, _) = self.players.get(entity).ok()?;
                down.then_some(1.0)
            }
        }
    }

    /// Carries out one finished step. `amount` is the fraction of the target's maximum
    /// it is worth; battery and ammo move exactly one item per step instead.
    fn apply(&mut self, commands: &mut Commands, job: Job, actor: Entity, amount: f32) {
        match job {
            Job::Service(kind, entity) => {
                let Ok((_, _, mut health, _, mut turret)) = self.turrets.get_mut(entity) else {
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
                        deposit(&mut carried, &mut turret, ItemId::Battery, &self.defs);
                    }
                    InteractKind::Reload => {
                        deposit(&mut carried, &mut turret, ItemId::Ammo, &self.defs);
                    }
                    InteractKind::Heal => {}
                }
            }
            Job::HealPartner(entity) => self.heal(entity, amount),
            Job::SelfHeal => self.heal(actor, amount),
            Job::Revive(entity) => {
                let Ok((_, _, mut health, mut intent, ..)) = self.players.get_mut(entity) else {
                    return;
                };
                health.current = health.max * REVIVE_HEALTH_FRACTION;
                *intent = MoveIntent::default();
                commands.entity(entity).remove::<Dead>();
            }
        }
    }

    fn heal(&mut self, entity: Entity, amount: f32) {
        if let Ok((_, _, mut health, ..)) = self.players.get_mut(entity) {
            let max = health.max;
            health.heal(max * amount);
        }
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
) {
    jobs.clear();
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
            targets.apply(&mut commands, job, actor, restored);
        }
    }
}
