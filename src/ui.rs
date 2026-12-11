use bevy::prelude::*;
use bevy::window::{CursorOptions, PrimaryWindow};

use crate::assets::GameAssets;
use crate::combat::{Dead, EnemyKilled, Health};
use crate::enemy::EnemyVisual;
use crate::gameplay::{MatchStats, ObjectiveStatus};
use crate::inventory::{Inventory, InventoryOpen, WEAPON_SLOTS};
use crate::player::{Player, PlayerOwner, Stamina};
use crate::session::{SessionState, authority_active};
use crate::states::{GameSet, GameState, InputCaptureBlocked, Paused, gameplay_active};
use crate::ui_theme::{
    BUTTON_BACKGROUND, BUTTON_BORDER, TEXT_MUTED, TEXT_PRIMARY, framed_image, style_button, ui_font,
};
use crate::weapon::WeaponState;

const CONTROLS_HINT: &str = "WASD MOVE   SHIFT SPRINT   LMB FIRE   1/2 WHEEL WEAPON   R RELOAD   T TURRET   Q PICK UP   TAB INVENTORY   Y TURRET INV   E/B/C REPAIR/BATTERY/AMMO   H HEAL";

pub const ZONE_NAME: &str = "DUSTWIND JUNCTION";

#[derive(Component, Clone, Copy)]
enum HudText {
    Health,
    Stamina,
    Ammo,
    WeaponName,
    Hostiles,
    Kills,
    Objective,
    Network,
    Hint,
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

/// Vertical vitals bar; `kind` picks which stat drives the fill.
#[derive(Component, Clone, Copy)]
enum VitalBar {
    Health,
    Stamina,
}

/// One tick of the segmented magazine gauge.
#[derive(Component)]
struct MagTick(usize);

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

/// Thin reload progress strip under the magazine gauge.
#[derive(Component)]
struct ReloadBar;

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

/// A rögzített HUD panelek méretei; a `hud_blocks` és az inventory panel margói is ezekből jönnek.
pub(crate) const HUD_BOTTOM_STRIP_HEIGHT: f32 = 118.0;
pub(crate) const HUD_RIGHT_WIDTH: f32 = 196.0;
pub(crate) const HUD_RIGHT_TOP_HEIGHT: f32 = 194.0;
const HUD_LEFT_WIDTH: f32 = 330.0;
const HUD_LEFT_HEIGHT: f32 = 86.0;

/// True when a viewport point sits on one of the fixed HUD panels
/// (zone block, vitals panel, bottom strip with hotbar / help / ammo).
pub fn hud_blocks(point: Vec2, size: Vec2) -> bool {
    point.y > size.y - HUD_BOTTOM_STRIP_HEIGHT
        || (point.x > size.x - HUD_RIGHT_WIDTH && point.y < HUD_RIGHT_TOP_HEIGHT)
        || (point.x < HUD_LEFT_WIDTH && point.y < HUD_LEFT_HEIGHT)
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
            // zone name, top-left
            // -------------------------------------------------------------
            root.spawn((
                text_node(Val::Px(16.0), Val::Px(12.0)),
                Text::new(ZONE_NAME),
                ui_font(&assets, 19.0, true),
                TextColor(Color::srgb(0.92, 0.88, 0.78)),
                TextShadow {
                    offset: Vec2::new(2.0, 2.0),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.85),
                },
            ));
            root.spawn((
                text_node(Val::Px(17.0), Val::Px(38.0)),
                Text::new("SECTOR 7  //  LONG NIGHT"),
                ui_font(&assets, 11.0, false),
                TextColor(Color::srgba(0.62, 0.68, 0.66, 0.9)),
            ));
            root.spawn((
                text_node(Val::Px(17.0), Val::Px(56.0)),
                Text::new("KILLS 0"),
                ui_font(&assets, 12.0, true),
                TextColor(Color::srgb(0.9, 0.62, 0.3)),
                HudText::Kills,
            ));
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(17.0),
                    top: Val::Px(78.0),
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
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(17.0),
                    top: Val::Px(98.0),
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

