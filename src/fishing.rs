//! Agujeros en el hielo y pesca.

use bevy::prelude::*;

use crate::animals::{Animals, AnimalsSystems};
use crate::clock::{ClockSystems, GameClock, TimeSpent};
use crate::gathering::{Feedback, GatheringSystems};
use crate::grid::{Biome, Grid, GridPos, Obstacle, Tile};
use crate::i18n::tr;
use crate::input::{GatherAction, MenuAction};
use crate::inventory::{Inventory, InventoryOpen, Item};
use crate::movement::{Facing, MovementSystems, Player};
use crate::sound::Sfx;
use crate::survival::{Mode, SurvivalSystems};
use crate::worldgen::random;

/// Golpes de pico para abrir el hielo.
const HITS: u32 = 2;
/// Cada golpe y cada intento de pesca.
const ACTION_MINUTES: u32 = 5;
const REFREEZE_MINUTES: u32 = 24 * 60;
const CATCH_CHANCE: f32 = 0.25;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Hole {
    pos: GridPos,
    hits: u32,
    /// Cuándo se vuelve a congelar, una vez abierto.
    until: u32,
}

/// Hielo agrietado o abierto.
#[derive(Resource, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct Holes(Vec<Hole>);

impl Holes {
    /// Un golpe de pico; `true` si con él se abre.
    fn hit(&mut self, pos: GridPos, now: u32) -> bool {
        let i = self.0.iter().position(|h| h.pos == pos).unwrap_or_else(|| {
            self.0.push(Hole {
                pos,
                hits: 0,
                until: 0,
            });
            self.0.len() - 1
        });
        let hole = &mut self.0[i];
        hole.hits += 1;
        let open = hole.hits >= HITS;
        if open {
            hole.until = now + ACTION_MINUTES + REFREEZE_MINUTES;
        }
        open
    }
}

/// Qué pasó en el último intento, para mostrarlo en la ventana de pesca.
#[derive(Resource, Default)]
pub struct Angling {
    hole: Option<GridPos>,
    pub result: String,
}

fn bites(pos: GridPos, minute: u32) -> bool {
    random(u64::from(minute) ^ 0xF15D, pos.x, pos.y) < CATCH_CHANCE
}

pub struct FishingPlugin;

impl Plugin for FishingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Holes>()
            .init_resource::<Angling>()
            .init_resource::<Mode>()
            .init_resource::<Animals>()
            .init_resource::<GameClock>()
            .add_message::<TimeSpent>()
            .add_message::<Feedback>()
            .add_message::<Sfx>()
            .add_systems(
                Update,
                (
                    fish.after(MovementSystems)
                        .after(GatheringSystems)
                        .after(AnimalsSystems)
                        .before(SurvivalSystems)
                        .before(ClockSystems),
                    refreeze.after(ClockSystems),
                ),
            );
    }
}

#[allow(clippy::too_many_arguments)] // parámetros de un sistema de Bevy
fn fish(
    mut presses: MessageReader<GatherAction>,
    mut menus: MessageReader<MenuAction>,
    open: Res<InventoryOpen>,
    animals: Res<Animals>,
    clock: Res<GameClock>,
    mut mode: ResMut<Mode>,
    mut grid: ResMut<Grid>,
    mut holes: ResMut<Holes>,
    mut angling: ResMut<Angling>,
    mut inventory: ResMut<Inventory>,
    players: Query<(&GridPos, &Facing), With<Player>>,
    mut time_spent: MessageWriter<TimeSpent>,
    mut feedback: MessageWriter<Feedback>,
    mut sounds: MessageWriter<Sfx>,
) {
    let pressed = presses.read().count() > 0;
    let cancelled = menus.read().any(|&a| a == MenuAction::Cancel);
    if *mode == Mode::Fishing {
        if cancelled {
            *mode = Mode::Playing;
            return;
        }
        if !pressed {
            return;
        }
        let Some(hole) = angling.hole else {
            return;
        };
        if grid.tile(hole).and_then(|t| t.obstacle) != Some(Obstacle::IceHole) {
            *mode = Mode::Playing;
            return;
        }
        time_spent.write(TimeSpent(ACTION_MINUTES));
        let result = if !bites(hole, clock.minutes()) {
            tr("No pica nada", "Nothing bites")
        } else if inventory.add(Item::Fish, 1) == 0 {
            tr(
                "Se escapa: inventario lleno",
                "It gets away: inventory full",
            )
        } else {
            sounds.write(Sfx::Hit);
            tr("¡Pescaste un pez!", "You caught a fish!")
        };
        angling.result = result.into();
        return;
    }
    if !pressed || open.0 || *mode != Mode::Playing {
        return;
    }
    let Ok((&pos, facing)) = players.single() else {
        return;
    };
    let target = pos.step(facing.0);
    let Some(tile) = grid.tile(target) else {
        return;
    };
    if tile.biome != Biome::FrozenWater || animals.occupies(target) {
        return;
    }
    let message = match tile.obstacle {
        Some(Obstacle::IceHole) if inventory.rod => {
            *mode = Mode::Fishing;
            angling.hole = Some(target);
            angling.result.clear();
            return;
        }
        Some(Obstacle::IceHole) => tr("Necesitas una caña", "You need a fishing rod"),
        None if inventory.pickaxe => {
            sounds.write(Sfx::Hit);
            time_spent.write(TimeSpent(ACTION_MINUTES));
            if holes.hit(target, clock.minutes()) {
                grid.set(
                    target,
                    Tile {
                        obstacle: Some(Obstacle::IceHole),
                        ..tile
                    },
                );
                tr("Abres un agujero en el hielo", "You break through the ice")
            } else {
                tr("El hielo se agrieta", "The ice cracks")
            }
        }
        None => tr(
            "Necesitas un pico para abrir el hielo",
            "You need a pickaxe to break the ice",
        ),
        _ => return,
    };
    feedback.write(Feedback(message.into()));
}

