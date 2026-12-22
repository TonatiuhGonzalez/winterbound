mod camera;
mod grid;
mod input;
mod movement;
mod render;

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
            input::InputPlugin,
            movement::MovementPlugin,
            render::RenderPlugin,
            camera::CameraPlugin,
        ))
        .run();
}
