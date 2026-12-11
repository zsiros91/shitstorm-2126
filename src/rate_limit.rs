//! Sebességkorlát a játékosok kéréseire (felvétel, inventory műveletek, eldobás).
//! A host ezzel védi magát egy túl sok kérést küldő vendég ellen: a korlát felett
//! érkező kérést egyszerűen eldobja.

use bevy::prelude::*;

use crate::session::PlayerSlot;

/// Token bucket: `rate` token/másodperc töltődik, legfeljebb `burst` gyűlhet össze.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TokenBucket {
    tokens: f32,
    rate: f32,
    burst: f32,
}

impl TokenBucket {
    pub(crate) const fn new(rate: f32, burst: f32) -> Self {
        Self {
            tokens: burst,
            rate,
            burst,
        }
    }

    pub(crate) fn refill(&mut self, dt: f32) {
        self.tokens = (self.tokens + self.rate * dt).min(self.burst);
    }

    /// Elfogad egy kérést, ha van token; különben `false`.
    pub(crate) fn try_take(&mut self) -> bool {
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// Egy játékos kérés-típusonkénti korlátai.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlayerBuckets {
    /// Áthelyezések és eldobások együtt: a drag & drop gyors, de nem végtelen.
    pub inventory: TokenBucket,
    /// Eldobások: ezek új entitást hoznak létre, ezért szigorúbbak.
    pub drops: TokenBucket,
    pub pickups: TokenBucket,
}

impl Default for PlayerBuckets {
    fn default() -> Self {
        Self {
            inventory: TokenBucket::new(30.0, 30.0),
            drops: TokenBucket::new(4.0, 6.0),
            pickups: TokenBucket::new(10.0, 10.0),
        }
    }
}

/// A host oldali korlátok, játékos-slotonként.
#[derive(Resource, Default)]
pub(crate) struct ActionLimits([PlayerBuckets; 2]);

impl ActionLimits {
    pub(crate) fn player(&mut self, slot: PlayerSlot) -> &mut PlayerBuckets {
        &mut self.0[slot as usize]
    }

    fn refill(&mut self, dt: f32) {
        for buckets in &mut self.0 {
            buckets.inventory.refill(dt);
            buckets.drops.refill(dt);
            buckets.pickups.refill(dt);
        }
    }
}

pub(crate) fn tick_limits(time: Res<Time>, mut limits: ResMut<ActionLimits>) {
    limits.refill(time.delta_secs());
}

pub struct RateLimitPlugin;

impl Plugin for RateLimitPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActionLimits>()
            .add_systems(PreUpdate, tick_limits);
    }
}

#[cfg(test)]
#[path = "../tests/unit/rate_limit.rs"]
mod tests;
