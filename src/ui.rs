use bevy::prelude::*;
use bevy::window::{CursorOptions, PrimaryWindow};

use crate::assets::GameAssets;
use crate::combat::{Dead, EnemyKilled, Health};
use crate::gameplay::{MatchStats, ObjectiveStatus};
use crate::inventory::{Inventory, InventoryOpen, WEAPON_SLOTS};
use crate::player::{Player, PlayerOwner, Stamina};
use crate::session::{SessionState, authority_active};
use crate::states::{GameSet, GameState, InputCaptureBlocked, Paused, gameplay_active};
use crate::ui_theme::{
    BUTTON_BACKGROUND, BUTTON_BORDER, TEXT_MUTED, TEXT_PRIMARY, framed_image, style_button, ui_font,
};
use crate::weapon::WeaponState;

pub const ZONE_NAME: &str = "DUSTWIND JUNCTION";

#[derive(Component, Clone, Copy)]
enum HudText {
    Ammo,
    AmmoReserve,
    Kills,
    Objective,
    Network,
    Status,
}

#[derive(Component)]
struct PauseOverlay;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum PauseAction {
    Resume,
    QuitToMenu,
}

impl PauseAction {
    const COUNT: usize = 2;

    fn order(self) -> usize {
        match self {
            Self::Resume => 0,
            Self::QuitToMenu => 1,
        }
    }

    fn from_order(order: usize) -> Self {
        match order {
            1 => Self::QuitToMenu,
            _ => Self::Resume,
        }
    }
}

#[derive(Resource, Default)]
struct PauseSelection(usize);

/// A continuous health or stamina bar fill.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum VitalBarKind {
    Health,
    Stamina,
}

#[derive(Component)]
struct VitalBar {
    kind: VitalBarKind,
}

/// A hotbar slot for weapon slot 1 or 2.
#[derive(Component)]
struct HotbarSlot(u8);

/// The weapon picture inside a hotbar slot.
#[derive(Component)]
struct HotbarIcon(u8);

/// The key number in the corner of a hotbar slot.
#[derive(Component)]
struct HotbarNumber(u8);

const HOTBAR_BORDER: Color = Color::srgba(0.4, 0.45, 0.44, 0.75);
const HOTBAR_BORDER_ACTIVE: Color = Color::srgba(1.0, 0.82, 0.35, 0.95);
/// Light enough for the dark weapon sprites to read (same as the inventory weapon slots).
const HOTBAR_BACKGROUND: Color = Color::srgba(0.29, 0.32, 0.32, 0.85);
const HOTBAR_BACKGROUND_ACTIVE: Color = Color::srgba(0.4, 0.37, 0.24, 0.9);
const HOTBAR_NUMBER: Color = Color::srgba(0.6, 0.66, 0.64, 0.8);
const HOTBAR_NUMBER_ACTIVE: Color = Color::srgb(1.0, 0.86, 0.4);
/// The weapon itself is ~28x10 px inside its 32x32 sprite: shown at 2x it needs a wide slot.
const HOTBAR_SLOT_WIDTH: f32 = 76.0;
const HOTBAR_ICON_SCALE: f32 = 2.0;

const VITAL_BAR_WIDTH: f32 = 200.0;
const VITAL_BAR_HEIGHT: f32 = 7.0;
const VITAL_ROW_GAP: f32 = 5.0;
const VITAL_LOW_FRACTION: f32 = 0.25;
const HEALTH_BAR_COLOR: Color = Color::srgb(0.24, 0.86, 0.36);
const HEALTH_BAR_LOW_COLOR: Color = Color::srgb(0.88, 0.22, 0.16);
const STAMINA_BAR_COLOR: Color = Color::srgb(0.68, 0.72, 0.7);
const VITAL_TRACK_COLOR: Color = Color::srgba(0.04, 0.06, 0.06, 0.82);

#[derive(Component)]
struct Crosshair;

#[derive(Component)]
struct FpsText;

#[derive(Component)]
struct DamageFlash {
    timer: f32,
}

