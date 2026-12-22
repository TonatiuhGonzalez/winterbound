//! Modelo lógico de la cuadrícula. No depende del renderizado.

use bevy::prelude::*;

/// Coordenada de una casilla.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridPos {
    pub x: i32,
    pub y: i32,
}

impl GridPos {
    pub fn step(self, direction: Direction) -> Self {
        let (dx, dy) = match direction {
            Direction::Up => (0, 1),
            Direction::Down => (0, -1),
            Direction::Left => (-1, 0),
            Direction::Right => (1, 0),
        };
        Self {
            x: self.x + dx,
            y: self.y + dy,
        }
    }
}

/// Solo 4 direcciones, sin diagonales.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tile {
    SnowPlain,
    SnowForest,
    FrozenWater,
    /// Marcador de prueba. El catálogo de terreno intransitable es de Fase 2.
    Obstacle,
}

impl Tile {
    pub fn is_walkable(self) -> bool {
        self != Tile::Obstacle
    }
}

#[derive(Resource)]
pub struct Grid {
    pub width: i32,
    pub height: i32,
    tiles: Vec<Tile>,
}

impl Grid {
    /// Mapa fijo de prueba; la generación procedural es de Fase 2.
    pub fn test_map() -> Self {
        let (width, height) = (31, 19);
        let mut tiles = Vec::new();
        for y in 0..height {
            for x in 0..width {
                tiles.push(match (x, y) {
                    (18, 7..=11) | (10..=13, 13) => Tile::Obstacle,
                    (3..=9, 3..=7) => Tile::FrozenWater,
                    (20..=27, 11..=16) => Tile::SnowForest,
                    _ => Tile::SnowPlain,
                });
            }
        }
        Self {
            width,
            height,
            tiles,
        }
    }

    pub fn tile(&self, pos: GridPos) -> Option<Tile> {
        let inside = (0..self.width).contains(&pos.x) && (0..self.height).contains(&pos.y);
        inside.then(|| self.tiles[(pos.y * self.width + pos.x) as usize])
    }

    pub fn is_walkable(&self, pos: GridPos) -> bool {
        self.tile(pos).is_some_and(Tile::is_walkable)
    }

    pub fn center(&self) -> GridPos {
        GridPos {
            x: self.width / 2,
            y: self.height / 2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outside_the_map_is_not_walkable() {
        let grid = Grid::test_map();
        assert!(!grid.is_walkable(GridPos { x: -1, y: 0 }));
        assert!(!grid.is_walkable(GridPos {
            x: 0,
            y: grid.height
        }));
        assert!(grid.is_walkable(GridPos { x: 0, y: 0 }));
    }

    #[test]
    fn obstacles_block_and_frozen_water_does_not() {
        let grid = Grid::test_map();
        assert!(!grid.is_walkable(GridPos { x: 18, y: 9 }));
        assert_eq!(grid.tile(GridPos { x: 5, y: 5 }), Some(Tile::FrozenWater));
        assert!(grid.is_walkable(GridPos { x: 5, y: 5 }));
    }
}
