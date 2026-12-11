//! Az inventory oldalpanel (a képernyő jobb oldalán, a szélesség harmada). Tab vagy I
//! nyitja / zárja. Az Y a legközelebbi turret panelját is megnyitja a másik oldalon
//! (`turret`).
//!
//! A panel szakaszokból áll (fejléc, fegyverslotok, rács, részletek, súgó); új információ
//! egy új szakasz hozzáadásával kerülhet bele a `spawn_panel`-ben. A tartalom csak akkor
//! frissül, ha az `Inventory` (vagy a kijelölés / kurzor / a kézben lévő fegyver) megváltozott.

mod turret;

use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use bevy::window::PrimaryWindow;

use super::drag::{DragState, PanelCursor, Selection};
use super::{
    COLS, Inventory, InventoryOpen, ROWS, SLOT_COUNT, Slot, SlotContent, TURRET_WEAPON_INDEX,
    TurretPanel, WEAPON_SLOT_BASE, WEAPON_SLOTS, content_at, slot_of, weapon_slot,
};
use crate::assets::GameAssets;
use crate::items::{ITEM_SIZE, ItemDefs, ItemIcons};
use crate::player::{Player, PlayerOwner};
use crate::session::SessionState;
use crate::states::{GameState, gameplay_active};
use crate::turret_inventory::{TurretInventory, weapon_summary};
use crate::ui::{HUD_BOTTOM_STRIP_HEIGHT, HUD_RIGHT_TOP_HEIGHT};
use crate::ui_theme::{
    DIVIDER, PANEL_BORDER, TEXT_INFO, TEXT_MUTED, TEXT_PRIMARY, TEXT_TITLE, ui_font,
};
use crate::weapon::WeaponState;

const OPEN_KEYS: [KeyCode; 2] = [KeyCode::Tab, KeyCode::KeyI];

/// A jobb oldali HUD (életerő-panel fent, lőszer-panel lent) között marad hely. A
/// margók a HUD méreteiből jönnek (`ui.rs`), így nem kell őket külön hangolni.
const MARGIN_RIGHT: f32 = 14.0;
const HUD_GAP: f32 = 24.0;
const MARGIN_TOP: f32 = HUD_RIGHT_TOP_HEIGHT + HUD_GAP;
const MARGIN_BOTTOM: f32 = HUD_BOTTOM_STRIP_HEIGHT + HUD_GAP;
/// Ha a panel a HUD elemek között nem fér el (kis ablak), a képernyő széléig nyúlik.
const EDGE_MARGIN: f32 = 8.0;
/// A panel a képernyő szélességének ekkora részét foglalja el.
const PANEL_SHARE: f32 = 1.0 / 3.0;
const MIN_SCALE: f32 = 2.0;
const MAX_SCALE: f32 = 6.0;

// Méretek pixel art pixelben (a UI-szorzóval szorzódnak).
const SLOT_ART: f32 = 18.0;
const GAP_ART: f32 = 1.0;
const PADDING_ART: f32 = 6.0;
const BORDER_ART: f32 = 1.0;
const SECTION_GAP_ART: f32 = 3.0;
const WEAPON_SLOT_HEIGHT_ART: f32 = 26.0;
/// A fegyverslot tetején és alján ennyi hely marad a feliratoknak.
const WEAPON_LABEL_ROW_ART: f32 = 5.0;
/// A fegyver-sprite 32x32-es, de maga a fegyver csak kb. 28x10 pixel a közepén. A kép
/// szorzója ehhez igazodik; a sprite átlátszó széle túllóghat (a slot levágja).
const WEAPON_VISIBLE_HEIGHT_ART: f32 = 12.0;
const WEAPON_SPRITE_ART: f32 = 32.0;
/// A panel függőleges szakaszai közötti hézagok száma (9 szakasz: fejléc, elválasztó,
/// fegyverek, elválasztó, rács, elválasztó, részletek, elválasztó, súgó).
const SECTION_GAPS: f32 = 8.0;
const DIVIDERS: f32 = 4.0;

// A szövegek fix magassága képernyő pixelben (nem skálázódnak).
const HEADER_HEIGHT: f32 = 22.0;
const DETAILS_MIN_HEIGHT: f32 = 64.0;
const HINT_LINE_HEIGHT: f32 = 14.0;
const HINTS: &str = "DRAG  MOVE    RIGHT DRAG  MOVE HALF\n\
G  DROP    SHIFT+G  DROP ONE\n\
DRAG OUTSIDE  DROP ON GROUND\n\
1 / 2 / WHEEL  SWITCH WEAPON";
const HINT_LINES: f32 = 4.0;

