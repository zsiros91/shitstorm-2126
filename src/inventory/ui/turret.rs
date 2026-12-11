//! A turret inventory panelje: a képernyő bal oldalán nyílik, amikor a játékos az Y
//! gombbal megnyitja a legközelebbi turretet (a játékos panelje közben a megszokott
//! helyén, jobb oldalon marad).
//!
//! A panel egy fegyverslotból (a turret fegyvere), egy 4x3-as rácsból és egy
//! állapotblokkból áll. A slotok ugyanolyan `InventorySlot`-ok, mint a játékosé, csak
//! a 32..=44 indexeket kapják, így a húzás és az eldobás ugyanazon a kódon megy át.
//! A tartalom csak akkor frissül, ha a turret inventoryja megváltozott.

use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use bevy::window::PrimaryWindow;

use super::{
    BORDER_ART, DETAILS_MIN_HEIGHT, HEADER_HEIGHT, InventorySlot, Layout, MARGIN_RIGHT,
    WEAPON_SLOT_HEIGHT_ART, WeaponSlotView, divider, label, layout_for, spawn_slot,
    spawn_weapon_slot,
};
use crate::assets::GameAssets;
use crate::combat::{Dead, Health};
use crate::interaction::{INTERACT_RADIUS, nearest_within};
use crate::inventory::{
    InventoryOpen, Slot, TURRET_COLS, TURRET_GRID_SLOTS, TURRET_SLOT_BASE, TURRET_WEAPON_INDEX,
    TurretPanel, slot_of,
};
use crate::items::ItemIcons;
use crate::player::{Player, PlayerOwner};
use crate::session::SessionState;
use crate::states::GameState;
use crate::turret::{Battery, TurretState};
use crate::turret_inventory::{TurretInventory, weapon_facts};
use crate::ui_theme::{PANEL_BORDER, TEXT_INFO, TEXT_MUTED, TEXT_TITLE, ui_font};

const HINTS: &str = "DRAG  MOVE AMMO AND BATTERIES\nDRAG A WEAPON HERE  SWAP THE GUN\nY  CLOSE";

/// A teljes képernyős konténer; a turret panelje a bal szélén ül.
#[derive(Component)]
pub(super) struct TurretPanelRoot {
    layout: Layout,
}

/// A látható keret: a kurzor ezen belül van-e, innen tudjuk, hogy a panelen kívülre húztak-e.
#[derive(Component)]
pub(super) struct TurretFrame;

#[derive(Component)]
pub(super) struct TurretStatusText;

#[derive(Component)]
pub(super) struct TurretHealthText;

/// A turret panelje keskenyebb a játékosénál: a rács szélességét kapja, nem a harmadot.
fn turret_layout(window: Vec2) -> Layout {
    let layout = layout_for(window);
    Layout {
        width: Layout::content_width(layout.scale),
        ..layout
    }
}

/// A helyi játékos pozíciója és a hozzá legközelebbi turret az elérésen belül.
fn nearest_in_reach(
    session: &SessionState,
    players: &Query<(&PlayerOwner, &Transform), (With<Player>, Without<Dead>)>,
    turrets: &Query<(Entity, &Transform), With<TurretInventory>>,
) -> Option<(Vec2, Option<Entity>)> {
    let (_, transform) = players
        .iter()
        .find(|(owner, _)| owner.0 == session.local_slot)?;
    let origin = transform.translation.xy();
    let nearest = nearest_within(
        origin,
        INTERACT_RADIUS,
        turrets
            .iter()
            .map(|(entity, transform)| (entity, transform.translation.xy())),
    );
    Some((origin, nearest))
}

/// Y: megnyitja a legközelebbi turretet (és a játékos panelját is), vagy bezárja mindkettőt.
/// A host ugyanazt a turretet választja ugyanazzal a kereséssel (`ops::nearest_turret`).
pub(super) fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    session: Res<SessionState>,
    mut open: ResMut<InventoryOpen>,
    mut panel: ResMut<TurretPanel>,
    players: Query<(&PlayerOwner, &Transform), (With<Player>, Without<Dead>)>,
    turrets: Query<(Entity, &Transform), With<TurretInventory>>,
) {
    if !keys.just_pressed(KeyCode::KeyY) {
        return;
    }
    if panel.0.is_some() {
        panel.0 = None;
        open.0 = false;
        return;
    }
    if let Some((_, Some(turret))) = nearest_in_reach(&session, &players, &turrets) {
        panel.0 = Some(turret);
        open.0 = true;
    }
}