#[derive(Resource, Default)]
struct LeavePrompt(bool);

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LeavePrompt>()
            .init_resource::<PauseSelection>()
            .init_resource::<InputCaptureBlocked>()
            .add_systems(
                OnEnter(GameState::Playing),
                (
                    spawn_hud,
                    reset_paused,
                    reset_leave_prompt,
                    reset_stats.run_if(authority_active),
                    reset_pause_selection,
                    reset_mouse_input,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    toggle_pause.run_if(in_state(GameState::Playing)),
                    pause_menu_input
                        .run_if(in_state(GameState::Playing))
                        .run_if(overlay_active),
                    sync_pause_overlay.run_if(in_state(GameState::Playing)),
                    pause_button_action
                        .run_if(in_state(GameState::Playing))
                        .run_if(overlay_active),
                    style_pause_buttons
                        .run_if(in_state(GameState::Playing))
                        .run_if(overlay_active),
                    update_hud.in_set(GameSet::Ui).run_if(gameplay_active),
                    update_hotbar
                        .in_set(GameSet::Ui)
                        .run_if(in_state(GameState::Playing)),
                    move_crosshair.run_if(in_state(GameState::Playing)),
                    count_kills.in_set(GameSet::Ui).run_if(authority_active),
                ),
            )
            .add_systems(PreUpdate, sync_input_capture)
            .add_systems(Update, sync_cursor)
            .add_systems(
                OnEnter(GameState::GameOver),
                (spawn_game_over, reset_paused),
            )
            .add_systems(
                Update,
                game_over_input.run_if(in_state(GameState::GameOver)),
            )
            .add_systems(
                Update,
                update_fps_display.run_if(in_state(GameState::Playing)),
            );
    }
}

fn reset_pause_selection(mut selection: ResMut<PauseSelection>) {
    selection.0 = 0;
}

fn reset_mouse_input(mut mouse: ResMut<ButtonInput<MouseButton>>) {
    mouse.reset_all();
}

fn overlay_active(paused: Res<Paused>, leave: Res<LeavePrompt>) -> bool {
    paused.0 || leave.0
}

fn sync_input_capture(
    paused: Res<Paused>,
    leave: Res<LeavePrompt>,
    mut blocked: ResMut<InputCaptureBlocked>,
) {
    blocked.0 = paused.0 || leave.0;
}

/// Fixed HUD cluster sizes; `hud_blocks` and the inventory panel margins derive from these.
pub(crate) const HUD_MARGIN: f32 = 14.0;
const HUD_HIT_MARGIN: f32 = 6.0;
pub(crate) const HUD_MINIMAP_SIZE: f32 = 160.0;
pub(crate) const HUD_BOTTOM_STRIP_HEIGHT: f32 = HUD_MARGIN + 48.0;
pub(crate) const HUD_RIGHT_TOP_HEIGHT: f32 = 34.0;
const HUD_LEFT_WIDTH: f32 = 330.0;
const HUD_LEFT_HEIGHT: f32 = 96.0;
const HUD_FPS_WIDTH: f32 = 90.0;
const HUD_FPS_HEIGHT: f32 = 24.0;
const HUD_FPS_GAP: f32 = 10.0;
const HUD_FPS_TOP: f32 = 12.0;
const HUD_VITALS_WIDTH: f32 = VITAL_BAR_WIDTH;
const HUD_VITALS_HEIGHT: f32 = VITAL_BAR_HEIGHT * 2.0 + VITAL_ROW_GAP;
const AMMO_COLUMN_WIDTH: f32 = 128.0;
const HUD_WEAPONS_WIDTH: f32 = HOTBAR_SLOT_WIDTH * 2.0 + 6.0 + 12.0 + AMMO_COLUMN_WIDTH;

