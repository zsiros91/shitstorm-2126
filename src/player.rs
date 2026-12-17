use std::collections::VecDeque;

use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use serde::{Deserialize, Serialize};

use crate::arena::{Arena, MapLayout, y_sort};
use crate::assets::GameAssets;
use crate::camera::OffscreenRenderCamera;
use crate::collision::{Collider, StaticColliders, move_circle_with_collisions};
use crate::combat::{Dead, Health, HitFlash, Hurtbox};
use crate::fx::{FxEvent, FxOutbox, spawn_dust};
use crate::healthbar::spawn_partner_health_bar;
use crate::interaction::InteractIntent;
use crate::inventory::{Inventory, InventoryOpen};
use crate::items::{ItemDefs, ItemId, ItemStack};
use crate::net::DisconnectedPlayer;
use crate::session::{
    InputAck, PlayerAction, PlayerSlot, SessionRole, SessionState, SlotAction, authority_active,
};
use crate::states::{GameSet, GameState, InputCaptureBlocked, gameplay_active};
use crate::ui::cursor_over_hud;
use crate::weapon::{Weapon, WeaponItem, WeaponKind, WeaponState};

/// Every player starts a match with these, the first one in hand.
const STARTING_WEAPONS: [WeaponKind; 2] = [WeaponKind::RifleAutoG36, WeaponKind::SmgKrissVector];
const STARTING_ITEMS: [(ItemId, u32); 3] = [
    (ItemId::Medkit, 5),
    (ItemId::Ammo556, 10),
    (ItemId::Ammo45Acp, 10),
];

/// Movement collider radius at the player's feet.
pub(crate) const PLAYER_FOOT_RADIUS: f32 = 5.0;
/// The movement collider sits at the feet (bottom of the 32px sprite, where the shadow
/// is drawn) instead of the sprite centre, so the body can overlap walls and turrets.
pub(crate) const PLAYER_FOOT_OFFSET: Vec2 = Vec2::new(0.0, -14.0);
/// Area around a moving player searched for static colliders. A single step covers at
/// most a few world units, so one grid cell of margin is plenty.
pub(crate) const COLLISION_QUERY_RADIUS: f32 = 64.0;
const PLAYER_HURTBOX_HALF_SIZE: Vec2 = Vec2::new(5.0, 9.0);
pub(crate) const PLAYER_SIZE: Vec2 = Vec2::new(32.0, 32.0);
pub const PLAYER_GUN_HEIGHT_OFFSET: f32 = 5.0;
const WALK_SPEED: f32 = 112.0;
const SPRINT_SPEED: f32 = 178.0;
const STAMINA_MAX: f32 = 100.0;
const STAMINA_DRAIN: f32 = 30.0;
const STAMINA_REGEN: f32 = 22.0;
const IDLE_ANIMATION_STEP: f32 = 0.45;
const WALK_FRAME_COUNT: usize = 4;
const HURT_FRAME_COUNT: usize = 2;
const HURT_DURATION: f32 = 0.3;

/// Player sheet: one 32px cell per frame, one row per animation.
pub(crate) const PLAYER_ATLAS_COLUMNS: usize = 7;
pub(crate) const PLAYER_ATLAS_ROWS: usize = 5;
const ROW_IDLE: usize = 0;
const ROW_WALK: usize = 1;
const ROW_SPRINT: usize = 2;
const ROW_HURT: usize = 3;
const ROW_DEAD: usize = 4;

#[derive(Component, Serialize, Deserialize)]
#[require(InteractIntent, Inventory)]
pub struct Player;

/// Which co-op slot controls this player.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerOwner(pub PlayerSlot);

/// Player animation state; enemies also use `dir` for their four facing directions.
#[derive(Component, Serialize, Deserialize)]
pub struct WalkAnim {
    pub timer: f32,
    pub frame: usize,
    pub dir: usize,
    pub moving: bool,
    pub sprinting: bool,
}

impl Default for WalkAnim {
    fn default() -> Self {
        Self {
            timer: 0.0,
            frame: 0,
            dir: 0,
            moving: false,
            sprinting: false,
        }
    }
}

/// Short "hurt" pose after losing health. Derived from `Health`, which is
/// replicated, so host and client show it without extra network traffic.
#[derive(Component, Default)]
pub(crate) struct PlayerHurt {
    timer: f32,
    last_health: Option<f32>,
}

