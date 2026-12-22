//! Cámara centrada en el jugador con escala entera de píxeles.

use bevy::prelude::*;

use crate::movement::{MovementSystems, Player, TILE_SIZE};

/// Viewport de referencia: ~15x9 casillas.
const REFERENCE_TILES: UVec2 = UVec2::new(15, 9);

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_camera).add_systems(
            Update,
            (follow_player, apply_integer_scale).after(MovementSystems),
        );
    }
}

fn spawn_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}

/// Mayor escala entera en la que caben las casillas de referencia.
pub fn pixel_scale(physical_size: UVec2) -> u32 {
    let base = REFERENCE_TILES * TILE_SIZE as u32;
    (physical_size / base).min_element().max(1)
}

fn apply_integer_scale(
    windows: Query<&Window>,
    mut cameras: Query<&mut Projection, With<Camera2d>>,
) {
    let (Ok(window), Ok(mut projection)) = (windows.single(), cameras.single_mut()) else {
        return;
    };
    let size = UVec2::new(window.physical_width(), window.physical_height());
    // La proyección trabaja en píxeles lógicos; se compensa el DPI.
    let scale = window.scale_factor() / pixel_scale(size) as f32;
    if let Projection::Orthographic(orthographic) = projection.as_mut() {
        orthographic.scale = scale;
    }
}

fn follow_player(
    players: Query<&Transform, (With<Player>, Without<Camera2d>)>,
    mut cameras: Query<&mut Transform, With<Camera2d>>,
) {
    let (Ok(player), Ok(mut camera)) = (players.single(), cameras.single_mut()) else {
        return;
    };
    camera.translation.x = player.translation.x;
    camera.translation.y = player.translation.y;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_is_the_largest_integer_that_fits() {
        assert_eq!(pixel_scale(UVec2::new(1280, 720)), 5);
        assert_eq!(pixel_scale(UVec2::new(1920, 1080)), 7);
        assert_eq!(pixel_scale(UVec2::new(100, 100)), 1);
    }
}