/// A panel elrendezése egy adott ablakmérethez.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Layout {
    /// Egész számú UI-szorzó: egy pixel art pixel ennyi képernyő pixel.
    pub scale: f32,
    /// A keret szélessége (a képernyő harmada, a jobb margó nélkül).
    pub width: f32,
    pub top: f32,
    pub bottom: f32,
}

/// A legnagyobb egész szorzó, amelynél a tartalom kifér a képernyő harmadában és a HUD
/// elemek között. Ha a legkisebb sem fér el függőlegesen, a panel a képernyő széléig nyúlik.
pub(super) fn layout_for(window: Vec2) -> Layout {
    let width = (window.x * PANEL_SHARE).floor() - MARGIN_RIGHT;
    let between_hud = window.y - MARGIN_TOP - MARGIN_BOTTOM;
    let fits = |scale: f32, height: f32| {
        Layout::content_width(scale) <= width && Layout::content_height(scale) <= height
    };
    let mut scale = MAX_SCALE;
    while scale > MIN_SCALE && !fits(scale, between_hud) {
        scale -= 1.0;
    }
    let (top, bottom) = if Layout::content_height(scale) <= between_hud {
        (MARGIN_TOP, MARGIN_BOTTOM)
    } else {
        (EDGE_MARGIN, EDGE_MARGIN)
    };
    Layout {
        scale,
        width,
        top,
        bottom,
    }
}

impl Layout {
    /// A rács és a keret szélessége az adott szorzónál.
    pub(super) fn content_width(scale: f32) -> f32 {
        (COLS as f32 * SLOT_ART + (COLS - 1) as f32 * GAP_ART + 2.0 * (PADDING_ART + BORDER_ART))
            * scale
    }

    /// A tartalom legkisebb magassága az adott szorzónál (a részletek ennél nagyobbra nőhetnek).
    pub(super) fn content_height(scale: f32) -> f32 {
        let scaled = 2.0 * (PADDING_ART + BORDER_ART)
            + WEAPON_SLOT_HEIGHT_ART
            + ROWS as f32 * SLOT_ART
            + (ROWS - 1) as f32 * GAP_ART
            + SECTION_GAPS * SECTION_GAP_ART;
        scaled * scale
            + HEADER_HEIGHT
            + DIVIDERS
            + DETAILS_MIN_HEIGHT
            + HINT_LINES * HINT_LINE_HEIGHT
    }

    /// Egy slot 18x18 pixel art pixel, benne a 16x16-os ikon.
    pub(super) fn slot(self) -> f32 {
        SLOT_ART * self.scale
    }

    pub(super) fn icon(self) -> f32 {
        ITEM_SIZE * self.scale
    }

    fn gap(self) -> f32 {
        GAP_ART * self.scale
    }

    fn padding(self) -> f32 {
        PADDING_ART * self.scale
    }

    fn section_gap(self) -> f32 {
        SECTION_GAP_ART * self.scale
    }

    fn grid_width(self) -> f32 {
        COLS as f32 * self.slot() + (COLS - 1) as f32 * self.gap()
    }

    /// A keret belső szélessége (a szövegek fix szélessége ehhez igazodik).
    fn inner_width(self) -> f32 {
        self.width - 2.0 * (self.padding() + BORDER_ART * self.scale)
    }

    fn weapon_slot_size(self) -> Vec2 {
        Vec2::new(
            ((self.inner_width() - self.section_gap()) * 0.5).floor(),
            WEAPON_SLOT_HEIGHT_ART * self.scale,
        )
    }

    /// A fegyverkép egész szorzója: a fegyver kiférjen a feliratok között és a slot szélességében.
    pub(super) fn weapon_icon_scale(self) -> f32 {
        let room = (WEAPON_SLOT_HEIGHT_ART - 2.0 * WEAPON_LABEL_ROW_ART) * self.scale;
        let by_height = (room / WEAPON_VISIBLE_HEIGHT_ART).floor();
        let by_width = (self.weapon_slot_size().x / WEAPON_SPRITE_ART).floor();
        by_height.min(by_width).max(1.0)
    }
}