/// True when a viewport point sits on one of the fixed HUD clusters
/// (wave/kills block, FPS, vitals strips, weapon slots and ammo count).
pub fn hud_blocks(point: Vec2, size: Vec2) -> bool {
    let status = point.x < HUD_LEFT_WIDTH && point.y < HUD_LEFT_HEIGHT;
    let minimap = point.x > size.x - HUD_MARGIN - HUD_MINIMAP_SIZE - HUD_HIT_MARGIN
        && point.y < HUD_MARGIN + HUD_MINIMAP_SIZE + HUD_HIT_MARGIN;
    let fps_right = size.x - HUD_MARGIN - HUD_MINIMAP_SIZE - HUD_FPS_GAP;
    let fps = point.x > fps_right - HUD_FPS_WIDTH
        && point.x < fps_right
        && point.y < HUD_FPS_TOP + HUD_FPS_HEIGHT;
    let vitals = point.x < HUD_MARGIN + HUD_VITALS_WIDTH + HUD_HIT_MARGIN
        && point.y > size.y - HUD_MARGIN - HUD_VITALS_HEIGHT - HUD_HIT_MARGIN;
    let weapons = point.x > size.x - HUD_MARGIN - HUD_WEAPONS_WIDTH - HUD_HIT_MARGIN
        && point.y > size.y - HUD_BOTTOM_STRIP_HEIGHT - HUD_HIT_MARGIN;
    status || minimap || fps || vitals || weapons
}

/// True when the mouse is over one of the fixed HUD panels. The weapon
/// system uses this to avoid firing "through" the interface.
pub fn cursor_over_hud(window: &Window) -> bool {
    window
        .cursor_position()
        .is_some_and(|cursor| hud_blocks(cursor, window.size()))
}

fn reset_paused(mut paused: ResMut<Paused>) {
    paused.0 = false;
}

fn reset_leave_prompt(mut leave: ResMut<LeavePrompt>) {
    leave.0 = false;
}

fn reset_stats(mut stats: ResMut<MatchStats>) {
    stats.kills = 0;
}

// ---------------------------------------------------------------------------
// hud
// ---------------------------------------------------------------------------