/// Bezárja a turret panelt, ha a játékos panelje bezárult, a turret megsemmisült, vagy a
/// játékos eltávolodott tőle (a hostnál már nem érvényesülne a művelet).
pub(super) fn keep_valid(
    open: Res<InventoryOpen>,
    session: Res<SessionState>,
    mut panel: ResMut<TurretPanel>,
    players: Query<(&PlayerOwner, &Transform), (With<Player>, Without<Dead>)>,
    turrets: Query<(Entity, &Transform), With<TurretInventory>>,
) {
    let Some(entity) = panel.0 else {
        return;
    };
    let in_reach = open.0
        && nearest_in_reach(&session, &players, &turrets)
            .is_some_and(|(_, nearest)| nearest == Some(entity));
    if !in_reach {
        panel.0 = None;
    }
}

/// Létrehozza a panelt, és újraépíti, ha az ablak mérete másik elrendezést kíván.
pub(super) fn ensure_panel(
    mut commands: Commands,
    assets: Res<GameAssets>,
    window: Single<&Window, With<PrimaryWindow>>,
    panels: Query<(Entity, &TurretPanelRoot)>,
) {
    let layout = turret_layout(window.size());
    if let Some((entity, root)) = panels.iter().next() {
        if root.layout == layout {
            return;
        }
        commands.entity(entity).despawn();
    }
    spawn_panel(&mut commands, &assets, layout);
}

pub(super) fn sync_visibility(
    open: Res<InventoryOpen>,
    panel: Res<TurretPanel>,
    mut roots: Query<&mut Visibility, With<TurretPanelRoot>>,
) {
    let shown = open.0 && panel.0.is_some();
    for mut visibility in &mut roots {
        visibility.set_if_neq(if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

fn spawn_panel(commands: &mut Commands, assets: &GameAssets, layout: Layout) {
    let font = ui_font(assets, 15.0, true);
    let inner = layout.inner_width();
    let grid_width = TURRET_COLS as f32 * layout.slot() + (TURRET_COLS - 1) as f32 * layout.gap();
    let weapon_size = Vec2::new(inner, WEAPON_SLOT_HEIGHT_ART * layout.scale);

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::FlexStart,
                align_items: AlignItems::FlexStart,
                padding: UiRect {
                    left: Val::Px(MARGIN_RIGHT),
                    top: Val::Px(layout.top),
                    bottom: Val::Px(layout.bottom),
                    right: Val::Px(0.0),
                },
                ..default()
            },
            ZIndex(40),
            Visibility::Hidden,
            TurretPanelRoot { layout },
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
                    ..default()
                },
                BackgroundColor(Color::srgba(0.03, 0.05, 0.07, 0.94)),
                BorderColor::all(PANEL_BORDER),
                RelativeCursorPosition::default(),
                TurretFrame,
            ))
            .with_children(|panel| {
                // fejléc: cím és a turret élete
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
                            Text::new("TURRET"),
                            ui_font(assets, 16.0, true),
                            TextColor(TEXT_TITLE),
                        ));
                        header.spawn((
                            Text::new(""),
                            ui_font(assets, 13.0, false),
                            TextColor(TEXT_MUTED),
                            TurretHealthText,
                        ));
                    });
                divider(panel);

                // a turret fegyvere
                panel
                    .spawn(Node {
                        width: Val::Px(inner),
                        ..default()
                    })
                    .with_children(|row| {
                        spawn_weapon_slot(
                            row,
                            assets,
                            TURRET_WEAPON_INDEX,
                            "GUN",
                            "MOUNTED",
                            weapon_size,
                            layout,
                        );
                    });
                divider(panel);

                // lőszer és elem
                panel
                    .spawn(Node {
                        width: Val::Px(grid_width),
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(layout.gap()),
                        row_gap: Val::Px(layout.gap()),
                        ..default()
                    })
                    .with_children(|grid| {
                        for cell in 0..TURRET_GRID_SLOTS {
                            spawn_slot(grid, TURRET_SLOT_BASE + cell, layout, &font);
                        }
                    });
                divider(panel);

                // állapot
                panel
                    .spawn(Node {
                        width: Val::Px(inner),
                        min_height: Val::Px(DETAILS_MIN_HEIGHT),
                        flex_direction: FlexDirection::Column,
                        ..default()
                    })
                    .with_children(|status| {
                        let text = label(status, assets, "", 12.0, false, TEXT_INFO, inner);
                        status.commands().entity(text).insert(TurretStatusText);
                    });
                divider(panel);

                label(panel, assets, HINTS, 11.0, false, TEXT_MUTED, inner);
            });
        });
}