impl PlayerHurt {
    /// Hurt frame to show, if the pose is active: impact first, then recovery.
    fn frame(&self) -> Option<usize> {
        (self.timer > 0.0).then(|| {
            let elapsed = (HURT_DURATION - self.timer) / HURT_DURATION;
            ((elapsed * HURT_FRAME_COUNT as f32) as usize).min(HURT_FRAME_COUNT - 1)
        })
    }
}

pub(crate) fn player_atlas_index(walk: &WalkAnim, hurt: Option<usize>, dead: bool) -> usize {
    let (row, frame) = if dead {
        (ROW_DEAD, 0)
    } else if let Some(frame) = hurt {
        (ROW_HURT, frame)
    } else if walk.moving {
        (
            if walk.sprinting { ROW_SPRINT } else { ROW_WALK },
            walk.frame,
        )
    } else {
        (ROW_IDLE, walk.frame)
    };
    row * PLAYER_ATLAS_COLUMNS + frame
}

fn set_player_atlas_frame(sprite: &mut Sprite, index: usize) {
    if let Some(atlas) = &mut sprite.texture_atlas {
        atlas.index = index;
    }
}

#[derive(Component, Serialize, Deserialize)]
pub struct Stamina {
    pub current: f32,
    pub max: f32,
    pub delay: f32,
}

impl Default for Stamina {
    fn default() -> Self {
        Self {
            current: STAMINA_MAX,
            max: STAMINA_MAX,
            delay: 0.0,
        }
    }
}

/// Movement intent written by the input system each frame.
#[derive(Component, Clone, Copy, Default)]
pub struct MoveIntent {
    pub dir: Vec2,
    pub sprint: bool,
    pub fire: bool,
}

/// One client input waiting for the host to simulate it.
pub(crate) struct QueuedInput {
    pub intent: MoveIntent,
    pub dt: f32,
}

/// Inputs from a remote client, oldest first. A player with a queue moves only
/// by the inputs it contains, each for its own `dt`, instead of by host frames.
#[derive(Component, Default)]
pub(crate) struct InputQueue(pub VecDeque<QueuedInput>);

impl InputQueue {
    const MAX_LEN: usize = 32;

    pub(crate) fn push(&mut self, input: QueuedInput) {
        if self.0.len() >= Self::MAX_LEN {
            self.0.pop_front();
        }
        self.0.push_back(input);
    }
}

/// Mouse aim written by the input system each frame.
#[derive(Component, Default, Serialize, Deserialize)]
pub struct Aim {
    pub point: Vec2,
    pub angle: f32,
}

/// Smoothed world velocity, so acceleration stays frame-rate independent.
#[derive(Component, Default)]
pub struct MoveVelocity(pub Vec2);

#[derive(Component)]
pub struct PlayerGun;

#[derive(Component)]
pub(crate) struct PlayerVisual;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::Playing), spawn_players)
            .add_systems(
                Update,
                spawn_rejoined_client
                    .run_if(in_state(GameState::Playing))
                    .run_if(is_host),
            )
            .add_systems(
                Update,
                capture_player_input
                    .in_set(GameSet::Input)
                    .run_if(gameplay_active),
            )
            .add_systems(
                Update,
                player_move
                    .after(capture_player_input)
                    .in_set(GameSet::Input)
                    .run_if(authority_active),
            )
            .add_systems(
                Update,
                (
                    update_player_hurt.before(player_aim_visual),
                    player_aim_visual,
                    dead_player_visual,
                )
                    .after(capture_player_input)
                    .in_set(GameSet::Input)
                    .run_if(gameplay_active),
            );
    }
}

fn is_host(session: Res<SessionState>) -> bool {
    session.is_host()
}

fn spawn_players(
    mut commands: Commands,
    assets: Res<GameAssets>,
    session: Res<SessionState>,
    defs: Res<ItemDefs>,
    map: Res<MapLayout>,
    players: Query<&PlayerOwner>,
) {
    let slots: &[PlayerSlot] = match session.role {
        SessionRole::Client => return,
        SessionRole::Offline => &[PlayerSlot::Host],
        SessionRole::Host => &[PlayerSlot::Host, PlayerSlot::Client],
    };

    for &slot in slots {
        if !players.iter().any(|owner| owner.0 == slot) {
            spawn_player(
                &mut commands,
                &assets,
                &defs,
                &map,
                slot,
                session.local_slot,
            );
        }
    }
}

