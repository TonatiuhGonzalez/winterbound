//! Niebla de guerra: el terreno visto queda revelado para siempre.

use bevy::prelude::*;

use crate::grid::{Grid, GridPos};
use crate::movement::{MovementSystems, Player};

pub const REVEAL_RADIUS: i32 = 3;

#[derive(Resource, Default)]
pub struct Explored(Vec<bool>);

impl Explored {
    pub fn contains(&self, grid: &Grid, pos: GridPos) -> bool {
        grid.index(pos)
            .is_some_and(|i| self.0.get(i).copied().unwrap_or(false))
    }

    /// Revela un círculo alrededor de `center`.
    fn reveal(&mut self, grid: &Grid, center: GridPos) {
        self.0.resize((grid.width * grid.height) as usize, false);
        let r = REVEAL_RADIUS;
        for dy in -r..=r {
            for dx in -r..=r {
                let pos = GridPos {
                    x: center.x + dx,
                    y: center.y + dy,
                };
                if let Some(i) = grid.index(pos).filter(|_| dx * dx + dy * dy <= r * r) {
                    self.0[i] = true;
                }
            }
        }
    }
}

pub struct FogPlugin;

impl Plugin for FogPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Explored>()
            .add_systems(Update, reveal_around_player.after(MovementSystems));
    }
}

pub fn reveal_around_player(
    grid: Res<Grid>,
    mut explored: ResMut<Explored>,
    players: Query<&GridPos, (With<Player>, Changed<GridPos>)>,
) {
    for pos in &players {
        explored.reveal(&grid, *pos);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Tile;

    #[test]
    fn explored_tiles_stay_revealed_after_moving_away() {
        let grid = Grid::filled(30, 30, Tile::PLAIN);
        let mut explored = Explored::default();
        let first = GridPos { x: 5, y: 5 };
        explored.reveal(&grid, first);
        assert!(explored.contains(&grid, GridPos { x: 8, y: 5 }));
        assert!(!explored.contains(&grid, GridPos { x: 9, y: 5 }));
        assert!(!explored.contains(&grid, GridPos { x: 8, y: 8 }));
        explored.reveal(&grid, GridPos { x: 20, y: 20 });
        assert!(explored.contains(&grid, first));
    }
}