const SLOT_BACKGROUND: Color = Color::srgba(0.12, 0.14, 0.16, 0.9);
const SLOT_BACKGROUND_SELECTED: Color = Color::srgba(0.22, 0.2, 0.12, 0.95);
const SLOT_BORDER: Color = Color::srgba(0.4, 0.45, 0.44, 0.75);
const SLOT_BORDER_HOVER: Color = Color::srgba(1.0, 0.82, 0.35, 0.95);
const SLOT_BORDER_SELECTED: Color = Color::srgba(0.95, 0.95, 0.9, 0.95);
const DRAGGED_ICON: Color = Color::srgba(1.0, 1.0, 1.0, 0.35);
const WEAPON_IN_HAND: Color = Color::srgb(1.0, 0.86, 0.4);
/// A fegyverek sötét pixel artok: világosabb háttér előtt olvashatók.
const WEAPON_SLOT_BACKGROUND: Color = Color::srgba(0.29, 0.32, 0.32, 0.92);
const WEAPON_SLOT_BACKGROUND_SELECTED: Color = Color::srgba(0.4, 0.37, 0.24, 0.95);

/// A teljes képernyős konténer; az `InventoryOpen` szerint látszik.
#[derive(Component)]
pub(super) struct InventoryPanel {
    pub layout: Layout,
}

/// A látható keret. A kurzor ezen belül van-e, innen tudjuk, hogy "kívülre" húztak.
#[derive(Component)]
pub(super) struct PanelFrame;

/// Egy rácsmező vagy fegyverslot. A gyerek entityk az ikon és a darabszám (fegyvernél
/// a tár), hogy ne kelljen keresni őket.
#[derive(Component)]
pub(crate) struct InventorySlot {
    pub index: usize,
    icon: Entity,
    count: Entity,
}

/// A fegyverslot további feliratai: a fegyver neve és a "IN HAND" jelölés.
#[derive(Component)]
struct WeaponSlotView {
    name: Entity,
    tag: Entity,
}

#[derive(Component)]
struct UsedCounter;

#[derive(Component)]
struct DetailsName;

#[derive(Component)]
struct DetailsMeta;

#[derive(Component)]
struct DetailsText;

/// A kurzort követő "kézben tartott" stack.
#[derive(Component)]
struct DragGhost {
    icon: Entity,
    count: Entity,
}

pub(super) fn add_systems(app: &mut App) {
    app.add_systems(
        Update,
        (
            (
                toggle_panel.run_if(gameplay_active),
                turret::toggle.run_if(gameplay_active),
                turret::keep_valid,
                ensure_panel,
                turret::ensure_panel,
                sync_visibility,
                turret::sync_visibility,
                track_cursor,
            ),
            (
                refresh_contents,
                refresh_weapon_slots,
                turret::refresh_slots,
                turret::refresh_status,
                style_slots,
                refresh_details,
                update_ghost,
            ),
        )
            .chain()
            .run_if(in_state(GameState::Playing)),
    );
}

fn toggle_panel(keys: Res<ButtonInput<KeyCode>>, mut open: ResMut<InventoryOpen>) {
    if OPEN_KEYS.iter().any(|key| keys.just_pressed(*key)) {
        open.0 = !open.0;
    }
}