fn spawn_rejoined_client(
    mut commands: Commands,
    assets: Res<GameAssets>,
    session: Res<SessionState>,
    defs: Res<ItemDefs>,
    map: Res<MapLayout>,
    players: Query<&PlayerOwner>,
) {
    let client_is_expected = session
        .roster
        .iter()
        .any(|player| player.slot == PlayerSlot::Client);
    if client_is_expected && !players.iter().any(|owner| owner.0 == PlayerSlot::Client) {
        spawn_player(
            &mut commands,
            &assets,
            &defs,
            &map,
            PlayerSlot::Client,
            session.local_slot,
        );
    }
}

fn starting_inventory(defs: &ItemDefs) -> Inventory {
    let mut inventory =
        Inventory::with_weapons(STARTING_WEAPONS.map(|kind| Some(WeaponItem::full(kind))));
    for (id, count) in STARTING_ITEMS {
        let rest = inventory.try_add(ItemStack::new(id, count), defs);
        debug_assert!(rest.is_none(), "the starting inventory always has room");
    }
    inventory
}

fn spawn_player(
    commands: &mut Commands,
    assets: &GameAssets,
    defs: &ItemDefs,
    map: &MapLayout,
    slot: PlayerSlot,
    local_slot: PlayerSlot,
) {
    let position = map.player_spawns[slot as usize];
    let loadout = starting_inventory(defs);
    let Some(in_hand) = loadout.active() else {
        return;
    };
    let weapon = Weapon::equipped(in_hand);
    let weapon_state = WeaponState::from_weapon(&weapon);
    let entity = commands
        .spawn((
            Sprite {
                image: assets.player_body_sheet.clone(),
                texture_atlas: Some(TextureAtlas {
                    layout: assets.player_body_atlas.clone(),
                    index: 0,
                }),
                custom_size: Some(PLAYER_SIZE),
                ..default()
            },
            Transform::from_xyz(
                position.x,
                position.y,
                y_sort(position.y - PLAYER_SIZE.y * 0.5),
            ),
            Player,
            PlayerOwner(slot),
            Health::new(100.0),
            HitFlash::default(),
            Collider::circle(PLAYER_FOOT_RADIUS),
            Hurtbox(Collider::aabb(PLAYER_HURTBOX_HALF_SIZE)),
            WalkAnim::default(),
            Stamina::default(),
            MoveIntent::default(),
            Aim::default(),
            MoveVelocity::default(),
            weapon,
            DespawnOnExit(GameState::Playing),
        ))
        .insert((weapon_state, PlayerHurt::default(), loadout))
        .id();
    commands.entity(entity).with_children(|parent| {
        parent.spawn((
            Sprite {
                image: assets.shadow_small.clone(),
                custom_size: Some(Vec2::new(24.0, 12.0)),
                color: Color::srgba(1.0, 1.0, 1.0, 0.65),
                ..default()
            },
            Transform::from_xyz(2.0, -PLAYER_SIZE.y * 0.5 + 2.0, -1.4),
        ));
        parent.spawn((
            Sprite::from_image(in_hand.kind.image(assets)),
            Transform::from_xyz(7.0, 0.0, 0.2),
            PlayerGun,
        ));
    });

    // Only the other player gets a bar here; the local player has the HUD.
    if slot != local_slot {
        spawn_partner_health_bar(commands, entity, position);
    }
}

