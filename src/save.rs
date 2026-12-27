//! Partida guardada: la semilla del mundo y todo lo que ha cambiado desde
//! que se generó.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::animals::Animals;
use crate::camp::Camp;
use crate::clock::GameClock;
use crate::crafting::Fires;
use crate::fishing::Holes;
use crate::fog::Explored;
use crate::gathering::Damage;
use crate::grid::{Direction, Grid, GridPos, Obstacle, Tile};
use crate::inventory::{Inventory, InventoryOpen};
use crate::movement::{world_position, Facing, Player, Slide};
use crate::survival::{Mode, Needs};
use crate::worldgen::{world, PlayerStart};

/// Hay que subirla si cambia el formato o la generación del mundo.
const VERSION: u32 = 3;

#[derive(Serialize, Deserialize)]
pub struct Save {
    version: u32,
    pub seed: u64,
    tiles: Vec<(GridPos, Option<Obstacle>)>,
    player: GridPos,
    facing: Direction,
    pub clock: GameClock,
    pub needs: Needs,
    inventory: Inventory,
    damage: Vec<(GridPos, usize)>,
    explored: Vec<u32>,
    animals: Animals,
    camp: Camp,
    fires: Fires,
    #[serde(default)]
    holes: Holes,
}

/// `None` si el texto está dañado o es de otra versión.
pub fn parse(text: &str) -> Option<Save> {
    let save: Save = serde_json::from_str(text).ok()?;
    (save.version == VERSION).then_some(save)
}

pub fn snapshot(world: &mut World, seed: u64) -> Option<Save> {
    let mut players = world.query_filtered::<(&GridPos, &Facing), With<Player>>();
    let (&player, &facing) = players.iter(world).next()?;
    let grid = world.resource::<Grid>();
    Some(Save {
        version: VERSION,
        seed,
        tiles: grid.changes(),
        player,
        facing: facing.0,
        clock: *world.resource::<GameClock>(),
        needs: *world.resource::<Needs>(),
        inventory: world.resource::<Inventory>().clone(),
        damage: world.resource::<Damage>().entries(),
        explored: world.resource::<Explored>().runs(),
        animals: world.resource::<Animals>().clone(),
        camp: world.resource::<Camp>().clone(),
        fires: world.resource::<Fires>().clone(),
        holes: world.resource::<Holes>().clone(),
    })
}

/// Genera el mundo de la semilla y, si hay partida guardada, la retoma.
pub fn start(world_: &mut World, seed: u64, save: Option<Save>) {
    let (mut grid, start, mut animals, mut camp) = world(seed);
    let mut pos = start;
    let mut facing = Direction::Down;
    let mut clock = GameClock::default();
    let mut needs = Needs::default();
    let mut inventory = Inventory::default();
    let mut damage = Damage::default();
    let mut explored = Explored::default();
    let mut fires = Fires::default();
    let mut holes = Holes::default();
    if let Some(save) = save {
        for (at, obstacle) in save.tiles {
            if let Some(tile) = grid.tile(at) {
                grid.set(at, Tile { obstacle, ..tile });
            }
        }
        pos = save.player;
        facing = save.facing;
        clock = save.clock;
        needs = save.needs;
        inventory = save.inventory;
        damage = Damage::from_entries(save.damage);
        explored = Explored::from_runs(&save.explored);
        animals = save.animals;
        camp = save.camp;
        fires = save.fires;
        holes = save.holes;
    }

    let mode = needs.death().map_or(Mode::Playing, Mode::Dead);
    world_.insert_resource(mode);
    world_.insert_resource(grid);
    world_.insert_resource(PlayerStart(pos));
    world_.insert_resource(animals);
    world_.insert_resource(camp);
    world_.insert_resource(clock);
    world_.insert_resource(needs);
    world_.insert_resource(inventory);
    world_.insert_resource(InventoryOpen(false));
    world_.insert_resource(damage);
    world_.insert_resource(explored);
    world_.insert_resource(fires);
    world_.insert_resource(holes);

    let mut players = world_
        .query_filtered::<(Entity, &mut GridPos, &mut Facing, &mut Transform), With<Player>>();
    let Some((entity, mut at, mut looking, mut transform)) = players.iter_mut(world_).next() else {
        return;
    };
    *at = pos;
    looking.0 = facing;
    transform.translation = world_position(pos).extend(transform.translation.z);
    world_.entity_mut(entity).remove::<Slide>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Biome;
    use crate::inventory::Item;

    fn app() -> App {
        let mut app = App::new();
        app.world_mut()
            .spawn((Player, GridPos { x: 0, y: 0 }, Facing(Direction::Down)))
            .insert(Transform::default());
        app
    }

    #[test]
    fn a_saved_game_is_resumed_as_it_was() {
        let mut first = app();
        start(first.world_mut(), 7, None);
        let changed = GridPos { x: 10, y: 10 };
        let world = first.world_mut();
        world.resource_mut::<Grid>().set(
            changed,
            Tile {
                biome: Biome::SnowPlain,
                obstacle: Some(Obstacle::Shelter),
            },
        );
        world.resource_mut::<Inventory>().add(Item::Wood, 4);
        world.resource_mut::<GameClock>().advance(90);
        world
            .resource_mut::<Needs>()
            .step(true, crate::survival::Exposure::Open, 0);
        let save = snapshot(world, 7).unwrap();
        let text = serde_json::to_string(&save).unwrap();
        // Tiene que caber de sobra en el almacenamiento del navegador.
        assert!(text.len() < 500_000, "{} bytes", text.len());

        let mut second = app();
        start(second.world_mut(), 7, parse(&text));
        let world = second.world_mut();
        let tile = world.resource::<Grid>().tile(changed).unwrap();
        assert_eq!(tile.obstacle, Some(Obstacle::Shelter));
        assert_eq!(world.resource::<Inventory>().count(Item::Wood), 4);
        assert_eq!(world.resource::<GameClock>().label(), "Día 1 - 07:30");
        assert_eq!(world.resource::<Needs>().temperature(), 370);
        assert_eq!(world.resource::<Needs>().lived(), 5);
        let again = serde_json::to_string(&snapshot(world, 7).unwrap()).unwrap();
        assert_eq!(text.len(), again.len());
    }

    #[test]
    fn a_save_with_fewer_items_is_still_read() {
        let mut app = app();
        start(app.world_mut(), 7, None);
        app.world_mut()
            .resource_mut::<Inventory>()
            .add(Item::Wood, 4);
        let save = snapshot(app.world_mut(), 7).unwrap();
        let mut value = serde_json::to_value(&save).unwrap();
        value["inventory"]["counts"]
            .as_array_mut()
            .unwrap()
            .truncate(9);
        value.as_object_mut().unwrap().remove("holes");
        let old = parse(&value.to_string()).unwrap();
        assert_eq!(old.inventory.count(Item::Wood), 4);
    }

    #[test]
    fn damaged_or_old_saves_are_rejected() {
        assert!(parse("no es una partida").is_none());
        assert!(parse("{\"version\":0}").is_none());
    }
}
