use bevy::prelude::*;

mod survival;

pub struct ModesPlugin;

impl Plugin for ModesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(survival::SurvivalPlugin);
    }
}