fn sync_visibility(
    open: Res<InventoryOpen>,
    mut panels: Query<&mut Visibility, With<InventoryPanel>>,
) {
    for mut visibility in &mut panels {
        visibility.set_if_neq(if open.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// Létrehozza a panelt, és újraépíti, ha az ablak mérete másik elrendezést kíván.
fn ensure_panel(
    mut commands: Commands,
    assets: Res<GameAssets>,
    window: Single<&Window, With<PrimaryWindow>>,
    panels: Query<(Entity, &InventoryPanel)>,
) {
    let layout = layout_for(window.size());
    if let Some((entity, panel)) = panels.iter().next() {
        if panel.layout == layout {
            return;
        }
        commands.entity(entity).despawn();
    }
    spawn_panel(&mut commands, &assets, layout);
}

fn divider(parent: &mut ChildSpawnerCommands) {
    parent.spawn((
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(1.0),
            ..default()
        },
        BackgroundColor(DIVIDER),
    ));
}

fn label(
    parent: &mut ChildSpawnerCommands,
    assets: &GameAssets,
    text: &str,
    size: f32,
    bold: bool,
    color: Color,
    width: f32,
) -> Entity {
    // Fix szélesség: a százalékos szélességű szöveg magassága rosszul mérődött.
    parent
        .spawn((
            Text::new(text),
            ui_font(assets, size, bold),
            TextColor(color),
            Node {
                width: Val::Px(width),
                ..default()
            },
        ))
        .id()
}

fn spawn_panel(commands: &mut Commands, assets: &GameAssets, layout: Layout) {
    let font = ui_font(assets, 15.0, true);
    let inner = layout.inner_width();

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::FlexEnd,
                align_items: AlignItems::Stretch,
                padding: UiRect {
                    right: Val::Px(MARGIN_RIGHT),
                    top: Val::Px(layout.top),
                    bottom: Val::Px(layout.bottom),
                    left: Val::Px(0.0),
                },
                ..default()
            },
            ZIndex(40),
            Visibility::Hidden,
            InventoryPanel { layout },
            DespawnOnExit(GameState::Playing),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(layout.width),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(layout.section_gap()),
                    padding: UiRect::all(Val::Px(layout.padding())),
                    border: UiRect::all(Val::Px(BORDER_ART * layout.scale)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.03, 0.05, 0.07, 0.94)),
                BorderColor::all(PANEL_BORDER),
                RelativeCursorPosition::default(),
                PanelFrame,
            ))
            .with_children(|panel| {
                // fejléc: cím és a foglalt slotok száma
                panel
                    .spawn(Node {
                        width: Val::Px(inner),
                        height: Val::Px(HEADER_HEIGHT),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|header| {
                        header.spawn((
                            Text::new("INVENTORY"),
                            ui_font(assets, 16.0, true),
                            TextColor(TEXT_TITLE),
                        ));
                        header.spawn((
                            Text::new(format!("0/{SLOT_COUNT}")),
                            ui_font(assets, 13.0, false),
                            TextColor(TEXT_MUTED),
                            UsedCounter,
                        ));
                    });
                divider(panel);

                // a két fegyverslot
                panel
                    .spawn(Node {
                        width: Val::Px(inner),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        ..default()
                    })
                    .with_children(|row| {
                        for slot in 0..WEAPON_SLOTS {
                            spawn_weapon_slot(
                                row,
                                assets,
                                WEAPON_SLOT_BASE + slot,
                                &(slot + 1).to_string(),
                                "IN HAND",
                                layout.weapon_slot_size(),
                                layout,
                            );
                        }
                    });
                divider(panel);

                // rács
                panel
                    .spawn(Node {
                        width: Val::Px(layout.grid_width()),
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(layout.gap()),
                        row_gap: Val::Px(layout.gap()),
                        ..default()
                    })
                    .with_children(|grid| {
                        for index in 0..SLOT_COUNT {
                            spawn_slot(grid, index, layout, &font);
                        }
                    });
                divider(panel);

                // részletek: a kurzor alatti (vagy kijelölt) tárgy adatai. Kitölti a maradék
                // helyet; ide kerülhet később további információ.
                panel
                    .spawn(Node {
                        width: Val::Px(inner),
                        min_height: Val::Px(DETAILS_MIN_HEIGHT),
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(layout.scale),
                        ..default()
                    })
                    .with_children(|details| {
                        let name =
                            label(details, assets, "NO ITEM", 14.0, true, TEXT_PRIMARY, inner);
                        let meta = label(details, assets, "", 12.0, false, TEXT_MUTED, inner);
                        let text = label(details, assets, "", 12.0, false, TEXT_INFO, inner);
                        details.commands().entity(name).insert(DetailsName);
                        details.commands().entity(meta).insert(DetailsMeta);
                        details.commands().entity(text).insert(DetailsText);
                    });
                divider(panel);

                // súgó
                label(panel, assets, HINTS, 11.0, false, TEXT_MUTED, inner);
            });

            // A kurzort követő stack; a gyökér gyereke, így a panellel együtt rejtődik.
            let mut icon = Entity::PLACEHOLDER;
            let mut count = Entity::PLACEHOLDER;
            let ghost = root
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Px(layout.icon()),
                        height: Val::Px(layout.icon()),
                        ..default()
                    },
                    ZIndex(10),
                    Visibility::Hidden,
                ))
                .with_children(|ghost| {
                    icon = ghost
                        .spawn((
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            ImageNode::default().with_color(Color::srgba(1.0, 1.0, 1.0, 0.85)),
                        ))
                        .id();
                    count = ghost
                        .spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                right: Val::Px(layout.scale),
                                bottom: Val::Px(0.0),
                                ..default()
                            },
                            Text::new(""),
                            font.clone(),
                            TextColor(Color::WHITE),
                        ))
                        .id();
                })
                .id();
            root.commands()
                .entity(ghost)
                .insert(DragGhost { icon, count });
        });
}

