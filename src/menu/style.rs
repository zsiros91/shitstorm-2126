use bevy::prelude::*;

use crate::ui_theme::{
    TEXT_ERROR, TEXT_INFO, TEXT_MUTED, TEXT_PRIMARY, TEXT_SUCCESS, style_button,
};

use super::{MenuField, MenuPage, MenuState, MenuText, PageAction};

pub(super) fn sync_menu_pages(state: Res<MenuState>, mut pages: Query<(&MenuPage, &mut Node)>) {
    for (page, mut node) in &mut pages {
        let display = if *page == state.page {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

pub(super) fn sync_menu_text(
    state: Res<MenuState>,
    mut texts: Query<(&MenuText, &mut Text, &mut TextColor)>,
) {
    for (kind, mut text, mut color) in &mut texts {
        let (value, text_color) = match kind {
            MenuText::Field(field) => field_text(&state, *field),
            MenuText::Status(page) => status_text(&state, *page),
            MenuText::LobbyMode => match &state.lobby {
                Some(lobby) => (lobby.mode().to_string(), TEXT_SUCCESS),
                None => (String::new(), TEXT_SUCCESS),
            },
            MenuText::LobbyDetails => match &state.lobby {
                Some(lobby) => (lobby.details(), TEXT_PRIMARY),
                None => (String::new(), TEXT_PRIMARY),
            },
        };

        if text.0 != value {
            text.0 = value;
        }
        if color.0 != text_color {
            color.0 = text_color;
        }
    }
}

pub(super) fn style_menu_buttons(
    state: Res<MenuState>,
    mut buttons: Query<(
        &Interaction,
        &PageAction,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
) {
    for (interaction, page_action, mut background, mut border) in &mut buttons {
        let on_current_page = page_action.page == state.page;
        let selected = on_current_page && page_action.order == state.selection;
        let hovered = on_current_page
            && *interaction == Interaction::Hovered
            && !state.keyboard_active
            && state.focused.is_none();
        let pressed = on_current_page && *interaction == Interaction::Pressed;
        let focused = match page_action.action {
            super::MenuAction::FocusField(field) => state.focused == Some(field),
            _ => false,
        };

        style_button(
            &mut background,
            &mut border,
            selected || hovered,
            pressed,
            focused,
        );
    }
}

fn field_text(state: &MenuState, field: MenuField) -> (String, Color) {
    let value = state.field_value(field);
    if state.focused == Some(field) {
        (format!("{value}_"), TEXT_PRIMARY)
    } else if value.is_empty() {
        (field.placeholder().to_string(), TEXT_MUTED)
    } else {
        (value.to_string(), TEXT_PRIMARY)
    }
}

fn status_text(state: &MenuState, page: MenuPage) -> (String, Color) {
    if page != state.page {
        return (String::new(), TEXT_INFO);
    }
    if state.status.is_empty() {
        (page.default_status().to_string(), TEXT_INFO)
    } else {
        (state.status.clone(), TEXT_ERROR)
    }
}