/// A turret rácsa és fegyvere. Csak akkor fut le érdemben, ha a turret inventoryja
/// megváltozott, másik turretet nyitottunk, vagy most épült a panel.
pub(super) fn refresh_slots(
    assets: Res<GameAssets>,
    icons: Res<ItemIcons>,
    panel: Res<TurretPanel>,
    turrets: Query<Ref<TurretInventory>>,
    roots: Query<Ref<TurretPanelRoot>>,
    slots: Query<(&InventorySlot, Option<&WeaponSlotView>)>,
    mut images: Query<(&mut ImageNode, &mut Node, &mut Visibility)>,
    mut texts: Query<&mut Text>,
    mut visibilities: Query<&mut Visibility, Without<ImageNode>>,
) {
    let Some(entity) = panel.0 else {
        return;
    };
    let (Ok(inventory), Some(root)) = (turrets.get(entity), roots.iter().next()) else {
        return;
    };
    if !inventory.is_changed() && !root.is_added() && !panel.is_changed() {
        return;
    }
    let icon_scale = root.layout.weapon_icon_scale();

    for (slot, view) in &slots {
        match slot_of(slot.index) {
            Some(Slot::TurretCell(cell)) => {
                let stack = inventory.slots[cell];
                if let Ok((mut image, _, mut visibility)) = images.get_mut(slot.icon) {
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
                let count = match stack {
                    Some(stack) if stack.count > 1 => stack.count.to_string(),
                    _ => String::new(),
                };
                if let Ok(mut text) = texts.get_mut(slot.count)
                    && text.0 != count
                {
                    text.0 = count;
                }
            }
            Some(Slot::TurretWeapon) => {
                let weapon = inventory.weapon;
                if let Ok((mut image, mut node, mut visibility)) = images.get_mut(slot.icon) {
                    let handle = weapon.kind.image(&assets);
                    if image.image != handle {
                        image.image = handle;
                    }
                    let size = weapon.kind.sprite_size() * icon_scale;
                    node.width = Val::Px(size.x);
                    node.height = Val::Px(size.y);
                    node.min_width = Val::Px(size.x);
                    node.min_height = Val::Px(size.y);
                    visibility.set_if_neq(Visibility::Inherited);
                }
                let Some(view) = view else {
                    continue;
                };
                if let Ok(mut text) = texts.get_mut(view.name) {
                    let name = weapon.kind.name().to_uppercase();
                    if text.0 != name {
                        text.0 = name;
                    }
                }
                if let Ok(mut visibility) = visibilities.get_mut(view.tag) {
                    visibility.set_if_neq(Visibility::Inherited);
                }
            }
            _ => {}
        }
    }
}

/// Az állapotblokk: lőszer, akkumulátor, fegyver és a turret élete. Lövés közben is
/// változik, ezért nyitott panelnél minden frame-ben összeáll, de csak változáskor ír.
pub(super) fn refresh_status(
    panel: Res<TurretPanel>,
    turrets: Query<(&Health, &Battery, &TurretState, &TurretInventory)>,
    mut status: Query<&mut Text, (With<TurretStatusText>, Without<TurretHealthText>)>,
    mut health_text: Query<&mut Text, (With<TurretHealthText>, Without<TurretStatusText>)>,
) {
    let Some(entity) = panel.0 else {
        return;
    };
    let Ok((health, battery, state, inventory)) = turrets.get(entity) else {
        return;
    };
    let rounds = state.ammo;
    let stored = inventory.batteries();
    let mut lines = vec![
        format!("AMMO     {rounds}"),
        format!(
            "BATTERY  {:.0}%{}",
            battery.fraction() * 100.0,
            if stored > 0 {
                format!("  +{stored}")
            } else {
                String::new()
            }
        ),
    ];
    lines.extend(weapon_facts(inventory.weapon));
    let summary = lines.join("\n");
    if let Ok(mut text) = status.single_mut()
        && text.0 != summary
    {
        text.0 = summary;
    }
    let hp = format!("HP {:.0}/{:.0}", health.current, health.max);
    if let Ok(mut text) = health_text.single_mut()
        && text.0 != hp
    {
        text.0 = hp;
    }
}
