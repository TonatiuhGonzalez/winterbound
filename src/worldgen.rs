//! Generación procedural del mapa a partir de una semilla.

use bevy::prelude::*;

use crate::animals::Animals;
use crate::camp::Camp;
use crate::grid::{Biome, Grid, GridPos, Obstacle, Tile};

pub const MAP_SIZE: i32 = 600;

/// Reparto aproximado de biomas (porcentaje del mapa).
const LAKE_SHARE: f32 = 0.10;
const FOREST_SHARE: f32 = 0.30;

// Valores provisionales: las densidades aún no están definidas.
const TREE_DENSITY: f32 = 0.25;
const ROCK_DENSITY: f32 = 0.02;
const BUSH_DENSITY: f32 = 0.04;

/// Tamaño de las manchas de bioma, en casillas (provisional).
const PATCH_SIZE: f32 = 40.0;

/// Casillas alcanzables que debe tener el punto de partida para no quedar encerrado.
const MIN_REACHABLE: usize = 1000;

#[derive(Resource)]
pub struct PlayerStart(pub GridPos);

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, create_world);
    }
}

/// Hasta que se elige una partida solo hay un mapa vacío tras el menú.
fn create_world(mut commands: Commands) {
    commands.insert_resource(PlayerStart(GridPos { x: 0, y: 0 }));
    commands.insert_resource(Grid::filled(1, 1, Tile::PLAIN));
}

/// Semilla para una partida nueva.
pub fn new_seed() -> u64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64)
}

/// Mapa de la semilla, su punto de partida y sus habitantes.
pub fn world(seed: u64) -> (Grid, GridPos, Animals, Camp) {
    info!("Semilla del mundo: {seed}");
    let mut grid = generate(seed, MAP_SIZE, MAP_SIZE);
    let start = find_start(&grid);
    let mut animals = Animals::spawn(&grid, seed);
    let camp = Camp::populate(&mut grid, &mut animals, start, seed);
    animals.add_bears(&grid, seed);
    grid.mark_pristine();
    (grid, start, animals, camp)
}

pub fn generate(seed: u64, width: i32, height: i32) -> Grid {
    let positions = || (0..height).flat_map(move |y| (0..width).map(move |x| GridPos { x, y }));

    // Los umbrales salen de ordenar el ruido: así se cumple el reparto pedido.
    let lake_noise: Vec<f32> = positions().map(|p| fractal(seed ^ 1, p)).collect();
    let forest_noise: Vec<f32> = positions().map(|p| fractal(seed ^ 2, p)).collect();
    let lake_limit = quantile(lake_noise.iter().copied(), LAKE_SHARE);
    let dry_forest = lake_noise
        .iter()
        .zip(&forest_noise)
        .filter(|(lake, _)| **lake >= lake_limit)
        .map(|(_, forest)| *forest);
    let forest_limit = quantile(dry_forest, FOREST_SHARE / (1.0 - LAKE_SHARE));

    let mut grid = Grid::filled(width, height, Tile::PLAIN);
    for (i, pos) in positions().enumerate() {
        let biome = if lake_noise[i] < lake_limit {
            Biome::FrozenWater
        } else if forest_noise[i] < forest_limit {
            Biome::SnowForest
        } else {
            Biome::SnowPlain
        };
        let obstacle = if biome == Biome::FrozenWater {
            None
        } else if random(seed ^ 3, pos.x, pos.y) < ROCK_DENSITY {
            Some(Obstacle::Rock)
        } else if biome == Biome::SnowForest && random(seed ^ 4, pos.x, pos.y) < TREE_DENSITY {
            Some(Obstacle::Tree)
        } else if biome == Biome::SnowForest && random(seed ^ 5, pos.x, pos.y) < BUSH_DENSITY {
            Some(Obstacle::Bush)
        } else {
            None
        };
        grid.set(pos, Tile { biome, obstacle });
    }
    grid
}

/// Valor que deja por debajo la fracción `share` de los datos.
fn quantile(values: impl Iterator<Item = f32>, share: f32) -> f32 {
    let mut sorted: Vec<f32> = values.collect();
    if sorted.is_empty() {
        return 0.0;
    }
    let index = ((sorted.len() as f32 * share) as usize).min(sorted.len() - 1);
    *sorted.select_nth_unstable_by(index, f32::total_cmp).1
}

