//! A pályán szétszórt tárgyak: súlyozott véletlen típus, véletlen darabszám, és
//! ellenőrzés, hogy ne kerüljenek egymásra, falra vagy a játékosok kezdőpontjára.

use bevy::prelude::*;
use rand::rngs::StdRng;
use rand::{Rng, RngExt, SeedableRng};

use super::{GroundItem, GroundWeapon, ItemId, ItemStack, spawn_ground_item, spawn_ground_weapon};
use crate::arena::{Arena, MapLayout};
use crate::collision::{Collider, StaticColliders, circle_aabb_pushout};
use crate::player::Player;
use crate::session::SessionState;
use crate::weapon::{WeaponItem, WeaponKind};

/// A fix helyeken (`arena::weapon_spots`) meccsenként egyszer megjelenő fegyver.
const FIXED_WEAPON: WeaponKind = WeaponKind::RifleAutoAa12;

/// Ennyi tárgy kerül a pályára meccsenként.
pub(crate) const ITEM_COUNT: usize = 40;
const EDGE_MARGIN: f32 = 24.0;
const MIN_ITEM_SPACING: f32 = 28.0;
/// Induláskor ennyire lehet a tárgy a játékosok kezdőpontjától.
const START_AVOID_DISTANCE: f32 = 56.0;
/// Utánpótlásnál a játékosoktól és a többi tárgytól legalább ennyire jelenik meg új
/// tárgy: a képernyőn kívül (a nézet fél átlója ~370 egység), hogy ne "ugorjon be".
const RESUPPLY_AVOID_DISTANCE: f32 = 400.0;
/// Ennyi időnként nézi meg a host, kell-e utánpótlás.
const RESUPPLY_INTERVAL: f32 = 45.0;
/// Ha ennyi tárgy alá csökken a földön lévők száma, a hiány pótlódik `ITEM_COUNT`-ig.
const RESUPPLY_FLOOR: usize = ITEM_COUNT * 3 / 5;
const ITEM_RADIUS: f32 = 8.0;
const WALL_CLEARANCE: f32 = 4.0;
const MAX_ATTEMPTS_PER_ITEM: usize = 40;

/// Egy sor a szórási táblában: a típus, a súlya és a darabszám-tartománya.
pub(super) struct SpawnEntry {
    pub id: ItemId,
    pub weight: u32,
    pub min_count: u32,
    pub max_count: u32,
}

/// Súly alapján: a hulladék gyakori, a lőszer és az elem közepes, a medkit ritka.
/// A három lőszerkaliber egyenlő eséllyel kerül a pályára.
pub(super) const SPAWN_TABLE: [SpawnEntry; 6] = [
    SpawnEntry {
        id: ItemId::MetalScrap,
        weight: 60,
        min_count: 1,
        max_count: 5,
    },
    SpawnEntry {
        id: ItemId::Ammo556,
        weight: 10,
        min_count: 1,
        max_count: 2,
    },
    SpawnEntry {
        id: ItemId::Ammo45Acp,
        weight: 10,
        min_count: 1,
        max_count: 2,
    },
    SpawnEntry {
        id: ItemId::Ammo12Gauge,
        weight: 10,
        min_count: 1,
        max_count: 2,
    },
    SpawnEntry {
        id: ItemId::Battery,
        weight: 30,
        min_count: 1,
        max_count: 2,
    },
    SpawnEntry {
        id: ItemId::Medkit,
        weight: 10,
        min_count: 1,
        max_count: 1,
    },
];

/// Opcionális seed a reprodukálható teszteléshez (`SHITSTORM_ITEM_SEED=<szám>`).
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ItemSeed(pub Option<u64>);

impl ItemSeed {
    pub(crate) fn from_env() -> Self {
        Self(
            std::env::var("SHITSTORM_ITEM_SEED")
                .ok()
                .and_then(|value| value.parse().ok()),
        )
    }

    pub(super) fn rng(self) -> StdRng {
        match self.0 {
            Some(seed) => StdRng::seed_from_u64(seed),
            None => rand::make_rng(),
        }
    }
}

/// A szórás állapota meccsenként: lefutott-e az első szórás, a folyamatos véletlen
/// generátor (hogy az utánpótlás ne ismételje az első elrendezést) és az utánpótlás órája.
#[derive(Resource, Default)]
pub(super) struct ScatterState {
    pub done: bool,
    rng: Option<StdRng>,
    since_resupply: f32,
}

fn pick_entry(rng: &mut impl Rng) -> &'static SpawnEntry {
    let total: u32 = SPAWN_TABLE.iter().map(|entry| entry.weight).sum();
    let mut roll = rng.random_range(0..total);
    for entry in &SPAWN_TABLE {
        if roll < entry.weight {
            return entry;
        }
        roll -= entry.weight;
    }
    &SPAWN_TABLE[0]
}

