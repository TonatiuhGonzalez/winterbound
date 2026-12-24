//! Niebla de guerra: el terreno visto queda revelado para siempre.

use bevy::prelude::*;

use crate::clock::{ClockSystems, GameClock};
use crate::grid::{Grid, GridPos};
use crate::movement::Player;

const DAY_RADIUS: i32 = 3;
const NIGHT_RADIUS: i32 = 2;

pub fn reveal_radius(clock: GameClock) -> i32 {
    if clock.is_night() {
        NIGHT_RADIUS
    } else {
        DAY_RADIUS
    }
}

#[derive(Resource, Default)]
pub struct Explored(Vec<bool>);

impl Explored {
    pub fn contains(&self, grid: &Grid, pos: GridPos) -> bool {
        grid.index(pos)
            .is_some_and(|i| self.0.get(i).copied().unwrap_or(false))
    }

    /// Revela un círculo alrededor de `center`.
    fn reveal(&mut self, grid: &Grid, center: GridPos, r: i32) {
        self.0.resize((grid.width * grid.height) as usize, false);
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
            .add_systems(Update, reveal_around_player.after(ClockSystems));
    }
}

pub fn reveal_around_player(
    grid: Res<Grid>,
    clock: Res<GameClock>,
    mut explored: ResMut<Explored>,
    players: Query<Ref<GridPos>, With<Player>>,
) {
    // También al cambiar la hora: el radio depende de ella.
    for pos in players
        .iter()
        .filter(|p| p.is_changed() || clock.is_changed())
    {
        explored.reveal(&grid, *pos, reveal_radius(*clock));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Tile;

    #[test]
    fn night_shortens_the_view() {
        let mut clock = GameClock::default();
        assert_eq!(reveal_radius(clock), 3);
        clock.advance(12 * 60);
        assert_eq!(reveal_radius(clock), 2);
    }

    #[test]
    fn explored_tiles_stay_revealed_after_moving_away() {
        let grid = Grid::filled(30, 30, Tile::PLAIN);
        let mut explored = Explored::default();
        let first = GridPos { x: 5, y: 5 };
        explored.reveal(&grid, first, DAY_RADIUS);
        assert!(explored.contains(&grid, GridPos { x: 8, y: 5 }));
        assert!(!explored.contains(&grid, GridPos { x: 9, y: 5 }));
        assert!(!explored.contains(&grid, GridPos { x: 8, y: 8 }));
        explored.reveal(&grid, GridPos { x: 20, y: 20 }, DAY_RADIUS);
        assert!(explored.contains(&grid, first));
    }
}
