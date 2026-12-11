use bevy::prelude::*;
use bevy::sprite::{BorderRect, TextureSlicer};

use crate::assets::GameAssets;
use crate::states::GameState;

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

/// A világ egy pontja alatt lebegő feliratok (turret, tárgyfelvétel) közös kinézete.
pub(crate) const WORLD_PROMPT_WIDTH: f32 = 320.0;

/// A prompt konténere: a középre igazított, kezdetben rejtett sáv.
pub(crate) fn world_prompt_root() -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            width: Val::Px(WORLD_PROMPT_WIDTH),
            justify_content: JustifyContent::Center,
            ..default()
        },
        Visibility::Hidden,
        DespawnOnExit(GameState::Playing),
    )
}

/// A prompt szövege: ugyanaz a betűtípus, szín és árnyék mindenhol.
pub(crate) fn world_prompt_text(assets: &GameAssets) -> impl Bundle {
    (
        Text::new(""),
        ui_font(assets, 12.0, false),
        TextColor(Color::srgb(0.88, 0.88, 0.88)),
        TextShadow {
            offset: Vec2::new(1.0, 1.0),
            color: Color::srgba(0.0, 0.0, 0.0, 0.9),
        },
        TextLayout::justify(Justify::Center),
    )
}

/// A képernyő-pont alá teszi a promptot a szöveggel, vagy elrejti, ha nincs cél.
pub(crate) fn place_world_prompt(
    node: &mut Node,
    visibility: &mut Visibility,
    text: &mut Text,
    target: Option<(Vec2, String)>,
) {
    match target {
        Some((screen, label)) => {
            let left = Val::Px(screen.x - WORLD_PROMPT_WIDTH * 0.5);
            let top = Val::Px(screen.y);
            if node.left != left {
                node.left = left;
            }
            if node.top != top {
                node.top = top;
            }
            if text.0 != label {
                text.0 = label;
            }
            if *visibility != Visibility::Inherited {
                *visibility = Visibility::Inherited;
            }
        }
        None => {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
            }
        }
    }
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