fn spawn_hud(mut commands: Commands, assets: Res<GameAssets>) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            DespawnOnExit(GameState::Playing),
        ))
        .with_children(|root| {
            // -------------------------------------------------------------
            // wave status and kills, top-left
            // -------------------------------------------------------------
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(16.0),
                    top: Val::Px(12.0),
                    ..default()
                },
                Text::new(""),
                ui_font(&assets, 12.0, true),
                TextColor(Color::srgb(0.95, 0.78, 0.38)),
                TextShadow {
                    offset: Vec2::new(1.0, 1.0),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.85),
                },
                HudText::Objective,
            ));
            root.spawn((
                text_node(Val::Px(17.0), Val::Px(64.0)),
                Text::new("KILLS 0"),
                ui_font(&assets, 12.0, true),
                TextColor(Color::srgb(0.9, 0.62, 0.3)),
                HudText::Kills,
            ));
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(17.0),
                    top: Val::Px(84.0),
                    ..default()
                },
                Text::new(""),
                ui_font(&assets, 12.0, true),
                TextColor(Color::srgb(0.95, 0.55, 0.3)),
                TextShadow {
                    offset: Vec2::new(1.0, 1.0),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.85),
                },
                HudText::Network,
            ));

            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(HUD_MARGIN + HUD_MINIMAP_SIZE + HUD_FPS_GAP),
                    top: Val::Px(HUD_FPS_TOP),
                    ..default()
                },
                Text::new("FPS --"),
                ui_font(&assets, 11.0, false),
                TextColor(Color::srgb(0.65, 0.82, 0.78)),
                TextShadow {
                    offset: Vec2::new(1.0, 1.0),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.85),
                },
                FpsText,
            ));

            // -------------------------------------------------------------
            // health and stamina bars, bottom-left
            // -------------------------------------------------------------
            root.spawn(Node {
                position_type: PositionType::Absolute,
                left: Val::Px(HUD_MARGIN),
                bottom: Val::Px(HUD_MARGIN),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(VITAL_ROW_GAP),
                ..default()
            })
            .with_children(|stack| {
                spawn_vital_bar(stack, VitalBarKind::Health, HEALTH_BAR_COLOR);
                spawn_vital_bar(stack, VitalBarKind::Stamina, STAMINA_BAR_COLOR);
            });

            // -------------------------------------------------------------
            // weapon slots and bare magazine count, bottom-right
            // -------------------------------------------------------------
            root.spawn(Node {
                position_type: PositionType::Absolute,
                right: Val::Px(HUD_MARGIN),
                bottom: Val::Px(HUD_MARGIN),
                height: Val::Px(48.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexEnd,
                column_gap: Val::Px(12.0),
                ..default()
            })
            .with_children(|cluster| {
                cluster
                    .spawn(Node {
                        height: Val::Px(48.0),
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(6.0),
                        ..default()
                    })
                    .with_children(|bar| {
                        for slot in 1..=WEAPON_SLOTS as u8 {
                            bar.spawn((
                                Node {
                                    width: Val::Px(HOTBAR_SLOT_WIDTH),
                                    height: Val::Px(48.0),
                                    border: UiRect::all(Val::Px(1.0)),
                                    align_items: AlignItems::Center,
                                    justify_content: JustifyContent::Center,
                                    overflow: Overflow::clip(),
                                    ..default()
                                },
                                BackgroundColor(HOTBAR_BACKGROUND),
                                BorderColor::all(HOTBAR_BORDER),
                                HotbarSlot(slot),
                            ))
                            .with_children(|slot_node| {
                                slot_node.spawn((
                                    ImageNode::default(),
                                    Node {
                                        width: Val::Px(32.0),
                                        height: Val::Px(32.0),
                                        ..default()
                                    },
                                    Visibility::Hidden,
                                    HotbarIcon(slot),
                                ));
                                slot_node.spawn((
                                    Node {
                                        position_type: PositionType::Absolute,
                                        left: Val::Px(3.0),
                                        top: Val::Px(1.0),
                                        ..default()
                                    },
                                    Text::new(slot.to_string()),
                                    ui_font(&assets, 11.0, true),
                                    TextColor(HOTBAR_NUMBER),
                                    HotbarNumber(slot),
                                ));
                            });
                        }
                    });

                cluster
                    .spawn(Node {
                        width: Val::Px(AMMO_COLUMN_WIDTH),
                        height: Val::Px(48.0),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexEnd,
                        justify_content: JustifyContent::FlexEnd,
                        row_gap: Val::Px(4.0),
                        ..default()
                    })
                    .with_children(|ammo| {
                        ammo.spawn((
                            Node {
                                width: Val::Px(AMMO_COLUMN_WIDTH),
                                ..default()
                            },
                            Text::new("0"),
                            ui_font(&assets, 27.0, true),
                            TextColor(Color::srgb(0.95, 0.86, 0.6)),
                            TextShadow {
                                offset: Vec2::new(2.0, 2.0),
                                color: Color::srgba(0.0, 0.0, 0.0, 0.85),
                            },
                            TextLayout::justify(Justify::Right),
                            HudText::Ammo,
                        ))
                        .with_children(|count| {
                            count.spawn((
                                TextSpan::new(" / 0"),
                                ui_font(&assets, 15.0, false),
                                TextColor(Color::srgba(0.72, 0.76, 0.68, 0.9)),
                                HudText::AmmoReserve,
                            ));
                        });
                    });
            });

            // -------------------------------------------------------------
            // spectator / partner-down status
            // -------------------------------------------------------------
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    bottom: Val::Px(70.0),
                    width: Val::Percent(100.0),
                    ..default()
                },
                Text::new(""),
                ui_font(&assets, 12.0, false),
                TextColor(Color::srgba(0.66, 0.72, 0.7, 0.92)),
                TextShadow {
                    offset: Vec2::new(1.0, 1.0),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.9),
                },
                TextLayout::justify(Justify::Center),
                HudText::Status,
            ));

            // -------------------------------------------------------------
            // damage flash + crosshair
            // -------------------------------------------------------------
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Px(0.0),
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.75, 0.05, 0.03, 0.0)),
                ZIndex(50),
                DamageFlash { timer: 0.0 },
            ));

            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Px(0.0),
                    width: Val::Px(25.0),
                    height: Val::Px(25.0),
                    ..default()
                },
                ImageNode::new(assets.crosshair.clone()),
                ZIndex(100),
                Crosshair,
            ));
        });
}

