use bevy::prelude::*;
use bevy::sprite::{BorderRect, TextureSlicer};

use crate::assets::GameAssets;

pub(crate) const MENU_BACKDROP: Color = Color::srgba(0.012, 0.016, 0.02, 0.98);
pub(crate) const PANEL_BORDER: Color = Color::srgba(0.84, 0.69, 0.36, 0.7);
pub(crate) const PANEL_BACKGROUND: Color = Color::srgba(0.02, 0.03, 0.03, 0.55);
pub(crate) const DIVIDER: Color = Color::srgba(0.84, 0.69, 0.36, 0.45);

pub(crate) const TEXT_TITLE: Color = Color::srgb(0.95, 0.72, 0.28);
pub(crate) const TEXT_PRIMARY: Color = Color::srgb(0.9, 0.87, 0.77);
pub(crate) const TEXT_MUTED: Color = Color::srgb(0.6, 0.7, 0.7);
pub(crate) const TEXT_SECTION: Color = Color::srgb(0.75, 0.78, 0.72);
pub(crate) const TEXT_INFO: Color = Color::srgb(0.58, 0.78, 0.82);
pub(crate) const TEXT_ERROR: Color = Color::srgb(0.9, 0.62, 0.42);
pub(crate) const TEXT_SUCCESS: Color = Color::srgb(0.75, 0.86, 0.68);

pub(crate) const BUTTON_BACKGROUND: Color = Color::srgba(0.02, 0.03, 0.03, 0.78);
pub(crate) const BUTTON_BORDER: Color = Color::srgba(0.55, 0.58, 0.52, 0.65);

const BUTTON_BACKGROUND_ACTIVE: Color = Color::srgba(0.2, 0.17, 0.08, 0.9);
const BUTTON_BACKGROUND_PRESSED: Color = Color::srgba(0.35, 0.25, 0.08, 0.9);
const BUTTON_BORDER_ACTIVE: Color = Color::srgba(1.0, 0.82, 0.35, 0.95);
const FIELD_BACKGROUND_FOCUSED: Color = Color::srgba(0.06, 0.13, 0.16, 0.92);
const FIELD_BORDER_FOCUSED: Color = Color::srgba(0.45, 0.82, 1.0, 0.95);

pub(crate) fn ui_font(assets: &GameAssets, size: f32, bold: bool) -> TextFont {
    TextFont::from_font_size(size).with_font(if bold {
        assets.font_bold.clone()
    } else {
        assets.font.clone()
    })
}

pub(crate) fn framed_image(image: Handle<Image>, border: f32) -> ImageNode {
    ImageNode {
        image,
        image_mode: NodeImageMode::Sliced(TextureSlicer {
            border: BorderRect::all(border),
            ..default()
        }),
        ..default()
    }
}

pub(crate) fn style_button(
    background: &mut BackgroundColor,
    border: &mut BorderColor,
    highlighted: bool,
    pressed: bool,
    focused: bool,
) {
    let background_color = if pressed {
        BUTTON_BACKGROUND_PRESSED
    } else if focused {
        FIELD_BACKGROUND_FOCUSED
    } else if highlighted {
        BUTTON_BACKGROUND_ACTIVE
    } else {
        BUTTON_BACKGROUND
    };
    let border_color = if focused {
        FIELD_BORDER_FOCUSED
    } else if highlighted || pressed {
        BUTTON_BORDER_ACTIVE
    } else {
        BUTTON_BORDER
    };

    if background.0 != background_color {
        background.0 = background_color;
    }
    if border.top != border_color
        || border.right != border_color
        || border.bottom != border_color
        || border.left != border_color
    {
        *border = BorderColor::all(border_color);
    }
}