            // -------------------------------------------------------------
            // vitals panel, top-right
            // -------------------------------------------------------------
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(14.0),
                    top: Val::Px(14.0),
                    width: Val::Px(176.0),
                    height: Val::Px(156.0),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                framed_image(assets.ui_panel.clone(), 5.0),
                BorderColor::all(Color::srgba(0.84, 0.69, 0.36, 0.55)),
                BackgroundColor(Color::srgba(0.015, 0.025, 0.03, 0.72)),
            ))
            .with_children(|panel| {
                spawn_vital_bar(panel, &assets, VitalBar::Health, 16.0);
                spawn_vital_bar(panel, &assets, VitalBar::Stamina, 100.0);
            });

            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(16.0),
                    top: Val::Px(178.0),
                    ..default()
                },
                Text::new("HOSTILES 0"),
                ui_font(&assets, 13.0, true),
                TextColor(Color::srgb(0.95, 0.4, 0.3)),
                TextShadow {
                    offset: Vec2::new(1.0, 2.0),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.85),
                },
                HudText::Hostiles,
            ));
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(16.0),
                    top: Val::Px(198.0),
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
            // hotbar, bottom-left
            // -------------------------------------------------------------
            root.spawn((Node {
                position_type: PositionType::Absolute,
                left: Val::Px(14.0),
                bottom: Val::Px(14.0),
                height: Val::Px(48.0),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(6.0),
                ..default()
            },))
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

            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(14.0),
                    bottom: Val::Px(70.0),
                    ..default()
                },
                Text::new(CONTROLS_HINT),
                ui_font(&assets, 12.0, false),
                TextColor(Color::srgba(0.66, 0.72, 0.7, 0.92)),
                TextShadow {
                    offset: Vec2::new(1.0, 1.0),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.9),
                },
                HudText::Hint,
            ));

            // -------------------------------------------------------------
            // ammo panel, bottom-right
            // -------------------------------------------------------------
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(14.0),
                    bottom: Val::Px(14.0),
                    width: Val::Px(176.0),
                    height: Val::Px(104.0),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                framed_image(assets.ui_panel.clone(), 5.0),
                BorderColor::all(Color::srgba(0.84, 0.69, 0.36, 0.55)),
                BackgroundColor(Color::srgba(0.015, 0.025, 0.03, 0.72)),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        right: Val::Px(14.0),
                        top: Val::Px(8.0),
                        width: Val::Px(14.0),
                        height: Val::Px(14.0),
                        ..default()
                    },
                    ImageNode {
                        image: assets.icon_ammo.clone(),
                        color: Color::srgba(0.95, 0.86, 0.6, 0.9),
                        ..default()
                    },
                ));
                panel.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(14.0),
                        top: Val::Px(8.0),
                        ..default()
                    },
                    Text::new("5.56 // G36"),
                    ui_font(&assets, 11.0, false),
                    TextColor(Color::srgba(0.66, 0.72, 0.7, 0.95)),
                    HudText::WeaponName,
                ));
                panel.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(14.0),
                        top: Val::Px(24.0),
                        width: Val::Px(148.0),
                        ..default()
                    },
                    Text::new("--/--"),
                    ui_font(&assets, 30.0, true),
                    TextColor(Color::srgb(0.95, 0.86, 0.6)),
                    TextShadow {
                        offset: Vec2::new(2.0, 2.0),
                        color: Color::srgba(0.0, 0.0, 0.0, 0.85),
                    },
                    TextLayout::justify(Justify::Right),
                    HudText::Ammo,
                ));

                // segmented magazine gauge: one tick per round
                panel
                    .spawn((Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(14.0),
                        top: Val::Px(64.0),
                        width: Val::Px(148.0),
                        height: Val::Px(12.0),
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(2.0),
                        ..default()
                    },))
                    .with_children(|gauge| {
                        for index in 0..24 {
                            gauge.spawn((
                                Node {
                                    width: Val::Px(4.0),
                                    height: Val::Px(12.0),
                                    border: UiRect::all(Val::Px(1.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.1, 0.12, 0.12)),
                                BorderColor::all(Color::srgba(0.0, 0.0, 0.0, 0.6)),
                                MagTick(index),
                            ));
                        }
                    });

                panel.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(14.0),
                        top: Val::Px(84.0),
                        width: Val::Px(148.0),
                        height: Val::Px(6.0),
                        border: UiRect::all(Val::Px(1.0)),
                        display: Display::None,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.07, 0.07, 0.9)),
                    BorderColor::all(Color::srgba(0.0, 0.0, 0.0, 0.7)),
                    ReloadBar,
                ));
            });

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