/// Número pseudoaleatorio en [0, 1) fijo para cada semilla y coordenada.
pub fn random(seed: u64, x: i32, y: i32) -> f32 {
    let mut z = seed
        .wrapping_add((x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add((y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

fn value_noise(seed: u64, x: f32, y: f32) -> f32 {
    let (x0, y0) = (x.floor() as i32, y.floor() as i32);
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (tx, ty) = (smooth(x - x.floor()), smooth(y - y.floor()));
    let bottom = random(seed, x0, y0).lerp(random(seed, x0 + 1, y0), tx);
    let top = random(seed, x0, y0 + 1).lerp(random(seed, x0 + 1, y0 + 1), tx);
    bottom.lerp(top, ty)
}

/// Dos octavas: manchas grandes con bordes irregulares.
fn fractal(seed: u64, pos: GridPos) -> f32 {
    let (x, y) = (pos.x as f32 / PATCH_SIZE, pos.y as f32 / PATCH_SIZE);
    value_noise(seed, x, y) * 0.7 + value_noise(seed.wrapping_add(17), x * 3.0, y * 3.0) * 0.3
}

/// Casilla libre más cercana al centro desde la que se puede explorar.
fn find_start(grid: &Grid) -> GridPos {
    let center = grid.center();
    (0..grid.width.max(grid.height))
        .flat_map(|radius| {
            (-radius..=radius).flat_map(move |d| {
                [(d, -radius), (d, radius), (-radius, d), (radius, d)].map(|(dx, dy)| GridPos {
                    x: center.x + dx,
                    y: center.y + dy,
                })
            })
        })
        .find(|&pos| grid.is_walkable(pos) && reachable(grid, pos, MIN_REACHABLE) >= MIN_REACHABLE)
        .unwrap_or(center)
}

/// Cuenta casillas alcanzables desde `start`, hasta `limit`.
fn reachable(grid: &Grid, start: GridPos, limit: usize) -> usize {
    use crate::grid::Direction::{Down, Left, Right, Up};

    let mut seen = bevy::platform::collections::HashSet::new();
    let mut pending = vec![start];
    seen.insert((start.x, start.y));
    while let Some(pos) = pending.pop() {
        for next in [Up, Down, Left, Right].map(|d| pos.step(d)) {
            if seen.len() >= limit {
                return seen.len();
            }
            if grid.is_walkable(next) && seen.insert((next.x, next.y)) {
                pending.push(next);
            }
        }
    }
    seen.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiles(grid: &Grid) -> Vec<Tile> {
        (0..grid.height)
            .flat_map(|y| (0..grid.width).map(move |x| GridPos { x, y }))
            .map(|pos| grid.tile(pos).unwrap())
            .collect()
    }

    #[test]
    fn same_seed_gives_same_map() {
        assert_eq!(tiles(&generate(7, 80, 80)), tiles(&generate(7, 80, 80)));
        assert_ne!(tiles(&generate(7, 80, 80)), tiles(&generate(8, 80, 80)));
    }

    #[test]
    fn biome_shares_and_obstacles_follow_the_rules() {
        let all = tiles(&generate(42, MAP_SIZE, MAP_SIZE));
        let share =
            |biome| all.iter().filter(|t| t.biome == biome).count() as f32 / all.len() as f32;
        assert!((share(Biome::FrozenWater) - 0.10).abs() < 0.01);
        assert!((share(Biome::SnowForest) - 0.30).abs() < 0.01);
        assert!((share(Biome::SnowPlain) - 0.60).abs() < 0.01);
        assert!(all.iter().all(|t| match t.obstacle {
            Some(Obstacle::Tree | Obstacle::Bush) => t.biome == Biome::SnowForest,
            Some(Obstacle::Rock) => t.biome != Biome::FrozenWater,
            None => true,
            Some(_) => false,
        }));
    }

    #[test]
    fn start_is_not_enclosed() {
        for seed in 0..5 {
            let grid = generate(seed, MAP_SIZE, MAP_SIZE);
            let start = find_start(&grid);
            assert!(grid.is_walkable(start));
            assert!(reachable(&grid, start, MIN_REACHABLE) >= MIN_REACHABLE);
        }
    }
}