pub(crate) fn capture_player_input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<MouseWheel>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), Without<OffscreenRenderCamera>>,
    session: Res<SessionState>,
    blocked: Res<InputCaptureBlocked>,
    inventory_open: Res<InventoryOpen>,
    mut players: Query<(&Transform, &PlayerOwner, &mut MoveIntent, &mut Aim), Without<Dead>>,
    read_players: Query<(&Transform, &PlayerOwner), Without<Dead>>,
    inventories: Query<(&PlayerOwner, &Inventory)>,
    mut slot_actions: MessageWriter<SlotAction>,
) {
    // Görgő: a másik fegyverre vált. Ctrl-lal a kamera zoomol, nyitott panelnél nem vált.
    let scrolled = wheel.read().any(|event| event.y != 0.0);
    let zoom_modifier = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    let wheel_switch = (scrolled && !zoom_modifier && !inventory_open.0)
        .then(|| {
            inventories
                .iter()
                .find(|(owner, _)| owner.0 == session.local_slot)
                .and_then(|(_, inventory)| other_weapon_number(inventory))
        })
        .flatten()
        .map(PlayerAction::SwitchWeapon);

    let mut dir = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
        dir.y += 1.0;
    }
    if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
        dir.y -= 1.0;
    }
    if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) {
        dir.x -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) {
        dir.x += 1.0;
    }
    let mut movement = dir.normalize_or_zero();
    let mut sprint = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let mut fire = mouse.pressed(MouseButton::Left) && !cursor_over_hud(&window);
    // Nyitott inventorynál a kurzor a panelt kezeli: nincs lövés és nincs célzás.
    if inventory_open.0 {
        fire = false;
    }

    let (camera, camera_transform) = *camera;
    let mut aim_angle = None;
    let mut local_transform = None;

    if session.role == SessionRole::Client {
        if let Some((transform, _)) = read_players
            .iter()
            .find(|(_, owner)| owner.0 == session.local_slot)
        {
            local_transform = Some(transform.translation.xy());
        }
    } else if let Some((transform, _, _, _)) = players
        .iter_mut()
        .find(|(_, owner, _, _)| owner.0 == session.local_slot)
    {
        local_transform = Some(transform.translation.xy());
    }

    if blocked.0 {
        movement = Vec2::ZERO;
        sprint = false;
        fire = false;
    }

    if let (Some(local_position), Some(cursor)) = (local_transform, window.cursor_position())
        && !inventory_open.0
        && let Ok(point) = camera.viewport_to_world_2d(camera_transform, cursor)
    {
        let delta = point - local_position;
        if delta.length_squared() > 1.0 {
            aim_angle = Some(delta.y.atan2(delta.x));
        }
    }

    let Some(_) = local_transform else {
        return;
    };
    let Some((transform, _, mut intent, mut aim)) = players
        .iter_mut()
        .find(|(_, owner, _, _)| owner.0 == session.local_slot)
    else {
        return;
    };

    intent.dir = movement;
    intent.sprint = sprint;
    intent.fire = fire;
    if let Some(angle) = aim_angle {
        aim.point = transform.translation.xy() + Vec2::from_angle(angle);
        aim.angle = angle;
    }

    if !blocked.0 {
        for action in read_actions(&keys).chain(wheel_switch) {
            slot_actions.write(SlotAction {
                slot: session.local_slot,
                action,
            });
        }
    }
}

/// The 1-based number of the weapon slot that is not in hand, if it holds a weapon.
fn other_weapon_number(inventory: &Inventory) -> Option<u8> {
    let other = 1 - usize::from(inventory.active_weapon.min(1));
    inventory.weapons[other].map(|_| other as u8 + 1)
}

fn read_actions(keys: &ButtonInput<KeyCode>) -> impl Iterator<Item = PlayerAction> + '_ {
    let switch = if keys.just_pressed(KeyCode::Digit1) {
        Some(PlayerAction::SwitchWeapon(1))
    } else if keys.just_pressed(KeyCode::Digit2) {
        Some(PlayerAction::SwitchWeapon(2))
    } else {
        None
    };
    let reload = keys
        .just_pressed(KeyCode::KeyR)
        .then_some(PlayerAction::Reload);
    let turret = keys
        .just_pressed(KeyCode::KeyT)
        .then_some(PlayerAction::PlaceTurret);

    switch.into_iter().chain(reload).chain(turret)
}