fn spawn_vital_bar(parent: &mut ChildSpawnerCommands, kind: VitalBarKind, color: Color) {
    parent
        .spawn((
            Node {
                width: Val::Px(VITAL_BAR_WIDTH),
                height: Val::Px(VITAL_BAR_HEIGHT),
                ..default()
            },
            BackgroundColor(VITAL_TRACK_COLOR),
        ))
        .with_children(|track| {
            track.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(color),
                VitalBar { kind },
            ));
        });
}

fn text_node(left: Val, top: Val) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left,
        top,
        ..default()
    }
}

/// The hotbar mirrors the local player's two weapon slots. Runs only when the
/// inventory changed (pickup, drop, swap, switch).
fn update_hotbar(
    assets: Res<GameAssets>,
    session: Res<SessionState>,
    players: Query<(&PlayerOwner, Ref<Inventory>), With<Player>>,
    rebuilt: Query<(), Added<HotbarSlot>>,
    mut slots: Query<(&HotbarSlot, &mut BackgroundColor, &mut BorderColor)>,
    mut icons: Query<(&HotbarIcon, &mut ImageNode, &mut Node, &mut Visibility)>,
    mut numbers: Query<(&HotbarNumber, &mut TextColor)>,
) {
    let Some((_, inventory)) = players
        .iter()
        .find(|(owner, _)| owner.0 == session.local_slot)
    else {
        return;
    };
    if !inventory.is_changed() && rebuilt.is_empty() {
        return;
    }
    let active = |number: u8| usize::from(number) == usize::from(inventory.active_weapon) + 1;
    let weapon = |number: u8| {
        usize::from(number)
            .checked_sub(1)
            .and_then(|slot| inventory.weapons.get(slot).copied().flatten())
    };

    for (slot, mut background, mut border) in &mut slots {
        let selected = active(slot.0) && weapon(slot.0).is_some();
        background.0 = if selected {
            HOTBAR_BACKGROUND_ACTIVE
        } else {
            HOTBAR_BACKGROUND
        };
        *border = BorderColor::all(if selected {
            HOTBAR_BORDER_ACTIVE
        } else {
            HOTBAR_BORDER
        });
    }
    for (icon, mut image, mut node, mut visibility) in &mut icons {
        match weapon(icon.0) {
            Some(item) => {
                image.image = item.kind.image(&assets);
                let size = item.kind.sprite_size() * HOTBAR_ICON_SCALE;
                node.width = Val::Px(size.x);
                node.height = Val::Px(size.y);
                node.min_width = Val::Px(size.x);
                node.min_height = Val::Px(size.y);
                visibility.set_if_neq(Visibility::Inherited);
            }
            None => {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
    }
    for (number, mut color) in &mut numbers {
        color.0 = if active(number.0) {
            HOTBAR_NUMBER_ACTIVE
        } else {
            HOTBAR_NUMBER
        };
    }
}

fn update_hud(
    session: Res<SessionState>,
    players: Query<
        (&Health, &Stamina, &WeaponState, &Inventory, &PlayerOwner),
        (With<Player>, Without<Dead>),
    >,
    objective: Res<ObjectiveStatus>,
    stats: Res<MatchStats>,
    mut texts: Query<(&mut Text, &HudText)>,
    mut spans: Query<(&mut TextSpan, &HudText)>,
    mut widgets: Query<(&mut Node, &mut BackgroundColor, Option<&VitalBar>)>,
    mut flashes: Query<&mut DamageFlash>,
    mut last_health: Local<f32>,
) {
    let local_alive = players
        .iter()
        .any(|(_, _, _, _, owner)| owner.0 == session.local_slot);
    let Some((health, stamina, weapon, inventory, owner)) = players
        .iter()
        .find(|(_, _, _, _, owner)| owner.0 == session.local_slot)
        .or_else(|| players.iter().next())
    else {
        return;
    };

    let health_fraction = health.fraction().clamp(0.0, 1.0);
    let stamina_fraction = (stamina.current / stamina.max).clamp(0.0, 1.0);
    let reserve_ammo = inventory.ammo_reserve(weapon.kind.ammo_caliber());
    let reserve_text = format!(" / {reserve_ammo}");

    for (mut node, mut color, vital) in &mut widgets {
        if let Some(vital) = vital {
            let (fraction, fill_color) = match vital.kind {
                VitalBarKind::Health => (
                    health_fraction,
                    if health_fraction <= VITAL_LOW_FRACTION {
                        HEALTH_BAR_LOW_COLOR
                    } else {
                        HEALTH_BAR_COLOR
                    },
                ),
                VitalBarKind::Stamina => (stamina_fraction, STAMINA_BAR_COLOR),
            };
            node.width = Val::Percent(fraction * 100.0);
            color.0 = fill_color;
        }
    }

    for (mut text, kind) in &mut texts {
        match kind {
            HudText::Ammo => text.0 = weapon.mag.to_string(),
            HudText::AmmoReserve => {}
            HudText::Kills => text.0 = format!("KILLS {}", stats.kills),
            HudText::Objective => {
                if text.0 != objective.text {
                    text.0.clone_from(&objective.text);
                }
            }
            HudText::Network => {
                text.0 = if session.is_online() {
                    session.notice.clone()
                } else {
                    String::new()
                };
            }
            HudText::Status => {
                text.0 = if local_alive {
                    String::new()
                } else {
                    format!(
                        "SPECTATING {}   //   {} IS DOWN",
                        owner.0.label(),
                        session.local_slot.label()
                    )
                };
            }
        }
    }

    for (mut span, kind) in &mut spans {
        if matches!(kind, HudText::AmmoReserve) {
            span.0.clone_from(&reserve_text);
        }
    }

    // red flash when the player takes a hit
    let dropped = health.current < *last_health - 0.01;
    *last_health = health.current;
    for mut flash in &mut flashes {
        if dropped {
            flash.timer = 0.35;
        }
    }
}

/// Cached kill count so the HUD text pass can read it without a second query.
fn count_kills(mut kills: MessageReader<EnemyKilled>, mut stats: ResMut<MatchStats>) {
    for _ in kills.read() {
        stats.kills += 1;
    }
}

fn update_fps_display(
    time: Res<Time<Real>>,
    mut elapsed: Local<f32>,
    mut frames: Local<u32>,
    mut text: Query<&mut Text, With<FpsText>>,
) {
    *elapsed += time.delta_secs();
    *frames += 1;
    if *elapsed < 0.5 {
        return;
    }

    let fps = *frames as f32 / *elapsed;
    for mut text in &mut text {
        text.0 = format!("FPS {:.0}", fps);
    }
    *elapsed = 0.0;
    *frames = 0;
}

fn move_crosshair(
    window: Single<&Window, With<PrimaryWindow>>,
    paused: Res<Paused>,
    leave: Res<LeavePrompt>,
    inventory_open: Res<InventoryOpen>,
    mut crosshair: Query<(&mut Node, &mut Visibility), With<Crosshair>>,
    mut flashes: Query<(&mut BackgroundColor, &mut DamageFlash)>,
    time: Res<Time>,
) {
    let cursor = window.cursor_position();
    let visible = !paused.0 && !leave.0 && !inventory_open.0 && cursor.is_some();

    for (mut node, mut visibility) in &mut crosshair {
        *visibility = if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if let Some(cursor) = cursor {
            node.left = Val::Px(cursor.x - 7.0);
            node.top = Val::Px(cursor.y - 7.0);
        }
    }

    for (mut color, mut flash) in &mut flashes {
        let alpha = (flash.timer / 0.35) * 0.42;
        color.0 = Color::srgba(0.75, 0.05, 0.03, alpha.max(0.0));
        if flash.timer > 0.0 {
            flash.timer = (flash.timer - time.delta_secs()).max(0.0);
        }
    }
}

/// The OS cursor is hidden while playing; the sprite crosshair replaces it. It comes
/// back while the inventory is open so slots can be clicked and dragged.
fn sync_cursor(
    state: Res<State<GameState>>,
    paused: Res<Paused>,
    leave: Res<LeavePrompt>,
    inventory_open: Res<InventoryOpen>,
    mut cursors: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    let visible = *state.get() != GameState::Playing || paused.0 || leave.0 || inventory_open.0;
    for mut cursor in &mut cursors {
        if cursor.visible != visible {
            cursor.visible = visible;
        }
    }
}

// ---------------------------------------------------------------------------
// pause + game over
// ---------------------------------------------------------------------------

fn toggle_pause(
    keys: Res<ButtonInput<KeyCode>>,
    session: Res<SessionState>,
    mut paused: ResMut<Paused>,
    mut leave: ResMut<LeavePrompt>,
    mut selection: ResMut<PauseSelection>,
) {
    if !keys.just_pressed(KeyCode::Escape) {
        return;
    }

    if session.is_online() {
        leave.0 = !leave.0;
        selection.0 = 0;
        return;
    }

    if paused.0 {
        paused.0 = false;
    } else {
        paused.0 = true;
        leave.0 = false;
        selection.0 = 0;
    }
}

fn pause_menu_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut selection: ResMut<PauseSelection>,
    mut paused: ResMut<Paused>,
    mut leave: ResMut<LeavePrompt>,
    mut session: ResMut<SessionState>,
    mut next_state: ResMut<NextState<GameState>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
) {
    if keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::KeyW) {
        selection.0 = (selection.0 + PauseAction::COUNT - 1) % PauseAction::COUNT;
    } else if keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::KeyS) {
        selection.0 = (selection.0 + 1) % PauseAction::COUNT;
    }

    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
        apply_pause_action(
            PauseAction::from_order(selection.0),
            &mut paused,
            &mut leave,
            &mut session,
            &mut next_state,
            &mut mouse,
        );
    } else if keys.just_pressed(KeyCode::KeyQ) {
        apply_pause_action(
            PauseAction::QuitToMenu,
            &mut paused,
            &mut leave,
            &mut session,
            &mut next_state,
            &mut mouse,
        );
    }
}

