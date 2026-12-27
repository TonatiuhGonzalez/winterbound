//! Dibujo provisional con colores planos. Solo existen sprites para la zona
//! visible; se reutilizan conforme se mueve el jugador.

use bevy::prelude::*;

use crate::art::Art;
use crate::camera::pixel_scale;
use crate::camp::Camp;
use crate::clock::GameClock;
use crate::crafting::Fires;
use crate::fog::{reveal_around_player, Explored};
use crate::gathering::{Damage, GatheringSystems};
use crate::grid::{Biome, Direction, Grid, GridPos, Obstacle, Tile};
use crate::movement::{world_position, Facing, MovementSystems, Player, TILE_SIZE};
use crate::worldgen::PlayerStart;

/// Casilla de pantalla: su desplazamiento respecto al jugador.
#[derive(Component)]
struct TileView(IVec2);

/// Imagen de lo que ocupa una casilla, sobre el terreno.
#[derive(Component)]
struct ObstacleView;

/// Fogata apagada.
const UNLIT_FIRE: Color = Color::srgb(0.22, 0.17, 0.15);

fn obstacle_name(obstacle: Obstacle) -> &'static str {
    match obstacle {
        Obstacle::Tree => "tree",
        Obstacle::Rock => "rock",
        Obstacle::Bush => "bush",
        Obstacle::Campfire => "campfire",
        Obstacle::Shelter => "shelter",
        Obstacle::Person => "person",
        Obstacle::EnemyHut => "enemy_hut",
        Obstacle::EnemyStore => "enemy_store",
        Obstacle::Chest => "chest",
        Obstacle::IceHole => "ice_hole",
        Obstacle::Fence => "fence",
        Obstacle::WatchPost => "watch_post",
        Obstacle::Trap => "trap",
    }
}

fn biome_name(biome: Biome) -> &'static str {
    match biome {
        Biome::SnowPlain => "snow_plain",
        Biome::SnowForest => "snow_forest",
        Biome::FrozenWater => "frozen_water",
    }
}

pub struct RenderPlugin;

impl Plugin for RenderPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(Color::srgb(0.04, 0.04, 0.06)))
            .add_systems(Startup, (spawn_player, spawn_health_bars))
            .add_systems(
                Update,
                (
                    draw_visible_tiles.after(reveal_around_player),
                    point_facing_mark.after(MovementSystems),
                    draw_health_bars.after(GatheringSystems),
                ),
            );
    }
}