/// Kiszámolja a tárgyak helyét és tartalmát. Tiszta függvény, ezért tesztelhető.
/// `blocked` jelzi a nem használható pontokat (fal), az `avoid` pontoktól pedig
/// legalább `min_distance` távolságra kerülnek a tárgyak.
pub(super) fn plan_scatter(
    rng: &mut impl Rng,
    count: usize,
    half: Vec2,
    avoid: &[Vec2],
    min_distance: f32,
    mut blocked: impl FnMut(Vec2) -> bool,
) -> Vec<(Vec2, ItemStack)> {
    let limit = (half - Vec2::splat(EDGE_MARGIN)).max(Vec2::ZERO);
    let mut placed: Vec<(Vec2, ItemStack)> = Vec::with_capacity(count);

    for _ in 0..count {
        for _ in 0..MAX_ATTEMPTS_PER_ITEM {
            let position = Vec2::new(
                rng.random_range(-limit.x..=limit.x),
                rng.random_range(-limit.y..=limit.y),
            );
            let too_close_to_avoided = avoid
                .iter()
                .any(|point| point.distance(position) < min_distance);
            let too_close_to_item = placed
                .iter()
                .any(|(other, _)| other.distance(position) < MIN_ITEM_SPACING);
            if too_close_to_avoided || too_close_to_item || blocked(position) {
                continue;
            }
            let entry = pick_entry(rng);
            let amount = rng.random_range(entry.min_count..=entry.max_count);
            placed.push((position, ItemStack::new(entry.id, amount)));
            break;
        }
    }
    placed
}

pub(super) fn overlaps_circle(
    center: Vec2,
    radius: f32,
    obstacle: Vec2,
    collider: Collider,
) -> bool {
    match collider {
        Collider::Circle { radius: other } => {
            center.distance_squared(obstacle) < (radius + other).powi(2)
        }
        Collider::Aabb { half } => circle_aabb_pushout(center, radius, obstacle, half).is_some(),
    }
}

/// Falba / turretbe ütközik-e egy tárgy ezen a ponton. A szóráshoz és az eldobáshoz is ez kell.
pub(crate) fn blocked_by_statics(
    colliders: &StaticColliders,
    nearby: &mut Vec<(Vec2, Collider)>,
    position: Vec2,
) -> bool {
    let reach = ITEM_RADIUS + WALL_CLEARANCE;
    colliders.collect_near(position, reach, nearby);
    nearby
        .iter()
        .any(|&(obstacle, collider)| overlaps_circle(position, reach, obstacle, collider))
}

/// Csak a host / offline játék szór; a vendég a replikált tárgyakat kapja meg.
pub(super) fn scatter_due(state: Res<ScatterState>, session: Res<SessionState>) -> bool {
    !state.done && session.authority()
}

pub(super) fn reset_scatter(mut state: ResMut<ScatterState>) {
    *state = ScatterState::default();
}

pub(super) fn scatter_items(
    mut commands: Commands,
    mut state: ResMut<ScatterState>,
    seed: Res<ItemSeed>,
    arena: Res<Arena>,
    map: Res<MapLayout>,
    colliders: Res<StaticColliders>,
    mut nearby: Local<Vec<(Vec2, Collider)>>,
) {
    state.done = true;
    let weapon_spots = map.weapon_spots.clone();
    for position in &weapon_spots {
        spawn_ground_weapon(&mut commands, WeaponItem::full(FIXED_WEAPON), *position);
    }

    let mut avoid = map.player_spawns.to_vec();
    avoid.extend(weapon_spots.iter().copied());
    let rng = state.rng.insert(seed.rng());
    let plan = plan_scatter(
        rng,
        ITEM_COUNT,
        arena.half,
        &avoid,
        START_AVOID_DISTANCE,
        |position| blocked_by_statics(&colliders, &mut nearby, position),
    );

    for (position, stack) in plan {
        spawn_ground_item(&mut commands, stack, position);
    }
}

/// Utánpótlás: ha a földön lévő tárgyak száma `RESUPPLY_FLOOR` alá esik, a host a
/// hiányt a játékosoktól távol, a képernyőn kívül pótolja.
pub(super) fn resupply_items(
    mut commands: Commands,
    time: Res<Time>,
    mut state: ResMut<ScatterState>,
    seed: Res<ItemSeed>,
    arena: Res<Arena>,
    colliders: Res<StaticColliders>,
    items: Query<&Transform, Or<(With<GroundItem>, With<GroundWeapon>)>>,
    players: Query<&Transform, With<Player>>,
    mut nearby: Local<Vec<(Vec2, Collider)>>,
) {
    state.since_resupply += time.delta_secs();
    if state.since_resupply < RESUPPLY_INTERVAL {
        return;
    }
    state.since_resupply = 0.0;

    let existing: Vec<Vec2> = items.iter().map(|t| t.translation.truncate()).collect();
    if existing.len() >= RESUPPLY_FLOOR {
        return;
    }
    let player_points: Vec<Vec2> = players.iter().map(|t| t.translation.truncate()).collect();
    let rng = state.rng.get_or_insert_with(|| seed.rng());
    let avoid_distance = RESUPPLY_AVOID_DISTANCE.min(arena.half.x.max(arena.half.y));
    let plan = plan_scatter(
        rng,
        ITEM_COUNT - existing.len(),
        arena.half,
        &player_points,
        avoid_distance,
        |position| {
            existing
                .iter()
                .any(|other| other.distance(position) < MIN_ITEM_SPACING)
                || blocked_by_statics(&colliders, &mut nearby, position)
        },
    );
    for (position, stack) in plan {
        spawn_ground_item(&mut commands, stack, position);
    }
}
