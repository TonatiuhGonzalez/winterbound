mod animals;
mod art;
mod camera;
mod camp;
mod clock;
mod crafting;
mod fishing;
mod fog;
mod gathering;
mod grid;
mod hud;
mod i18n;
mod input;
mod inventory;
mod movement;
mod render;
mod save;
mod session;
mod sound;
mod storage;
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
            art::ArtPlugin,
            sound::SoundPlugin,
            session::SessionPlugin,
            crafting::CraftingPlugin,
            fishing::FishingPlugin,
            animals::AnimalsPlugin,
            animals::AnimalViewPlugin,
            camp::CampPlugin,
        ))
        .run();
}