fn pause_button_action(
    buttons: Query<(&Interaction, &PauseAction), (Changed<Interaction>, With<Button>)>,
    mut selection: ResMut<PauseSelection>,
    mut paused: ResMut<Paused>,
    mut leave: ResMut<LeavePrompt>,
    mut session: ResMut<SessionState>,
    mut next_state: ResMut<NextState<GameState>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
) {
    for (interaction, action) in &buttons {
        if *interaction == Interaction::Pressed {
            selection.0 = action.order();
            apply_pause_action(
                *action,
                &mut paused,
                &mut leave,
                &mut session,
                &mut next_state,
                &mut mouse,
            );
        }
    }
}

fn apply_pause_action(
    action: PauseAction,
    paused: &mut Paused,
    leave: &mut LeavePrompt,
    session: &mut SessionState,
    next_state: &mut NextState<GameState>,
    mouse: &mut ButtonInput<MouseButton>,
) {
    mouse.reset(MouseButton::Left);
    match action {
        PauseAction::Resume => {
            paused.0 = false;
            leave.0 = false;
        }
        PauseAction::QuitToMenu => {
            paused.0 = false;
            leave.0 = false;
            session.reset();
            next_state.set(GameState::Menu);
        }
    }
}

fn style_pause_buttons(
    selection: Res<PauseSelection>,
    mut buttons: Query<(
        &Interaction,
        &PauseAction,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
) {
    for (interaction, action, mut background, mut border) in &mut buttons {
        let selected = action.order() == selection.0;
        let hovered = *interaction == Interaction::Hovered;
        let pressed = *interaction == Interaction::Pressed;

        style_button(
            &mut background,
            &mut border,
            selected || hovered,
            pressed,
            false,
        );
    }
}

fn sync_pause_overlay(
    mut commands: Commands,
    assets: Res<GameAssets>,
    paused: Res<Paused>,
    leave: Res<LeavePrompt>,
    session: Res<SessionState>,
    overlay: Query<Entity, With<PauseOverlay>>,
) {
    let existing = overlay.iter().next();
    let online = session.is_online();
    let title = if online { "LEAVE MATCH?" } else { "PAUSED" };
    let resume_label = if online { "STAY" } else { "RESUME" };
    let quit_label = if online {
        "LEAVE TO MENU"
    } else {
        "QUIT TO MENU"
    };
    let hint = if online {
        "UP / DOWN  SELECT     ENTER  ACTIVATE     ESC  CLOSE     //  MATCH CONTINUES"
    } else {
        "UP / DOWN  SELECT     ENTER  ACTIVATE     ESC  RESUME     Q  TITLE"
    };

    if (paused.0 || leave.0) && existing.is_none() {
        commands
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(10.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.01, 0.015, 0.02, 0.8)),
                ZIndex(90),
                PauseOverlay,
                DespawnOnExit(GameState::Playing),
            ))
            .with_children(|parent| {
                parent.spawn((
                    Text::new(title),
                    ui_font(&assets, 56.0, true),
                    TextColor(Color::srgb(1.0, 0.82, 0.4)),
                    TextShadow {
                        offset: Vec2::new(3.0, 3.0),
                        color: Color::srgba(0.0, 0.0, 0.0, 0.8),
                    },
                ));
                parent
                    .spawn((
                        Button,
                        Node {
                            width: Val::Px(300.0),
                            height: Val::Px(48.0),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(BUTTON_BACKGROUND),
                        BorderColor::all(BUTTON_BORDER),
                        PauseAction::Resume,
                    ))
                    .with_children(|button| {
                        button.spawn((
                            Text::new(resume_label),
                            ui_font(&assets, 22.0, true),
                            TextColor(TEXT_PRIMARY),
                        ));
                    });
                parent
                    .spawn((
                        Button,
                        Node {
                            width: Val::Px(300.0),
                            height: Val::Px(48.0),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(BUTTON_BACKGROUND),
                        BorderColor::all(BUTTON_BORDER),
                        PauseAction::QuitToMenu,
                    ))
                    .with_children(|button| {
                        button.spawn((
                            Text::new(quit_label),
                            ui_font(&assets, 22.0, true),
                            TextColor(TEXT_PRIMARY),
                        ));
                    });
                parent.spawn((
                    Text::new(hint),
                    ui_font(&assets, 15.0, false),
                    TextColor(TEXT_MUTED),
                ));
            });
    } else if !paused.0
        && !leave.0
        && let Some(entity) = existing
    {
        commands.entity(entity).despawn();
    }
}