fn tile_color(tile: Tile) -> Color {
    match (tile.obstacle, tile.biome) {
        (Some(Obstacle::Tree), _) => Color::srgb(0.13, 0.27, 0.20),
        (Some(Obstacle::Rock), _) => Color::srgb(0.30, 0.30, 0.34),
        (Some(Obstacle::Bush), _) => Color::srgb(0.55, 0.22, 0.45),
        (Some(Obstacle::Campfire), _) => Color::srgb(1.0, 0.55, 0.05),
        (Some(Obstacle::Chest), _) => Color::srgb(0.75, 0.60, 0.35),
        (Some(Obstacle::IceHole), _) => Color::srgb(0.08, 0.20, 0.42),
        (Some(Obstacle::Fence), _) => Color::srgb(0.62, 0.45, 0.25),
        (Some(Obstacle::WatchPost), _) => Color::srgb(0.20, 0.55, 0.55),
        (Some(Obstacle::Trap), _) => Color::srgb(0.50, 0.50, 0.20),
        (Some(Obstacle::Shelter), _) => Color::srgb(0.45, 0.30, 0.18),
        (Some(Obstacle::Person), _) => Color::srgb(0.15, 0.45, 0.90),
        (Some(Obstacle::EnemyHut), _) => Color::srgb(0.32, 0.08, 0.08),
        (Some(Obstacle::EnemyStore), _) => Color::srgb(0.70, 0.55, 0.05),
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

fn spawn_player(mut commands: Commands, start: Res<PlayerStart>, art: Res<Art>) {
    let PlayerStart(start) = *start;
    let sprite = match art.get("player") {
        Some(image) => Sprite {
            image,
            custom_size: Some(Vec2::splat(TILE_SIZE)),
            ..default()
        },
        None => Sprite::from_color(Color::srgb(0.85, 0.30, 0.20), Vec2::splat(TILE_SIZE - 4.0)),
    };
    commands.spawn((
        Player,
        Facing(Direction::Down),
        start,
        sprite,
        Transform::from_translation(world_position(start).extend(1.0)),
        children![(
            FacingMark,
            Sprite::from_color(Color::srgb(0.15, 0.05, 0.05), Vec2::splat(4.0)),
            Transform::default(),
        )],
    ));
}

/// Marca sobre el jugador que señala hacia dónde mira.
#[derive(Component)]
struct FacingMark;

fn point_facing_mark(
    players: Query<&Facing, With<Player>>,
    mut marks: Query<&mut Transform, With<FacingMark>>,
) {
    let (Ok(facing), Ok(mut mark)) = (players.single(), marks.single_mut()) else {
        return;
    };
    let offset = match facing.0 {
        Direction::Up => Vec2::Y,
        Direction::Down => Vec2::NEG_Y,
        Direction::Left => Vec2::NEG_X,
        Direction::Right => Vec2::X,
    };
    mark.translation = (offset * 4.0).extend(0.1);
}

const BAR_WIDTH: f32 = TILE_SIZE - 4.0;

/// Barra de vida del recurso contiguo en esa dirección.
#[derive(Component)]
struct HealthBar(Direction);

#[derive(Component)]
struct HealthFill;

fn spawn_health_bars(mut commands: Commands) {
    for direction in [
        Direction::Up,
        Direction::Down,
        Direction::Left,
        Direction::Right,
    ] {
        commands.spawn((
            HealthBar(direction),
            Sprite::from_color(
                Color::srgb(0.05, 0.05, 0.05),
                Vec2::new(BAR_WIDTH + 2.0, 4.0),
            ),
            Transform::default(),
            Visibility::Hidden,
            children![(
                HealthFill,
                Sprite::from_color(Color::srgb(0.95, 0.75, 0.15), Vec2::new(BAR_WIDTH, 2.0)),
                Transform::default(),
            )],
        ));
    }
}

/// Solo se ven las barras de recursos ya golpeados junto al jugador.
fn draw_health_bars(
    grid: Res<Grid>,
    damage: Res<Damage>,
    players: Query<&GridPos, With<Player>>,
    mut bars: Query<(&HealthBar, &Children, &mut Transform, &mut Visibility), Without<HealthFill>>,
    mut fills: Query<(&mut Sprite, &mut Transform), With<HealthFill>>,
) {
    let Ok(player) = players.single() else {
        return;
    };
    for (bar, children, mut transform, mut visibility) in &mut bars {
        let pos = player.step(bar.0);
        let Some(health) = damage.health(&grid, pos) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        // En la parte alta de la casilla, por encima del jugador en z.
        let top = Vec2::Y * (TILE_SIZE / 2.0 - 3.0);
        transform.translation = (world_position(pos) + top).extend(2.0);
        for &child in children {
            if let Ok((mut sprite, mut fill)) = fills.get_mut(child) {
                let width = BAR_WIDTH * health;
                sprite.custom_size = Some(Vec2::new(width, 2.0));
                // La barra se vacía de derecha a izquierda.
                fill.translation = Vec3::new((width - BAR_WIDTH) / 2.0, 0.0, 0.1);
            }
        }
    }
}

/// Casillas a dibujar a cada lado del jugador, con margen para el deslizamiento.
fn half_extent(physical_size: UVec2) -> IVec2 {
    let tile_pixels = pixel_scale(physical_size) * TILE_SIZE as u32;
    (physical_size.as_vec2() / (2.0 * tile_pixels as f32))
        .ceil()
        .as_ivec2()
        + IVec2::splat(2)
}

// Los parámetros y consultas de un sistema de Bevy son así de largos.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw_visible_tiles(
    mut commands: Commands,
    mut current: Local<IVec2>,
    windows: Query<&Window>,
    grid: Res<Grid>,
    explored: Res<Explored>,
    clock: Res<GameClock>,
    fires: Res<Fires>,
    camp: Res<Camp>,
    art: Res<Art>,
    players: Query<&GridPos, With<Player>>,
    mut views: Query<(
        Entity,
        &TileView,
        &mut Sprite,
        &mut Transform,
        &mut Visibility,
        &Children,
    )>,
    mut obstacles: Query<(&mut Sprite, &mut Visibility), (With<ObstacleView>, Without<TileView>)>,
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
                    Sprite::from_color(Color::NONE, Vec2::splat(TILE_SIZE - 1.0)),
                    Transform::default(),
                    Visibility::Hidden,
                    children![(
                        ObstacleView,
                        Sprite::default(),
                        Transform::from_xyz(0.0, 0.0, 0.1),
                        Visibility::Hidden,
                    )],
                ));
            }
        }
        return;
    }

    for (_, view, mut sprite, mut transform, mut visibility, children) in &mut views {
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
            // Lo que calienta una fogata también queda iluminado.
            let brightness = if fires.warms(pos, clock.minutes()) {
                1.0
            } else {
                clock.brightness()
            };
            let unlit =
                tile.obstacle == Some(Obstacle::Campfire) && !fires.lit(pos, clock.minutes());
            let full = tile.obstacle == Some(Obstacle::Trap) && camp.trap_full(pos);
            let picture = tile.obstacle.and_then(|o| {
                art.get(if unlit {
                    "campfire_off"
                } else if full {
                    "trap_full"
                } else {
                    obstacle_name(o)
                })
            });
            let ground = art.get(biome_name(tile.biome));
            // Con imagen del obstáculo, debajo se ve solo el terreno.
            let flat = tile_color(Tile {
                obstacle: tile.obstacle.filter(|_| picture.is_none()),
                ..tile
            });
            let flat = if unlit && picture.is_none() {
                UNLIT_FIRE
            } else if full && picture.is_none() {
                Color::srgb(0.85, 0.80, 0.15)
            } else {
                flat
            };
            let covers = tile.obstacle.is_some() && picture.is_none();
            let (image, color, size) = match ground.filter(|_| !covers) {
                Some(image) => (image, Color::WHITE, TILE_SIZE),
                // 1 px de separación para que se distingan las casillas.
                None => (Handle::default(), flat, TILE_SIZE - 1.0),
            };
            let color = lit(color, brightness);
            if sprite.color != color || sprite.image != image {
                sprite.color = color;
                sprite.image = image;
                sprite.custom_size = Some(Vec2::splat(size));
            }
            for &child in children {
                let Ok((mut over, mut shown)) = obstacles.get_mut(child) else {
                    continue;
                };
                let Some(picture) = picture.clone() else {
                    shown.set_if_neq(Visibility::Hidden);
                    continue;
                };
                shown.set_if_neq(Visibility::Inherited);
                let color = lit(Color::WHITE, brightness);
                if over.color != color || over.image != picture {
                    over.color = color;
                    over.image = picture;
                    over.custom_size = Some(Vec2::splat(TILE_SIZE));
                }
            }
            let translation = world_position(pos).extend(0.0);
            if transform.translation != translation {
                transform.translation = translation;
            }
        }
    }
}
