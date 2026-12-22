//! Dibujo provisional con colores planos.

use bevy::prelude::*;

use crate::grid::{Grid, GridPos, Tile};
use crate::movement::{world_position, Player, TILE_SIZE};

pub struct RenderPlugin;

impl Plugin for RenderPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(Color::srgb(0.04, 0.04, 0.06)))
            .add_systems(Startup, (spawn_tiles, spawn_player));
    }
}

fn tile_color(tile: Tile) -> Color {
    match tile {
        Tile::SnowPlain => Color::srgb(0.88, 0.91, 0.95),
        Tile::SnowForest => Color::srgb(0.36, 0.52, 0.42),
        Tile::FrozenWater => Color::srgb(0.55, 0.75, 0.90),
        Tile::Obstacle => Color::srgb(0.30, 0.30, 0.34),
    }
}

fn spawn_tiles(mut commands: Commands, grid: Res<Grid>) {
    for y in 0..grid.height {
        for x in 0..grid.width {
            let pos = GridPos { x, y };
            let Some(tile) = grid.tile(pos) else {
                continue;
            };
            // 1 px de separación para que se distingan las casillas.
            commands.spawn((
                Sprite::from_color(tile_color(tile), Vec2::splat(TILE_SIZE - 1.0)),
                Transform::from_translation(world_position(pos).extend(0.0)),
            ));
        }
    }
}

fn spawn_player(mut commands: Commands, grid: Res<Grid>) {
    let start = grid.center();
    commands.spawn((
        Player,
        start,
        Sprite::from_color(Color::srgb(0.85, 0.30, 0.20), Vec2::splat(TILE_SIZE - 4.0)),
        Transform::from_translation(world_position(start).extend(1.0)),
    ));
}