fn spawn_vital_bar(
    parent: &mut ChildSpawnerCommands,
    assets: &GameAssets,
    kind: VitalBar,
    left: f32,
) {
    let (icon, value_left) = match kind {
        VitalBar::Health => (assets.icon_health.clone(), 16.0),
        VitalBar::Stamina => (assets.icon_stamina.clone(), 100.0),
    };

    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(left + 18.0),
                top: Val::Px(32.0),
                width: Val::Px(24.0),
                height: Val::Px(84.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::FlexEnd,
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.05, 0.05, 0.92)),
            BorderColor::all(Color::srgba(0.0, 0.0, 0.0, 0.8)),
        ))
        .with_children(|track| {
            track.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(match kind {
                    VitalBar::Health => Color::srgb(0.24, 0.86, 0.36),
                    VitalBar::Stamina => Color::srgb(0.94, 0.78, 0.24),
                }),
                kind,
            ));
        });

    parent.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(value_left + 23.0),
            top: Val::Px(12.0),
            width: Val::Px(16.0),
            height: Val::Px(16.0),
            ..default()
        },
        ImageNode::new(icon),
    ));

    parent.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(value_left),
            top: Val::Px(124.0),
            width: Val::Px(60.0),
            ..default()
        },
        Text::new("100"),
        ui_font(assets, 17.0, true),
        TextColor(match kind {
            VitalBar::Health => Color::srgb(0.5, 0.95, 0.55),
            VitalBar::Stamina => Color::srgb(0.97, 0.86, 0.45),
        }),
        TextLayout::justify(Justify::Center),
        match kind {
            VitalBar::Health => HudText::Health,
            VitalBar::Stamina => HudText::Stamina,
        },
    ));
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
    players: Query<(&Health, &Stamina, &WeaponState, &PlayerOwner), (With<Player>, Without<Dead>)>,
    enemies: Query<(), With<EnemyVisual>>,
    objective: Res<ObjectiveStatus>,
    stats: Res<MatchStats>,
    mut texts: Query<(&mut Text, &HudText)>,
    mut widgets: Query<(
        &mut Node,
        &mut BackgroundColor,
        Option<&VitalBar>,
        Option<&MagTick>,
        Option<&ReloadBar>,
    )>,
    mut flashes: Query<&mut DamageFlash>,
    mut last_health: Local<f32>,
) {
    let local_alive = players
        .iter()
        .any(|(_, _, _, owner)| owner.0 == session.local_slot);
    let Some((health, stamina, weapon, owner)) = players
        .iter()
        .find(|(_, _, _, owner)| owner.0 == session.local_slot)
        .or_else(|| players.iter().next())
    else {
        return;
    };

    let mag = weapon.mag as usize;
    let active_ticks = if weapon.mag_size > 0 {
        mag * 24 / weapon.mag_size as usize
    } else {
        0
    };
    for (mut node, mut color, vital, tick, reload) in &mut widgets {
        if let Some(kind) = vital {
            let fraction = match kind {
                VitalBar::Health => health.fraction(),
                VitalBar::Stamina => stamina.current / stamina.max,
            };
            node.height = Val::Percent((fraction * 100.0).clamp(0.0, 100.0));
            *color = BackgroundColor(match kind {
                VitalBar::Health => {
                    if fraction > 0.55 {
                        Color::srgb(0.24, 0.86, 0.36)
                    } else if fraction > 0.25 {
                        Color::srgb(0.95, 0.72, 0.2)
                    } else {
                        Color::srgb(0.95, 0.2, 0.14)
                    }
                }
                VitalBar::Stamina => {
                    if fraction > 0.25 {
                        Color::srgb(0.94, 0.78, 0.24)
                    } else {
                        Color::srgb(0.85, 0.45, 0.18)
                    }
                }
            });
        } else if let Some(tick) = tick {
            *color = BackgroundColor(if tick.0 < active_ticks {
                if weapon.reloading {
                    Color::srgb(0.55, 0.75, 0.8)
                } else {
                    Color::srgb(0.93, 0.8, 0.42)
                }
            } else {
                Color::srgb(0.1, 0.12, 0.12)
            });
        } else if reload.is_some() {
            node.display = if weapon.reloading {
                Display::Flex
            } else {
                Display::None
            };
            node.width = Val::Percent(weapon.reload_fraction * 100.0);
        }
    }

    let hostiles = enemies.iter().count();

    for (mut text, kind) in &mut texts {
        match kind {
            HudText::Health => text.0 = format!("{:.0}", health.current),
            HudText::Stamina => text.0 = format!("{:.0}", stamina.current),
            HudText::Ammo => text.0 = format!("{}/{}", weapon.mag, weapon.mag_size),
            HudText::WeaponName => text.0 = weapon.kind.hud_label().to_string(),
            HudText::Hostiles => text.0 = format!("HOSTILES {}", hostiles),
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
            HudText::Hint => {
                text.0 = if local_alive {
                    CONTROLS_HINT.to_string()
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
