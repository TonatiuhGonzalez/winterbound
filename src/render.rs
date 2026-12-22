//! Dibujo provisional con colores planos. Solo existen sprites para la zona
//! visible; se reutilizan conforme se mueve el jugador.

use bevy::prelude::*;

use crate::camera::pixel_scale;
use crate::clock::GameClock;
use crate::fog::{reveal_around_player, Explored};
use crate::grid::{Biome, Grid, GridPos, Obstacle, Tile};
use crate::movement::{world_position, Player, TILE_SIZE};
use crate::worldgen::PlayerStart;

/// Casilla de pantalla: su desplazamiento respecto al jugador.
#[derive(Component)]
struct TileView(IVec2);

pub struct RenderPlugin;

impl Plugin for RenderPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(Color::srgb(0.04, 0.04, 0.06)))
            .add_systems(Startup, spawn_player)
            .add_systems(Update, draw_visible_tiles.after(reveal_around_player));
    }
}

fn tile_color(tile: Tile) -> Color {
    match (tile.obstacle, tile.biome) {
        (Some(Obstacle::Tree), _) => Color::srgb(0.13, 0.27, 0.20),
        (Some(Obstacle::Rock), _) => Color::srgb(0.30, 0.30, 0.34),
        (None, Biome::SnowPlain) => Color::srgb(0.88, 0.91, 0.95),
        (None, Biome::SnowForest) => Color::srgb(0.56, 0.70, 0.62),
        (None, Biome::FrozenWater) => Color::srgb(0.55, 0.75, 0.90),
    }
}

fn lit(color: Color, brightness: f32) -> Color {
    let c = color.to_srgba();
    Color::srgb(
        c.red * brightness,
        c.green * brightness,
        c.blue * brightness,
    )
}

fn spawn_player(mut commands: Commands, start: Res<PlayerStart>) {
    let PlayerStart(start) = *start;
    commands.spawn((
        Player,
        start,
        Sprite::from_color(Color::srgb(0.85, 0.30, 0.20), Vec2::splat(TILE_SIZE - 4.0)),
        Transform::from_translation(world_position(start).extend(1.0)),
    ));
}

/// Casillas a dibujar a cada lado del jugador, con margen para el deslizamiento.
fn half_extent(physical_size: UVec2) -> IVec2 {
    let tile_pixels = pixel_scale(physical_size) * TILE_SIZE as u32;
    (physical_size.as_vec2() / (2.0 * tile_pixels as f32))
        .ceil()
        .as_ivec2()
        + IVec2::splat(2)
}

#[allow(clippy::too_many_arguments)] // parámetros de un sistema de Bevy
fn draw_visible_tiles(
    mut commands: Commands,
    mut current: Local<IVec2>,
    windows: Query<&Window>,
    grid: Res<Grid>,
    explored: Res<Explored>,
    clock: Res<GameClock>,
    players: Query<&GridPos, With<Player>>,
    mut views: Query<(
        Entity,
        &TileView,
        &mut Sprite,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let (Ok(window), Ok(player)) = (windows.single(), players.single()) else {
        return;
    };

    // Si cambia el tamaño de la ventana se rehace el conjunto de sprites.
    let half = half_extent(UVec2::new(
        window.physical_width(),
        window.physical_height(),
    ));
    if half != *current {
        *current = half;
        for (entity, ..) in &views {
            commands.entity(entity).despawn();
        }
        for y in -half.y..=half.y {
            for x in -half.x..=half.x {
                commands.spawn((
                    TileView(IVec2::new(x, y)),
                    // 1 px de separación para que se distingan las casillas.
                    Sprite::from_color(Color::NONE, Vec2::splat(TILE_SIZE - 1.0)),
                    Transform::default(),
                    Visibility::Hidden,
                ));
            }
        }
        return;
    }

    for (_, view, mut sprite, mut transform, mut visibility) in &mut views {
        let pos = GridPos {
            x: player.x + view.0.x,
            y: player.y + view.0.y,
        };
        let seen = grid.tile(pos).filter(|_| explored.contains(&grid, pos));
        let wanted = match seen {
            Some(_) => Visibility::Inherited,
            None => Visibility::Hidden,
        };
        visibility.set_if_neq(wanted);
        if let Some(tile) = seen {
            let color = lit(tile_color(tile), clock.brightness());
            if sprite.color != color {
                sprite.color = color;
            }
            let translation = world_position(pos).extend(0.0);
            if transform.translation != translation {
                transform.translation = translation;
            }
        }
    }
}
