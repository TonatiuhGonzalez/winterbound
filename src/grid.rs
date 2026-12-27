//! Modelo lógico de la cuadrícula. No depende del renderizado.

use std::collections::BTreeSet;

use bevy::prelude::*;

/// Coordenada de una casilla.
#[derive(
    Component, Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Biome {
    SnowPlain,
    SnowForest,
    FrozenWater,
}

/// Algo que ocupa la casilla; todo bloquea el paso salvo la choza.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Obstacle {
    Tree,
    Rock,
    Bush,
    Campfire,
    /// La choza se puede pisar.
    Shelter,
    /// Alguien perdido, a la espera de unirse.
    Person,
    EnemyHut,
    EnemyStore,
    Chest,
    /// Agujero en el agua helada.
    IceHole,
    /// El jugador la cruza; animales y enemigos no.
    Fence,
    WatchPost,
    Trap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    pub biome: Biome,
    pub obstacle: Option<Obstacle>,
}

impl Tile {
    pub const PLAIN: Tile = Tile {
        biome: Biome::SnowPlain,
        obstacle: None,
    };

    pub fn is_walkable(self) -> bool {
        matches!(
            self.obstacle,
            None | Some(Obstacle::Shelter | Obstacle::Fence)
        )
    }
}

#[derive(Resource)]
pub struct Grid {
    pub width: i32,
    pub height: i32,
    tiles: Vec<Tile>,
    /// Casillas modificadas desde que se generó el mapa.
    changed: BTreeSet<usize>,
}

impl Grid {
    pub fn filled(width: i32, height: i32, tile: Tile) -> Self {
        Self {
            width,
            height,
            tiles: vec![tile; (width * height) as usize],
            changed: BTreeSet::new(),
        }
    }

    /// Índice de la casilla, o `None` fuera del mapa.
    pub fn index(&self, pos: GridPos) -> Option<usize> {
        let inside = (0..self.width).contains(&pos.x) && (0..self.height).contains(&pos.y);
        inside.then(|| (pos.y * self.width + pos.x) as usize)
    }

    pub fn tile(&self, pos: GridPos) -> Option<Tile> {
        self.index(pos).map(|i| self.tiles[i])
    }

    pub fn set(&mut self, pos: GridPos, tile: Tile) {
        if let Some(i) = self.index(pos) {
            self.tiles[i] = tile;
            self.changed.insert(i);
        }
    }

    /// Da el mapa actual por recién generado.
    pub fn mark_pristine(&mut self) {
        self.changed.clear();
    }

    /// Lo que ocupa cada casilla modificada.
    pub fn changes(&self) -> Vec<(GridPos, Option<Obstacle>)> {
        self.changed
            .iter()
            .map(|&i| {
                let pos = GridPos {
                    x: i as i32 % self.width,
                    y: i as i32 / self.width,
                };
                (pos, self.tiles[i].obstacle)
            })
            .collect()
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
        let grid = Grid::filled(4, 3, Tile::PLAIN);
        assert!(!grid.is_walkable(GridPos { x: -1, y: 0 }));
        assert!(!grid.is_walkable(GridPos { x: 0, y: 3 }));
        assert!(grid.is_walkable(GridPos { x: 3, y: 2 }));
    }
}
