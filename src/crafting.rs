//! Fabricación desde el menú y estructuras que se levantan en el mapa.

use crate::i18n::tr;
use bevy::prelude::*;

use crate::animals::Animals;
use crate::camp::Camp;
use crate::clock::{ClockSystems, GameClock, TimeSpent};
use crate::gathering::Feedback;
use crate::grid::{Biome, Grid, GridPos, Obstacle, Tile};
use crate::input::MenuAction;
use crate::inventory::{Inventory, InventoryOpen, Item};
use crate::movement::{Facing, MovementSystems, Player};
use crate::survival::{Mode, Needs};

/// Minutos que arde una fogata.
const BURN_MINUTES: u32 = 12 * 60;
/// Distancia en casillas a la que calienta.
const WARMTH_RADIUS: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recipe {
    Campfire,
    CoalCampfire,
    Coal,
    Axe,
    Pickaxe,
    Shelter,
    Bow,
    Arrows,
    Coat,
}

impl Recipe {
    /// En el orden del menú: la primera es la tecla 1.
    pub const ALL: [Recipe; 9] = [
        Recipe::Campfire,
        Recipe::CoalCampfire,
        Recipe::Coal,
        Recipe::Axe,
        Recipe::Pickaxe,
        Recipe::Shelter,
        Recipe::Bow,
        Recipe::Arrows,
        Recipe::Coat,
    ];