pub(crate) fn player_move(
    time: Res<Time>,
    mut commands: Commands,
    assets: Res<GameAssets>,
    arena: Res<Arena>,
    mut fx: ResMut<FxOutbox>,
    mut players: Query<
        (
            &mut Transform,
            &mut Sprite,
            &mut WalkAnim,
            &mut Stamina,
            &mut MoveVelocity,
            &MoveIntent,
            &Collider,
            Option<&mut InputQueue>,
            Option<&mut InputAck>,
        ),
        (With<Player>, Without<Dead>),
    >,
    colliders: Res<StaticColliders>,
    mut nearby: Local<Vec<(Vec2, Collider)>>,
    mut dust_timers: Local<Vec<f32>>,
    mut steps: Local<Vec<(MoveIntent, f32)>>,
) {
    let frame_dt = time.delta_secs();
    if dust_timers.len() < players.iter().count() {
        dust_timers.resize(players.iter().count(), 0.0);
    }

    for (
        index,
        (
            mut transform,
            mut sprite,
            mut walk,
            mut stamina,
            mut velocity,
            frame_intent,
            collider,
            queue,
            ack,
        ),
    ) in players.iter_mut().enumerate()
    {
        steps.clear();
        match queue {
            Some(mut queue) => {
                for input in queue.0.drain(..) {
                    steps.push((input.intent, input.dt));
                }
            }
            None => steps.push((*frame_intent, frame_dt)),
        }

        for &(intent, dt) in steps.iter() {
            colliders.collect_near(
                transform.translation.xy() + PLAYER_FOOT_OFFSET,
                COLLISION_QUERY_RADIUS,
                &mut nearby,
            );
            let step = step_player_motion(
                &mut transform,
                &mut stamina,
                &mut velocity,
                &intent,
                collider.radius(),
                dt,
                arena.half,
                &nearby,
            );

            if step.sprinting {
                dust_timers[index] -= dt;
                if dust_timers[index] <= 0.0 {
                    dust_timers[index] = 0.14;
                    let position = step.position - intent.dir * 8.0;
                    spawn_dust(&mut commands, &assets, position);
                    fx.add(FxEvent::dust(position));
                }
            } else {
                dust_timers[index] = 0.0;
            }

            advance_player_walk(&mut walk, step.speed, step.sprinting, dt);
        }

        if let Some(mut ack) = ack {
            let motion = InputAck {
                seq: ack.seq,
                velocity: velocity.0,
                stamina: stamina.current,
                stamina_delay: stamina.delay,
            };
            ack.set_if_neq(motion);
        }
        sprite.custom_size = Some(PLAYER_SIZE);
    }
}

/// Shared movement step used by authoritative movement and client prediction.
#[derive(Clone, Copy)]
pub(crate) struct PlayerStep {
    pub position: Vec2,
    pub speed: f32,
    pub sprinting: bool,
}

/// Moves the player by colliding the foot circle at [`PLAYER_FOOT_OFFSET`], then
/// translating the sprite centre with it. The body above the feet may overlap props.
pub(crate) fn step_player_motion(
    transform: &mut Transform,
    stamina: &mut Stamina,
    velocity: &mut MoveVelocity,
    intent: &MoveIntent,
    radius: f32,
    dt: f32,
    arena_half: Vec2,
    static_colliders: &[(Vec2, Collider)],
) -> PlayerStep {
    let moving = intent.dir.length_squared() > 0.0;
    let sprinting = intent.sprint && moving && stamina.current > 0.0;

    if sprinting {
        stamina.current = (stamina.current - STAMINA_DRAIN * dt).max(0.0);
        stamina.delay = 0.7;
    } else {
        stamina.delay = (stamina.delay - dt).max(0.0);
        if stamina.delay <= 0.0 {
            stamina.current = (stamina.current + STAMINA_REGEN * dt).min(stamina.max);
        }
    }

    let target_speed = if sprinting { SPRINT_SPEED } else { WALK_SPEED };
    let desired = intent.dir * target_speed;
    let response = if sprinting { 9.0 } else { 12.0 };
    let blend = 1.0 - (-response * dt).exp();
    velocity.0 = velocity.0.lerp(desired, blend);

    let foot = transform.translation.xy() + PLAYER_FOOT_OFFSET;
    let moved_foot = move_circle_with_collisions(foot, velocity.0 * dt, radius, static_colliders);
    let mut next = moved_foot - PLAYER_FOOT_OFFSET;

    let arena_half = arena_half - Vec2::splat(radius + 4.0);
    next.x = next.x.clamp(-arena_half.x, arena_half.x);
    next.y = next.y.clamp(-arena_half.y, arena_half.y);
    transform.translation.x = next.x;
    transform.translation.y = next.y;
    transform.translation.z = y_sort(next.y - PLAYER_SIZE.y * 0.5);

    PlayerStep {
        position: next,
        speed: velocity.0.length(),
        sprinting,
    }
}

