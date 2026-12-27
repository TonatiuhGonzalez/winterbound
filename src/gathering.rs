//! Recolección de la casilla que el jugador tiene enfrente.

use crate::i18n::tr;
use std::collections::HashMap;

use bevy::prelude::*;

use crate::animals::Animals;
use crate::clock::{ClockSystems, TimeSpent};
use crate::grid::{Biome, Grid, GridPos, Obstacle, Tile};
use crate::input::GatherAction;
use crate::inventory::{Inventory, InventoryOpen, Item};
use crate::movement::{Facing, MovementSystems, Player};
use crate::sound::Sfx;
use crate::survival::Mode;

/// Aviso breve para el jugador.
#[derive(Message, Clone, Debug)]
pub struct Feedback(pub String);

/// Minutos del juego que cuesta cada golpe.
const HIT_MINUTES: u32 = 5;

/// Recurso y cantidad que da cada golpe; su longitud son los golpes que
/// aguanta. Las herramientas dan más material con los mismos golpes.
/// `None` si no se recolecta.
fn harvest(obstacle: Obstacle, axe: bool, pickaxe: bool) -> Option<(Item, &'static [u32])> {
    Some(match obstacle {
        Obstacle::Tree if axe => (Item::Wood, &[3, 3, 2]),
        Obstacle::Tree => (Item::Wood, &[2, 2, 1]),
        Obstacle::Rock if pickaxe => (Item::Stone, &[2, 1, 1, 1]),
        Obstacle::Rock => (Item::Stone, &[1, 1, 1, 0]),
        Obstacle::Bush => (Item::Berries, &[3]),
        _ => return None,
    })
}

/// Golpes recibidos por cada recurso que sigue en pie.
#[derive(Resource, Default)]
pub struct Damage(HashMap<GridPos, usize>);

impl Damage {
    pub fn entries(&self) -> Vec<(GridPos, usize)> {
        self.0.iter().map(|(&pos, &hits)| (pos, hits)).collect()
    }

    pub fn from_entries(entries: Vec<(GridPos, usize)>) -> Self {
        Self(entries.into_iter().collect())
    }

    /// Fracción de vida de un recurso ya golpeado; `None` si está intacto.
    pub fn health(&self, grid: &Grid, pos: GridPos) -> Option<f32> {
        let hits = *self.0.get(&pos)?;
        // La herramienta no cambia cuántos golpes aguanta.
        let (_, portions) = harvest(grid.tile(pos)?.obstacle?, false, false)?;
        Some(1.0 - hits as f32 / portions.len() as f32)
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct GatheringSystems;

pub struct GatheringPlugin;

impl Plugin for GatheringPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Damage>()
            .init_resource::<Mode>()
            .init_resource::<Animals>()
            .add_message::<Feedback>()
            .add_message::<TimeSpent>()
            .add_message::<Sfx>()
            .add_systems(
                Update,
                gather
                    .in_set(GatheringSystems)
                    .after(MovementSystems)
                    .before(ClockSystems),
            );
    }
}