fn spawn_game_over(mut commands: Commands, assets: Res<GameAssets>, stats: Res<MatchStats>) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.012, 0.01, 0.94)),
            DespawnOnExit(GameState::GameOver),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(640.0),
                    height: Val::Px(360.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    row_gap: Val::Px(14.0),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                framed_image(assets.ui_panel.clone(), 5.0),
                BorderColor::all(Color::srgba(0.85, 0.25, 0.18, 0.8)),
                BackgroundColor(Color::srgba(0.07, 0.02, 0.02, 0.6)),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new("YOU DIED"),
                    ui_font(&assets, 64.0, true),
                    TextColor(Color::srgb(0.95, 0.25, 0.16)),
                    TextShadow {
                        offset: Vec2::new(3.0, 4.0),
                        color: Color::srgba(0.0, 0.0, 0.0, 0.9),
                    },
                ));
                panel.spawn((
                    Text::new(ZONE_NAME),
                    ui_font(&assets, 19.0, false),
                    TextColor(Color::srgb(0.6, 0.7, 0.7)),
                ));
                panel.spawn((
                    Node {
                        width: Val::Px(480.0),
                        height: Val::Px(2.0),
                        margin: UiRect::vertical(Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.85, 0.25, 0.18, 0.5)),
                ));
                panel.spawn((
                    Text::new(format!("KILLS {}", stats.kills)),
                    ui_font(&assets, 26.0, true),
                    TextColor(Color::srgb(0.92, 0.86, 0.76)),
                ));
                panel.spawn((
                    Text::new("ENTER  WALK OUT AGAIN      ESC  TITLE"),
                    ui_font(&assets, 19.0, false),
                    TextColor(Color::srgb(1.0, 0.82, 0.4)),
                ));
            });
        });
}

fn game_over_input(keys: Res<ButtonInput<KeyCode>>, mut next_state: ResMut<NextState<GameState>>) {
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
        next_state.set(GameState::Playing);
    } else if keys.just_pressed(KeyCode::Escape) {
        next_state.set(GameState::Menu);
    }
}

#[cfg(test)]
#[path = "../tests/unit/pause.rs"]
mod tests;
