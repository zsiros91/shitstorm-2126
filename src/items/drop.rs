//! Eldobás: hova kerül a tárgy, mivel vonódik össze, és mi törlődik, ha túl sok gyűlne.

use bevy::prelude::*;

use super::{ItemId, ItemStack};
use crate::interaction::PICKUP_RADIUS;

/// Ilyen messze kerül a tárgy a játékostól: a felvételi sugáron kívül, hogy ne
/// villanjon fel azonnal a prompt, és ne vegye fel véletlenül újra.
const DROP_DISTANCES: [f32; 2] = [PICKUP_RADIUS + 6.0, PICKUP_RADIUS + 2.0];
/// Először a célzás irányába próbálkozik, aztán oldalra, végül mögé.
const DROP_TURNS: [f32; 6] = [0.0, 0.8, -0.8, 1.6, -1.6, std::f32::consts::PI];
const EDGE_MARGIN: f32 = 12.0;

/// Ennyi eldobott tárgy lehet egyszerre a pályán; fölötte a legrégebbi törlődik.
pub(crate) const MAX_DROPPED_ITEMS: usize = 100;
/// Ezen belül az azonos típusú, nem teli földi stackbe olvad az eldobott tárgy.
const MERGE_RADIUS: f32 = 14.0;

/// A célzás irányába eső szabad pont, vagy ha minden foglalt, maga a játékos helye.
pub(crate) fn drop_position(
    origin: Vec2,
    aim_angle: f32,
    half: Vec2,
    mut blocked: impl FnMut(Vec2) -> bool,
) -> Vec2 {
    let limit = (half - Vec2::splat(EDGE_MARGIN)).max(Vec2::ZERO);
    for distance in DROP_DISTANCES {
        for turn in DROP_TURNS {
            let position = origin + Vec2::from_angle(aim_angle + turn) * distance;
            let inside = position.abs().cmple(limit).all();
            if inside && !blocked(position) {
                return position;
            }
        }
    }
    origin
}

/// A legközelebbi azonos típusú, még nem teli földi stack a `position` közelében.
pub(crate) fn merge_target(
    candidates: impl Iterator<Item = (Entity, Vec2, ItemStack)>,
    position: Vec2,
    id: ItemId,
    max_stack: u32,
) -> Option<Entity> {
    candidates
        .filter(|(_, _, stack)| stack.id == id && stack.count < max_stack)
        .map(|(entity, at, _)| (entity, at.distance_squared(position)))
        .filter(|(_, distance_squared)| *distance_squared <= MERGE_RADIUS * MERGE_RADIUS)
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .map(|(entity, _)| entity)
}

/// Ha az eldobott tárgyak száma elérte a `limit`-et, a legrégebbit adja vissza törlésre.
pub(crate) fn oldest_dropped_to_evict(
    dropped: impl Iterator<Item = (Entity, f32)>,
    limit: usize,
) -> Option<Entity> {
    let dropped: Vec<_> = dropped.collect();
    if dropped.len() < limit {
        return None;
    }
    dropped
        .into_iter()
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .map(|(entity, _)| entity)
}