#[allow(clippy::too_many_arguments)] // parámetros de un sistema de Bevy
fn gather(
    mut actions: MessageReader<GatherAction>,
    open: Res<InventoryOpen>,
    mut grid: ResMut<Grid>,
    mut inventory: ResMut<Inventory>,
    mut damage: ResMut<Damage>,
    mode: Res<Mode>,
    animals: Res<Animals>,
    players: Query<(&GridPos, &Facing), With<Player>>,
    mut time_spent: MessageWriter<TimeSpent>,
    mut feedback: MessageWriter<Feedback>,
    mut sounds: MessageWriter<Sfx>,
) {
    if actions.read().count() == 0 || open.0 || *mode != Mode::Playing {
        return;
    }
    let Ok((pos, facing)) = players.single() else {
        return;
    };
    let target = pos.step(facing.0);
    // A un animal se le ataca: lo resuelve la caza.
    if animals.occupies(target) {
        return;
    }
    // Del hielo se ocupa la pesca.
    if grid
        .tile(target)
        .is_some_and(|t| t.biome == Biome::FrozenWater)
    {
        return;
    }
    // Con las personas y los almacenes trata el campamento.
    if matches!(
        grid.tile(target).and_then(|t| t.obstacle),
        Some(
            Obstacle::Person
                | Obstacle::EnemyStore
                | Obstacle::Campfire
                | Obstacle::Chest
                | Obstacle::Fence
                | Obstacle::WatchPost
                | Obstacle::Trap
        )
    ) {
        return;
    }
    let found = grid.tile(target).and_then(|tile| {
        let obstacle = tile.obstacle?;
        let (item, portions) = harvest(obstacle, inventory.axe, inventory.pickaxe)?;
        Some((tile.biome, item, portions))
    });
    let Some((biome, item, portions)) = found else {
        feedback.write(Feedback(
            tr("No hay nada que recolectar", "There is nothing to gather").into(),
        ));
        return;
    };

    let hits = damage.0.get(&target).copied().unwrap_or(0);
    let quantity = portions[hits];
    let added = inventory.add(item, quantity);
    // Si no cabe ni una unidad de la porción, el golpe no se da.
    if quantity > 0 && added == 0 {
        feedback.write(Feedback(tr("Inventario lleno", "Inventory full").into()));
        return;
    }
    if hits + 1 == portions.len() {
        damage.0.remove(&target);
        grid.set(
            target,
            Tile {
                biome,
                obstacle: None,
            },
        );
    } else {
        damage.0.insert(target, hits + 1);
    }
    time_spent.write(TimeSpent(HIT_MINUTES));
    sounds.write(Sfx::Hit);
    if quantity > 0 {
        let lost = if added < quantity {
            tr(" (no cabía más)", " (no more room)")
        } else {
            ""
        };
        feedback.write(Feedback(format!("+{added} {}{lost}", item.name())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::{Biome, Direction};

    const TARGET: GridPos = GridPos { x: 1, y: 2 };

    fn app_facing(obstacle: Obstacle) -> App {
        let mut grid = Grid::filled(3, 3, Tile::PLAIN);
        grid.set(
            TARGET,
            Tile {
                biome: Biome::SnowForest,
                obstacle: Some(obstacle),
            },
        );
        let mut app = App::new();
        app.add_plugins(GatheringPlugin)
            .add_message::<GatherAction>()
            .init_resource::<Inventory>()
            .init_resource::<InventoryOpen>()
            .insert_resource(grid);
        app.world_mut()
            .spawn((Player, GridPos { x: 1, y: 1 }, Facing(Direction::Up)));
        app
    }

    fn press(app: &mut App) {
        app.world_mut().write_message(GatherAction);
        app.update();
    }

    fn standing(app: &App) -> bool {
        !app.world().resource::<Grid>().is_walkable(TARGET)
    }

    fn health(app: &App) -> Option<f32> {
        let world = app.world();
        world
            .resource::<Damage>()
            .health(world.resource::<Grid>(), TARGET)
    }

    fn count(app: &App, item: Item) -> u32 {
        app.world().resource::<Inventory>().count(item)
    }

    #[test]
    fn a_tree_falls_on_the_third_hit() {
        let mut app = app_facing(Obstacle::Tree);
        assert_eq!(health(&app), None);
        press(&mut app);
        assert_eq!(count(&app, Item::Wood), 2);
        assert_eq!(health(&app), Some(1.0 - 1.0 / 3.0));
        press(&mut app);
        assert!(standing(&app));
        press(&mut app);
        assert!(!standing(&app));
        assert_eq!(count(&app, Item::Wood), 5);
        assert_eq!(health(&app), None);
    }

    #[test]
    fn a_rock_takes_four_hits_and_gives_three_stone() {
        let mut app = app_facing(Obstacle::Rock);
        for _ in 0..3 {
            press(&mut app);
        }
        assert!(standing(&app));
        assert_eq!(health(&app), Some(0.25));
        press(&mut app);
        assert!(!standing(&app));
        assert_eq!(count(&app, Item::Stone), 3);
    }

    #[test]
    fn a_bush_is_gathered_in_one_hit() {
        let mut app = app_facing(Obstacle::Bush);
        press(&mut app);
        assert!(!standing(&app));
        assert_eq!(count(&app, Item::Berries), 3);
    }

    #[test]
    fn tools_give_more_material() {
        for (obstacle, item, hits, total) in [
            (Obstacle::Tree, Item::Wood, 3, 8),
            (Obstacle::Rock, Item::Stone, 4, 5),
        ] {
            let mut app = app_facing(obstacle);
            let mut inventory = app.world_mut().resource_mut::<Inventory>();
            inventory.axe = true;
            inventory.pickaxe = true;
            for _ in 0..hits {
                press(&mut app);
            }
            assert!(!standing(&app));
            assert_eq!(count(&app, item), total);
        }
    }

    #[test]
    fn a_full_inventory_leaves_the_tree_untouched() {
        let mut app = app_facing(Obstacle::Tree);
        app.world_mut()
            .resource_mut::<Inventory>()
            .add(Item::Wood, 25);
        press(&mut app);
        assert!(standing(&app));
        assert_eq!(health(&app), None);
        assert!(app.world().resource::<Messages<TimeSpent>>().is_empty());
    }
}