fn spawn_slot(grid: &mut ChildSpawnerCommands, index: usize, layout: Layout, font: &TextFont) {
    let mut slot = grid.spawn((
        Node {
            width: Val::Px(layout.slot()),
            height: Val::Px(layout.slot()),
            border: UiRect::all(Val::Px(1.0)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        // A Button miatt a slot Interaction-képes, a pozíciót a RelativeCursorPosition adja.
        Button,
        RelativeCursorPosition::default(),
        BackgroundColor(SLOT_BACKGROUND),
        BorderColor::all(SLOT_BORDER),
    ));

    let (mut icon, mut count) = (Entity::PLACEHOLDER, Entity::PLACEHOLDER);
    slot.with_children(|slot| {
        icon = slot
            .spawn((
                Node {
                    width: Val::Px(layout.icon()),
                    height: Val::Px(layout.icon()),
                    ..default()
                },
                ImageNode::default(),
                Visibility::Hidden,
            ))
            .id();
        count = slot
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(layout.scale),
                    bottom: Val::Px(0.0),
                    ..default()
                },
                Text::new(""),
                font.clone(),
                TextColor(Color::WHITE),
                TextShadow {
                    offset: Vec2::new(1.0, 1.0),
                    color: Color::srgba(0.0, 0.0, 0.0, 0.9),
                },
            ))
            .id();
    });
    slot.insert(InventorySlot { index, icon, count });
}