    fn name(self) -> &'static str {
        match self {
            Recipe::Campfire | Recipe::CoalCampfire => tr("Fogata", "Campfire"),
            Recipe::Coal => tr("Carbón x2", "Coal x2"),
            Recipe::Axe => tr("Hacha", "Axe"),
            Recipe::Pickaxe => tr("Pico", "Pickaxe"),
            Recipe::Shelter => tr("Choza", "Shelter"),
            Recipe::Bow => tr("Arco", "Bow"),
            Recipe::Arrows => tr("Flechas x5", "Arrows x5"),
            Recipe::Coat => tr("Abrigo", "Coat"),
        }
    }

    fn cost(self) -> &'static [(Item, u32)] {
        match self {
            Recipe::Campfire => &[(Item::Wood, 10)],
            Recipe::CoalCampfire => &[(Item::Coal, 4)],
            Recipe::Coal => &[(Item::Wood, 4)],
            Recipe::Axe | Recipe::Pickaxe => &[(Item::Wood, 4), (Item::Stone, 3)],
            Recipe::Shelter => &[(Item::Wood, 20), (Item::Stone, 3)],
            Recipe::Bow => &[(Item::Wood, 5)],
            Recipe::Arrows => &[(Item::Wood, 2), (Item::Stone, 1)],
            Recipe::Coat => &[(Item::Hide, 4)],
        }
    }

    fn minutes(self) -> u32 {
        match self {
            Recipe::Campfire | Recipe::CoalCampfire => 10,
            Recipe::Coal | Recipe::Axe | Recipe::Pickaxe | Recipe::Bow => 60,
            Recipe::Arrows => 30,
            Recipe::Coat => 2 * 60,
            Recipe::Shelter => 4 * 60,
        }
    }

    /// 6 de energía por hora.
    fn energy(self) -> u32 {
        self.minutes() / 10
    }

    /// Lo que se levanta en la casilla de enfrente, si levanta algo.
    fn structure(self) -> Option<Obstacle> {
        match self {
            Recipe::Campfire | Recipe::CoalCampfire => Some(Obstacle::Campfire),
            Recipe::Shelter => Some(Obstacle::Shelter),
            _ => None,
        }
    }

    pub fn menu_line(self) -> String {
        let cost: Vec<String> = self
            .cost()
            .iter()
            .map(|(item, quantity)| format!("{quantity} {}", item.name()))
            .collect();
        let time = match self.minutes() {
            minutes if minutes < 60 => format!("{minutes} min"),
            minutes => format!("{} h", minutes / 60),
        };
        format!("{} ({}), {time}", self.name(), cost.join(" + "))
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Fire {
    pos: GridPos,
    from: u32,
    until: u32,
}

/// Fogatas encendidas.
#[derive(Resource, Default, serde::Serialize, serde::Deserialize, Clone)]
pub struct Fires(Vec<Fire>);

impl Fires {
    pub fn light(&mut self, pos: GridPos, from: u32) {
        self.0.push(Fire {
            pos,
            from,
            until: from + BURN_MINUTES,
        });
    }

    /// Si en ese minuto alguna fogata calienta la casilla.
    pub fn warms(&self, pos: GridPos, minute: u32) -> bool {
        self.0.iter().any(|fire| {
            let (dx, dy) = (fire.pos.x - pos.x, fire.pos.y - pos.y);
            (fire.from..fire.until).contains(&minute)
                && dx * dx + dy * dy <= WARMTH_RADIUS * WARMTH_RADIUS
        })
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CraftingSystems;

pub struct CraftingPlugin;

impl Plugin for CraftingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Fires>()
            .init_resource::<Mode>()
            .init_resource::<Needs>()
            .init_resource::<Animals>()
            .init_resource::<Camp>()
            .init_resource::<GameClock>()
            .add_message::<TimeSpent>()
            .add_message::<Feedback>()
            .add_systems(
                Update,
                (
                    craft
                        .in_set(CraftingSystems)
                        .after(MovementSystems)
                        .before(ClockSystems),
                    burn_out.after(ClockSystems),
                ),
            );
    }
}

#[allow(clippy::too_many_arguments)] // parámetros de un sistema de Bevy
fn craft(
    mut actions: MessageReader<MenuAction>,
    open: Res<InventoryOpen>,
    clock: Res<GameClock>,
    mut mode: ResMut<Mode>,
    mut grid: ResMut<Grid>,
    mut inventory: ResMut<Inventory>,
    mut needs: ResMut<Needs>,
    mut fires: ResMut<Fires>,
    animals: Res<Animals>,
    mut camp: ResMut<Camp>,
    players: Query<(&GridPos, &Facing), With<Player>>,
    mut time_spent: MessageWriter<TimeSpent>,
    mut feedback: MessageWriter<Feedback>,
) {
    for &action in actions.read() {
        match (*mode, action) {
            (Mode::Playing, MenuAction::Craft) if !open.0 => *mode = Mode::Crafting,
            (Mode::Crafting, MenuAction::Craft | MenuAction::Cancel) => *mode = Mode::Playing,
            (Mode::Crafting, MenuAction::Number(number)) => {
                let Some(&recipe) = Recipe::ALL.get(number as usize - 1) else {
                    continue;
                };
                *mode = Mode::Playing;
                let Ok((pos, facing)) = players.single() else {
                    continue;
                };
                let target = pos.step(facing.0);
                let owned = (recipe == Recipe::Axe && inventory.axe)
                    || (recipe == Recipe::Pickaxe && inventory.pickaxe)
                    || (recipe == Recipe::Bow && inventory.bow)
                    || (recipe == Recipe::Coat && inventory.coat);
                let site = grid.tile(target).filter(|tile| {
                    tile.obstacle.is_none()
                        && tile.biome != Biome::FrozenWater
                        && !animals.occupies(target)
                });
                let problem = if owned {
                    Some(tr("Ya lo tienes", "You already have it"))
                } else if recipe.cost().iter().any(|&(i, n)| inventory.count(i) < n) {
                    Some(tr("Faltan materiales", "Missing materials"))
                } else if recipe.structure().is_some() && site.is_none() {
                    Some(tr("No se puede construir ahí", "You cannot build there"))
                } else {
                    None
                };
                if let Some(problem) = problem {
                    feedback.write(Feedback(problem.into()));
                    continue;
                }

                for &(item, quantity) in recipe.cost() {
                    inventory.take(item, quantity);
                }
                let minutes = needs.act(recipe.minutes(), recipe.energy());
                match recipe {
                    Recipe::Coal => {
                        inventory.add(Item::Coal, 2);
                    }
                    Recipe::Axe => inventory.axe = true,
                    Recipe::Pickaxe => inventory.pickaxe = true,
                    Recipe::Bow => inventory.bow = true,
                    Recipe::Coat => inventory.coat = true,
                    Recipe::Arrows => {
                        inventory.add(Item::Arrow, 5);
                    }
                    _ => {}
                }
                if let (Some(structure), Some(Tile { biome, .. })) = (recipe.structure(), site) {
                    grid.set(
                        target,
                        Tile {
                            biome,
                            obstacle: Some(structure),
                        },
                    );
                    if structure == Obstacle::Shelter {
                        camp.add_shelter(target);
                    }
                    if structure == Obstacle::Campfire {
                        // Arde desde que se termina de encender.
                        fires.light(target, clock.minutes() + minutes);
                    }
                }
                time_spent.write(TimeSpent(minutes));
                feedback.write(Feedback(format!(
                    "{}: {}",
                    tr("Hecho", "Done"),
                    recipe.name()
                )));
            }
            _ => {}
        }
    }
}

/// Las fogatas consumidas desaparecen del mapa.
fn burn_out(clock: Res<GameClock>, mut fires: ResMut<Fires>, mut grid: ResMut<Grid>) {
    if !clock.is_changed() {
        return;
    }
    let now = clock.minutes();
    for fire in fires.0.iter().filter(|fire| fire.until <= now) {
        if let Some(tile) = grid.tile(fire.pos) {
            grid.set(
                fire.pos,
                Tile {
                    obstacle: None,
                    ..tile
                },
            );
        }
    }
    fires.0.retain(|fire| fire.until > now);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Direction;

    const TARGET: GridPos = GridPos { x: 1, y: 2 };

    fn app_with(items: &[(Item, u32)]) -> App {
        let mut inventory = Inventory::default();
        for &(item, quantity) in items {
            inventory.add(item, quantity);
        }
        let mut app = App::new();
        app.add_plugins(CraftingPlugin)
            .add_message::<MenuAction>()
            .init_resource::<InventoryOpen>()
            .insert_resource(inventory)
            .insert_resource(Grid::filled(3, 3, Tile::PLAIN));
        app.world_mut()
            .spawn((Player, GridPos { x: 1, y: 1 }, Facing(Direction::Up)));
        app
    }

    fn choose(app: &mut App, number: u32) {
        app.world_mut().write_message(MenuAction::Craft);
        app.update();
        app.world_mut().write_message(MenuAction::Number(number));
        app.update();
    }

    fn built(app: &App) -> Option<Obstacle> {
        app.world()
            .resource::<Grid>()
            .tile(TARGET)
            .unwrap()
            .obstacle
    }

    #[test]
    fn a_campfire_appears_in_front_and_warms_for_twelve_hours() {
        let mut app = app_with(&[(Item::Wood, 12)]);
        choose(&mut app, 1);
        assert_eq!(built(&app), Some(Obstacle::Campfire));
        assert_eq!(app.world().resource::<Inventory>().count(Item::Wood), 2);
        let start = GameClock::default().minutes() + 10;
        let fires = app.world().resource::<Fires>();
        let near = GridPos { x: 1, y: 0 };
        assert!(!fires.warms(near, start - 10));
        assert!(fires.warms(near, start));
        assert!(!fires.warms(near, start + BURN_MINUTES));
        assert!(!fires.warms(GridPos { x: 2, y: 0 }, start));

        app.world_mut()
            .resource_mut::<GameClock>()
            .advance(BURN_MINUTES + 10);
        app.update();
        assert_eq!(built(&app), None);
    }

    #[test]
    fn without_materials_nothing_happens() {
        let mut app = app_with(&[(Item::Wood, 9)]);
        choose(&mut app, 1);
        assert_eq!(built(&app), None);
        assert_eq!(app.world().resource::<Inventory>().count(Item::Wood), 9);
        assert!(app.world().resource::<Messages<TimeSpent>>().is_empty());
    }

    #[test]
    fn wood_turns_into_coal_and_tools_are_made_once() {
        let mut app = app_with(&[(Item::Wood, 12), (Item::Stone, 6)]);
        choose(&mut app, 3);
        choose(&mut app, 4);
        choose(&mut app, 4);
        let inventory = app.world().resource::<Inventory>();
        assert_eq!(inventory.count(Item::Coal), 2);
        assert!(inventory.axe);
        assert_eq!(inventory.count(Item::Wood), 4);
        assert_eq!(inventory.count(Item::Stone), 3);
    }

    #[test]
    fn a_shelter_can_be_entered() {
        let mut app = app_with(&[(Item::Wood, 20), (Item::Stone, 3)]);
        choose(&mut app, 6);
        assert_eq!(built(&app), Some(Obstacle::Shelter));
        assert!(app.world().resource::<Grid>().is_walkable(TARGET));
    }
}