pub(crate) fn advance_player_walk(walk: &mut WalkAnim, speed: f32, sprinting: bool, dt: f32) {
    if speed > 8.0 {
        if !walk.moving {
            walk.moving = true;
            walk.timer = 0.0;
            walk.frame = 0;
        }
        walk.sprinting = sprinting;
        walk.timer += dt;
        let step = if sprinting { 0.085 } else { 0.12 };
        if walk.timer >= step {
            walk.timer %= step;
            walk.frame = (walk.frame + 1) % WALK_FRAME_COUNT;
        }
    } else {
        if walk.moving {
            walk.moving = false;
            walk.timer = 0.0;
            walk.frame = 0;
        }
        walk.sprinting = false;
        walk.timer += dt;
        if walk.timer >= IDLE_ANIMATION_STEP {
            walk.timer %= IDLE_ANIMATION_STEP;
            walk.frame = (walk.frame + 1) % 2;
        }
    }
}

fn update_player_hurt(
    time: Res<Time>,
    mut players: Query<(&Health, &mut PlayerHurt), With<Player>>,
) {
    for (health, mut hurt) in &mut players {
        hurt.timer = (hurt.timer - time.delta_secs()).max(0.0);
        if let Some(last) = hurt.last_health
            && health.current > 0.0
            && health.current < last - 0.01
        {
            hurt.timer = HURT_DURATION;
        }
        if hurt.last_health != Some(health.current) {
            hurt.last_health = Some(health.current);
        }
    }
}

pub(crate) fn player_aim_visual(
    assets: Res<GameAssets>,
    mut players: Query<
        (
            &WalkAnim,
            Option<&PlayerHurt>,
            &mut Sprite,
            &mut Visibility,
            &Aim,
            &WeaponState,
            &Children,
        ),
        (With<Player>, Without<Dead>),
    >,
    mut guns: Query<
        (&mut Sprite, &mut Transform, &mut Visibility),
        (With<PlayerGun>, Without<Player>),
    >,
) {
    for (walk, hurt, mut sprite, mut visibility, aim, weapon, children) in &mut players {
        let looking_left = aim.angle.cos() < -0.001;
        let hurt_frame = hurt.and_then(PlayerHurt::frame);
        set_player_atlas_frame(&mut sprite, player_atlas_index(walk, hurt_frame, false));
        sprite.flip_x = looking_left;
        visibility.set_if_neq(Visibility::Inherited);

        for child in children.iter() {
            let Ok((mut gun_sprite, mut gun, mut gun_visibility)) = guns.get_mut(child) else {
                continue;
            };
            gun_visibility.set_if_neq(Visibility::Inherited);
            gun_sprite.image = weapon.kind.image(&assets);
            gun_sprite.flip_x = false;
            gun_sprite.flip_y = looking_left;
            gun.translation.x = (aim.angle.cos() * 7.0).round();
            gun.translation.y = (aim.angle.sin() * 7.0).round() + PLAYER_GUN_HEIGHT_OFFSET;
            gun.translation.z = 0.2;
            gun.rotation = Quat::from_rotation_z(aim.angle);
        }
    }
}

/// Fallen players stay where they died, shown in the dead pose without a gun.
/// A guest who left the match has no body to show.
fn dead_player_visual(
    mut players: Query<
        (
            &WalkAnim,
            &mut Sprite,
            &mut Visibility,
            &Aim,
            &Children,
            Has<DisconnectedPlayer>,
        ),
        (With<Player>, With<Dead>),
    >,
    mut guns: Query<&mut Visibility, (With<PlayerGun>, Without<Player>)>,
) {
    for (walk, mut sprite, mut visibility, aim, children, disconnected) in &mut players {
        set_player_atlas_frame(&mut sprite, player_atlas_index(walk, None, true));
        sprite.flip_x = aim.angle.cos() < -0.001;
        visibility.set_if_neq(if disconnected {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
        for child in children.iter() {
            if let Ok(mut gun_visibility) = guns.get_mut(child) {
                gun_visibility.set_if_neq(Visibility::Hidden);
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/player.rs"]
mod tests;
