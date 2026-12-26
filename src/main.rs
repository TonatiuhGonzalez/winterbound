mod animals;
mod camera;
mod camp;
mod clock;
mod crafting;
mod fog;
mod gathering;
mod grid;
mod hud;
mod input;
mod inventory;
mod movement;
mod render;
mod restart;
mod survival;
mod worldgen;

use bevy::prelude::*;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Winterbound".into(),
                // En Web, un canvas estirado por CSS rompería la escala entera.
                fit_canvas_to_parent: true,
                ..default()
            }),
            ..default()
        }))
        .add_plugins((
            worldgen::WorldPlugin,
            fog::FogPlugin,
            clock::ClockPlugin,
            hud::HudPlugin,
            input::InputPlugin,
            inventory::InventoryPlugin,
            gathering::GatheringPlugin,
            movement::MovementPlugin,
            render::RenderPlugin,
            camera::CameraPlugin,
        ))
        // Las tuplas de plugins admiten un máximo de 15.
        .add_plugins((
            survival::SurvivalPlugin,
            restart::RestartPlugin,
            crafting::CraftingPlugin,
            animals::AnimalsPlugin,
            animals::AnimalViewPlugin,
            camp::CampPlugin,
        ))
        .run();
}
