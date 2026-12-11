//! Rövid visszajelzés ("INVENTORY FULL", utolsó fegyver), cooldownnal, hogy a
//! gombnyomkodás ne spameljen.

use bevy::prelude::*;

use crate::assets::GameAssets;
use crate::inventory::InventoryNotice;
use crate::states::GameState;
use crate::ui_theme::ui_font;

const SHOW_SECONDS: f32 = 1.4;
/// Két üzenet kezdete között legalább ennyi idő telik el.
const COOLDOWN_SECONDS: f32 = 2.0;

#[derive(Resource, Default)]
pub(super) struct Toast {
    remaining: f32,
    cooldown: f32,
}

impl Toast {
    /// Megjelenítse-e az üzenetet; ha igen, elindítja az időzítőket.
    pub(super) fn trigger(&mut self) -> bool {
        if self.cooldown > 0.0 {
            return false;
        }
        self.remaining = SHOW_SECONDS;
        self.cooldown = COOLDOWN_SECONDS;
        true
    }

    pub(super) fn tick(&mut self, dt: f32) {
        self.remaining = (self.remaining - dt).max(0.0);
        self.cooldown = (self.cooldown - dt).max(0.0);
    }

    pub(super) fn visible(&self) -> bool {
        self.remaining > 0.0
    }
}

#[derive(Component)]
struct ToastRoot;

#[derive(Component)]
struct ToastText;

pub(super) struct NoticePlugin;

impl Plugin for NoticePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Toast>()
            .add_systems(OnEnter(GameState::Playing), spawn_toast)
            .add_systems(Update, show_toast.run_if(in_state(GameState::Playing)));
    }
}

fn spawn_toast(mut commands: Commands, assets: Res<GameAssets>, mut toast: ResMut<Toast>) {
    *toast = Toast::default();
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(150.0),
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Visibility::Hidden,
            ToastRoot,
            DespawnOnExit(GameState::Playing),
        ))
        .with_child((
            Text::new(InventoryNotice::Full.text()),
            ui_font(&assets, 18.0, true),
            TextColor(Color::srgb(0.95, 0.45, 0.35)),
            TextShadow {
                offset: Vec2::new(1.0, 1.0),
                color: Color::srgba(0.0, 0.0, 0.0, 0.9),
            },
            ToastText,
        ));
}

fn show_toast(
    time: Res<Time>,
    mut notices: MessageReader<InventoryNotice>,
    mut toast: ResMut<Toast>,
    mut root: Single<&mut Visibility, With<ToastRoot>>,
    mut text: Single<&mut Text, With<ToastText>>,
) {
    toast.tick(time.delta_secs());
    // Minden beérkezett értesítést el kell fogyasztani, a cooldown dönt a megjelenítésről.
    for notice in notices.read() {
        if toast.trigger() && text.0 != notice.text() {
            text.0 = notice.text().to_string();
        }
    }
    root.set_if_neq(if toast.visible() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
}