/// Los agujeros se cierran al cabo de un día.
fn refreeze(clock: Res<GameClock>, mut holes: ResMut<Holes>, mut grid: ResMut<Grid>) {
    let now = clock.minutes();
    let done = |h: &Hole| h.hits >= HITS && h.until <= now;
    if !holes.0.iter().any(done) {
        return;
    }
    for hole in holes.0.iter().filter(|h| done(h)) {
        if let Some(tile) = grid.tile(hole.pos) {
            grid.set(
                hole.pos,
                Tile {
                    obstacle: None,
                    ..tile
                },
            );
        }
    }
    holes.0.retain(|h| !done(h));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Direction;

    const ICE: GridPos = GridPos { x: 1, y: 2 };

    fn app(rod: bool, pickaxe: bool) -> App {
        let mut grid = Grid::filled(3, 3, Tile::PLAIN);
        grid.set(
            ICE,
            Tile {
                biome: Biome::FrozenWater,
                obstacle: None,
            },
        );
        let mut inventory = Inventory::default();
        inventory.rod = rod;
        inventory.pickaxe = pickaxe;
        let mut app = App::new();
        app.add_plugins(FishingPlugin)
            .add_message::<GatherAction>()
            .add_message::<MenuAction>()
            .init_resource::<InventoryOpen>()
            .insert_resource(inventory)
            .insert_resource(grid);
        app.world_mut()
            .spawn((Player, GridPos { x: 1, y: 1 }, Facing(Direction::Up)));
        app
    }

    fn press(app: &mut App) {
        app.world_mut().write_message(GatherAction);
        app.update();
    }

    fn hole(app: &App) -> Option<Obstacle> {
        app.world().resource::<Grid>().tile(ICE).unwrap().obstacle
    }

    #[test]
    fn two_hits_open_a_hole_that_freezes_again_after_a_day() {
        let mut app = app(false, true);
        press(&mut app);
        assert_eq!(hole(&app), None);
        press(&mut app);
        assert_eq!(hole(&app), Some(Obstacle::IceHole));
        app.world_mut()
            .resource_mut::<GameClock>()
            .advance(REFREEZE_MINUTES + 10);
        app.update();
        assert_eq!(hole(&app), None);
    }

    #[test]
    fn without_a_pickaxe_the_ice_holds_and_without_a_rod_there_is_no_fishing() {
        let mut bare = app(false, false);
        press(&mut bare);
        press(&mut bare);
        assert_eq!(hole(&bare), None);
        let mut no_rod = app(false, true);
        for _ in 0..3 {
            press(&mut no_rod);
        }
        assert_eq!(*no_rod.world().resource::<Mode>(), Mode::Playing);
    }

    #[test]
    fn about_one_cast_in_four_catches_a_fish() {
        let caught = (0..4000)
            .filter(|&i| bites(ICE, i * ACTION_MINUTES))
            .count();
        assert!((900..1100).contains(&caught), "{caught}");
    }

    #[test]
    fn a_bite_puts_a_fish_in_the_bag() {
        let mut app = app(true, true);
        for _ in 0..3 {
            press(&mut app);
        }
        // Sin refrescar el hielo: se adelanta el reloj hasta un minuto en el que pique.
        let now = app.world().resource::<GameClock>().minutes();
        let wait = (0..).find(|&m| bites(ICE, now + m)).unwrap();
        app.world_mut().resource_mut::<GameClock>().advance(wait);
        press(&mut app);
        assert_eq!(app.world().resource::<Inventory>().count(Item::Fish), 1);
    }

    #[test]
    fn casting_takes_time_and_escape_leaves() {
        let mut app = app(true, true);
        for _ in 0..3 {
            press(&mut app);
        }
        assert_eq!(*app.world().resource::<Mode>(), Mode::Fishing);
        app.world_mut()
            .resource_mut::<Messages<TimeSpent>>()
            .clear();
        press(&mut app);
        assert!(!app.world().resource::<Messages<TimeSpent>>().is_empty());
        app.world_mut().write_message(MenuAction::Cancel);
        app.update();
        assert_eq!(*app.world().resource::<Mode>(), Mode::Playing);
    }
}