/// Egy nagy fegyverslot (a játékosé vagy a turreté). A `tag` a fegyver "IN HAND" /
/// "MOUNTED" jelölése, a `number` a bal felső sarokban lévő felirat.
fn spawn_weapon_slot(
    row: &mut ChildSpawnerCommands,
    assets: &GameAssets,
    index: usize,
    number: &str,
    tag: &str,
    size: Vec2,
    layout: Layout,
) {
    let inset = Val::Px(2.0 * layout.scale);
    let corner = |left: bool, top: bool| Node {
        position_type: PositionType::Absolute,
        left: if left { inset } else { Val::Auto },
        right: if left { Val::Auto } else { inset },
        top: if top { inset } else { Val::Auto },
        bottom: if top { Val::Auto } else { inset },
        ..default()
    };
    let shadow = TextShadow {
        offset: Vec2::new(1.0, 1.0),
        color: Color::srgba(0.0, 0.0, 0.0, 0.9),
    };

    let mut node = row.spawn((
        Node {
            width: Val::Px(size.x),
            height: Val::Px(size.y),
            border: UiRect::all(Val::Px(1.0)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            overflow: Overflow::clip(),
            ..default()
        },
        Button,
        RelativeCursorPosition::default(),
        BackgroundColor(WEAPON_SLOT_BACKGROUND),
        BorderColor::all(SLOT_BORDER),
    ));
    let mut entities = [Entity::PLACEHOLDER; 4];
    node.with_children(|parent| {
        parent.spawn((
            corner(true, true),
            Text::new(number),
            ui_font(assets, 13.0, true),
            TextColor(TEXT_MUTED),
        ));
        entities[0] = parent
            .spawn((Node::default(), ImageNode::default(), Visibility::Hidden))
            .id();
        entities[1] = parent
            .spawn((
                corner(false, false),
                Text::new(""),
                ui_font(assets, 13.0, true),
                TextColor(Color::WHITE),
                shadow,
            ))
            .id();
        entities[2] = parent
            .spawn((
                corner(true, false),
                Text::new("EMPTY"),
                ui_font(assets, 11.0, true),
                TextColor(TEXT_MUTED),
                shadow,
            ))
            .id();
        entities[3] = parent
            .spawn((
                corner(false, true),
                Text::new(tag),
                ui_font(assets, 10.0, true),
                TextColor(WEAPON_IN_HAND),
                Visibility::Hidden,
            ))
            .id();
    });
    let [icon, count, name, tag] = entities;
    node.insert((
        InventorySlot { index, icon, count },
        WeaponSlotView { name, tag },
    ));
}

/// Melyik slot / a panel melyik része van a kurzor alatt. Zárt panelnél semmi. A turret
/// panelje csak nyitva számít: egy rejtett node `RelativeCursorPosition`-je elavult maradna.
fn track_cursor(
    open: Res<InventoryOpen>,
    turret_panel: Res<TurretPanel>,
    frames: Query<&RelativeCursorPosition, With<PanelFrame>>,
    turret_frames: Query<&RelativeCursorPosition, With<turret::TurretFrame>>,
    slots: Query<(&InventorySlot, &RelativeCursorPosition)>,
    mut cursor: ResMut<PanelCursor>,
) {
    let turret_open = turret_panel.0.is_some();
    let next = if open.0 {
        PanelCursor {
            slot: slots
                .iter()
                .filter(|(slot, _)| {
                    turret_open || !slot_of(slot.index).is_some_and(Slot::is_turret)
                })
                .find(|(_, position)| position.cursor_over)
                .map(|(slot, _)| slot.index),
            over_panel: frames.iter().any(|position| position.cursor_over)
                || (turret_open && turret_frames.iter().any(|position| position.cursor_over)),
        }
    } else {
        PanelCursor::default()
    };
    cursor.set_if_neq(next);
}

/// A slotok ikonja és darabszáma. Csak akkor fut le érdemben, ha a helyi játékos
/// Inventory-ja megváltozott, vagy most épültek a slotok.
fn refresh_contents(
    session: Res<SessionState>,
    icons: Res<ItemIcons>,
    players: Query<(&PlayerOwner, Ref<Inventory>), With<Player>>,
    new_slots: Query<(), Added<InventorySlot>>,
    slots: Query<&InventorySlot>,
    mut images: Query<(&mut ImageNode, &mut Visibility)>,
    mut texts: Query<&mut Text>,
) {
    let Some((_, inventory)) = players
        .iter()
        .find(|(owner, _)| owner.0 == session.local_slot)
    else {
        return;
    };
    if !inventory.is_changed() && new_slots.is_empty() {
        return;
    }

    for slot in &slots {
        if !matches!(slot_of(slot.index), Some(Slot::Cell(_))) {
            continue;
        }
        let stack = inventory.slots.get(slot.index).copied().flatten();

        if let Ok((mut image, mut visibility)) = images.get_mut(slot.icon) {
            match stack.and_then(|stack| icons.get(stack.id)) {
                Some(handle) => {
                    if image.image != handle {
                        image.image = handle;
                    }
                    visibility.set_if_neq(Visibility::Inherited);
                }
                None => {
                    visibility.set_if_neq(Visibility::Hidden);
                }
            }
        }
        if let Ok(mut text) = texts.get_mut(slot.count) {
            let label = match stack {
                Some(stack) if stack.count > 1 => stack.count.to_string(),
                _ => String::new(),
            };
            if text.0 != label {
                text.0 = label;
            }
        }
    }
}

/// A slot tartalma úgy, ahogy a játékos látja: a kézben lévő fegyvernél a valós tárral
/// (a slotban tárolt érték csak fegyverváltáskor frissül).
fn live_content(
    inventory: &Inventory,
    state: Option<&WeaponState>,
    turret: Option<&TurretInventory>,
    index: usize,
) -> Option<SlotContent> {
    match content_at(inventory, turret, index)? {
        SlotContent::Weapon(mut item)
            if weapon_slot(index) == Some(usize::from(inventory.active_weapon)) =>
        {
            if let Some(state) = state.filter(|state| state.kind == item.kind) {
                item.mag = state.mag;
            }
            Some(SlotContent::Weapon(item))
        }
        content => Some(content),
    }
}

/// A két fegyverslot: kép, név, tár és a "IN HAND" jelölés. A kézben lévő fegyver tára
/// lövésenként változik, ezért ez a `WeaponState` változására is lefut.
fn refresh_weapon_slots(
    assets: Res<GameAssets>,
    session: Res<SessionState>,
    players: Query<(&PlayerOwner, Ref<Inventory>, Ref<WeaponState>), With<Player>>,
    panels: Query<Ref<InventoryPanel>>,
    slots: Query<(&InventorySlot, &WeaponSlotView)>,
    mut images: Query<(&mut ImageNode, &mut Node, &mut Visibility)>,
    mut texts: Query<&mut Text>,
    mut visibilities: Query<&mut Visibility, Without<ImageNode>>,
) {
    let Some((_, inventory, state)) = players
        .iter()
        .find(|(owner, _, _)| owner.0 == session.local_slot)
    else {
        return;
    };
    let Some(panel) = panels.iter().next() else {
        return;
    };
    if !inventory.is_changed() && !state.is_changed() && !panel.is_added() {
        return;
    }
    let icon_scale = panel.layout.weapon_icon_scale();

    for (slot, view) in &slots {
        // A turret fegyverslotját a turret panel frissíti.
        if weapon_slot(slot.index).is_none() {
            continue;
        }
        let item = match live_content(&inventory, Some(&state), None, slot.index) {
            Some(SlotContent::Weapon(item)) => Some(item),
            _ => None,
        };
        let in_hand =
            item.is_some() && weapon_slot(slot.index) == Some(usize::from(inventory.active_weapon));

        if let Ok((mut image, mut node, mut visibility)) = images.get_mut(slot.icon) {
            match item {
                Some(item) => {
                    let handle = item.kind.image(&assets);
                    if image.image != handle {
                        image.image = handle;
                    }
                    let size = item.kind.sprite_size() * icon_scale;
                    // A sprite átlátszó széle nagyobb a slotnál: a minimum nélkül a layout
                    // összenyomná a képet a slot magasságára.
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
        let mag = item.map_or(String::new(), |item| {
            format!("{}/{}", item.mag, item.kind.mag_size())
        });
        let name = item.map_or("EMPTY".to_string(), |item| item.kind.name().to_uppercase());
        for (entity, value) in [(slot.count, mag), (view.name, name)] {
            if let Ok(mut text) = texts.get_mut(entity)
                && text.0 != value
            {
                text.0 = value;
            }
        }
        if let Ok(mut visibility) = visibilities.get_mut(view.tag) {
            visibility.set_if_neq(if in_hand {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    }
}

/// Keret és háttér: kurzor alatt arany, kijelölve világos, a húzott forrás elhalványul.
fn style_slots(
    open: Res<InventoryOpen>,
    cursor: Res<PanelCursor>,
    selection: Res<Selection>,
    drag: Res<DragState>,
    mut slots: Query<(&InventorySlot, &mut BorderColor, &mut BackgroundColor)>,
    mut images: Query<&mut ImageNode>,
) {
    if !open.0 {
        return;
    }
    let dragged = drag.0.map(|drag| drag.index);
    for (slot, mut border, mut background) in &mut slots {
        let selected = selection.0 == Some(slot.index);
        let hovered = cursor.slot == Some(slot.index);

        let border_color = if hovered {
            SLOT_BORDER_HOVER
        } else if selected {
            SLOT_BORDER_SELECTED
        } else {
            SLOT_BORDER
        };
        if border.top != border_color {
            *border = BorderColor::all(border_color);
        }
        let weapon = slot_of(slot.index).is_some_and(Slot::is_weapon);
        let background_color = match (weapon, selected) {
            (true, true) => WEAPON_SLOT_BACKGROUND_SELECTED,
            (true, false) => WEAPON_SLOT_BACKGROUND,
            (false, true) => SLOT_BACKGROUND_SELECTED,
            (false, false) => SLOT_BACKGROUND,
        };
        if background.0 != background_color {
            background.0 = background_color;
        }

        if let Ok(mut image) = images.get_mut(slot.icon) {
            let color = if dragged == Some(slot.index) {
                DRAGGED_ICON
            } else {
                Color::WHITE
            };
            if image.color != color {
                image.color = color;
            }
        }
    }
}

/// Részletek és számláló. A szövegeket csak akkor építi újra, ha a megjelenített
/// tárgy vagy a foglalt slotok száma változott.
fn refresh_details(
    open: Res<InventoryOpen>,
    session: Res<SessionState>,
    defs: Res<ItemDefs>,
    cursor: Res<PanelCursor>,
    selection: Res<Selection>,
    drag: Res<DragState>,
    turret_panel: Res<TurretPanel>,
    players: Query<(&PlayerOwner, &Inventory, Option<&WeaponState>), With<Player>>,
    turrets: Query<&TurretInventory>,
    rebuilt: Query<(), Added<DetailsName>>,
    mut last: Local<Option<(Option<SlotContent>, usize)>>,
    mut name: Query<
        &mut Text,
        (
            With<DetailsName>,
            Without<DetailsMeta>,
            Without<DetailsText>,
            Without<UsedCounter>,
        ),
    >,
    mut meta: Query<
        &mut Text,
        (
            With<DetailsMeta>,
            Without<DetailsName>,
            Without<DetailsText>,
            Without<UsedCounter>,
        ),
    >,
    mut text: Query<
        &mut Text,
        (
            With<DetailsText>,
            Without<DetailsName>,
            Without<DetailsMeta>,
            Without<UsedCounter>,
        ),
    >,
    mut counter: Query<
        &mut Text,
        (
            With<UsedCounter>,
            Without<DetailsName>,
            Without<DetailsMeta>,
            Without<DetailsText>,
        ),
    >,
) {
    if !open.0 {
        return;
    }
    let Some((_, inventory, state)) = players
        .iter()
        .find(|(owner, _, _)| owner.0 == session.local_slot)
    else {
        return;
    };
    let turret = turret_panel.0.and_then(|entity| turrets.get(entity).ok());
    // Húzás közben a kézben tartott tárgy adatai látszanak.
    let index = drag
        .0
        .map(|drag| drag.index)
        .or(cursor.slot)
        .or(selection.0);
    let shown = drag
        .0
        .map(|drag| drag.content)
        .or_else(|| live_content(inventory, state, turret, index?));
    let key = (shown, inventory.used_slots());
    if *last == Some(key) && rebuilt.is_empty() {
        return;
    }
    *last = Some(key);

    let (title, info, description) = match shown {
        Some(SlotContent::Stack(stack)) => match defs.get(stack.id) {
            Some(def) => (
                def.name.to_uppercase(),
                format!("COUNT {} / {}", stack.count, def.max_stack),
                def.description.to_string(),
            ),
            None => Default::default(),
        },
        Some(SlotContent::Weapon(item)) => {
            let info = if index == Some(TURRET_WEAPON_INDEX) {
                format!("MOUNTED   {}", weapon_summary(item))
            } else {
                let hand = match index.and_then(weapon_slot) {
                    Some(slot) if slot == usize::from(inventory.active_weapon) => {
                        "IN HAND".to_string()
                    }
                    Some(slot) => format!("PRESS {} TO EQUIP", slot + 1),
                    None => String::new(),
                };
                format!("MAGAZINE {} / {}   {hand}", item.mag, item.kind.mag_size())
            };
            (
                item.kind.name().to_uppercase(),
                info,
                item.kind.description().to_string(),
            )
        }
        None => (
            "NO ITEM".to_string(),
            "Hover or click a slot.".to_string(),
            String::new(),
        ),
    };
    for (mut target, value) in [
        (name.single_mut(), title),
        (meta.single_mut(), info),
        (text.single_mut(), description),
    ]
    .into_iter()
    .filter_map(|(target, value)| Some((target.ok()?, value)))
    {
        if target.0 != value {
            target.0 = value;
        }
    }
    if let Ok(mut counter) = counter.single_mut() {
        counter.0 = format!("{}/{}", key.1, SLOT_COUNT);
    }
}

/// A húzott stack (vagy fegyver) a kurzor alatt, a mozgatott darabszámmal.
fn update_ghost(
    drag: Res<DragState>,
    open: Res<InventoryOpen>,
    assets: Res<GameAssets>,
    icons: Res<ItemIcons>,
    window: Single<&Window, With<PrimaryWindow>>,
    panels: Query<&InventoryPanel>,
    mut ghosts: Query<(&DragGhost, &mut Node, &mut Visibility)>,
    mut images: Query<(&mut ImageNode, &mut Node), Without<DragGhost>>,
    mut texts: Query<&mut Text>,
) {
    let Ok((ghost, mut node, mut visibility)) = ghosts.single_mut() else {
        return;
    };
    let (Some(drag), true, Some(cursor), Some(panel)) = (
        drag.0,
        open.0,
        window.cursor_position(),
        panels.iter().next(),
    ) else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };

    let (handle, size, label) = match drag.content {
        SlotContent::Stack(stack) => (
            icons.get(stack.id),
            Vec2::splat(panel.layout.icon()),
            if drag.amount > 1 {
                drag.amount.to_string()
            } else {
                String::new()
            },
        ),
        SlotContent::Weapon(item) => (
            Some(item.kind.image(&assets)),
            item.kind.sprite_size() * panel.layout.weapon_icon_scale(),
            String::new(),
        ),
    };
    node.left = Val::Px(cursor.x - size.x * 0.5);
    node.top = Val::Px(cursor.y - size.y * 0.5);
    node.width = Val::Px(size.x);
    node.height = Val::Px(size.y);
    node.min_width = Val::Px(size.x);
    node.min_height = Val::Px(size.y);
    visibility.set_if_neq(Visibility::Inherited);

    if let Ok((mut image, _)) = images.get_mut(ghost.icon)
        && let Some(handle) = handle
        && image.image != handle
    {
        image.image = handle;
    }
    if let Ok(mut text) = texts.get_mut(ghost.count)
        && text.0 != label
    {
        text.0 = label;
    }
}
