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
use crate::survival::Mode;

/// Minutos que arde una fogata.
const BURN_MINUTES: u32 = 12 * 60;
/// Distancia en casillas a la que calienta.
pub const WARMTH_RADIUS: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recipe {
    Campfire,
    Chest,
    Shelter,
    Coal,
    Axe,
    Pickaxe,
    Bow,
    Arrows,
    Coat,
    Rod,
    Fence,
    WatchPost,
    Backpack,
    Trap,
    CookedMeat,
    BerryBowl,
    CookedFish,
}

impl Recipe {
    /// Las dos páginas del menú, en orden: la primera es la tecla 1.
    pub const BUILDINGS: [Recipe; 6] = [
        Recipe::Campfire,
        Recipe::Chest,
        Recipe::Shelter,
        Recipe::Fence,
        Recipe::WatchPost,
        Recipe::Trap,
    ];
    pub const OBJECTS: [Recipe; 8] = [
        Recipe::Coal,
        Recipe::Axe,
        Recipe::Pickaxe,
        Recipe::Bow,
        Recipe::Arrows,
        Recipe::Coat,
        Recipe::Rod,
        Recipe::Backpack,
    ];

    /// Las que se hacen junto a una fogata encendida.
    pub const COOKING: [Recipe; 3] = [Recipe::CookedMeat, Recipe::BerryBowl, Recipe::CookedFish];

    fn name(self) -> &'static str {
        match self {
            Recipe::Campfire => tr("Fogata", "Campfire"),
            Recipe::Chest => tr("Cofre", "Chest"),
            Recipe::CookedMeat => tr("Carne asada", "Roast meat"),
            Recipe::BerryBowl => tr("Bowl de bayas", "Berry bowl"),
            Recipe::Coal => tr("Carbón x2", "Coal x2"),
            Recipe::Axe => tr("Hacha", "Axe"),
            Recipe::Pickaxe => tr("Pico", "Pickaxe"),
            Recipe::Shelter => tr("Choza", "Shelter"),
            Recipe::Bow => tr("Arco", "Bow"),
            Recipe::Arrows => tr("Flechas x5", "Arrows x5"),
            Recipe::Coat => tr("Abrigo", "Coat"),
            Recipe::Rod => tr("Caña de pescar", "Fishing rod"),
            Recipe::Fence => tr("Valla", "Fence"),
            Recipe::WatchPost => tr("Puesto de vigilancia", "Watch post"),
            Recipe::Backpack => tr("Mochila", "Backpack"),
            Recipe::Trap => tr("Trampa", "Trap"),
            Recipe::CookedFish => tr("Pescado asado", "Roast fish"),
        }
    }

    fn cost(self) -> &'static [(Item, u32)] {
        match self {
            Recipe::Campfire => &[(Item::Wood, 10)],
            Recipe::Chest => &[(Item::Wood, 10)],
            Recipe::CookedMeat => &[(Item::Meat, 1)],
            Recipe::BerryBowl => &[(Item::Berries, 5)],
            Recipe::Coal => &[(Item::Wood, 4)],
            Recipe::Axe | Recipe::Pickaxe => &[(Item::Wood, 4), (Item::Stone, 3)],
            Recipe::Shelter => &[(Item::Wood, 20), (Item::Stone, 3)],
            Recipe::Bow => &[(Item::Wood, 5)],
            Recipe::Arrows => &[(Item::Wood, 2), (Item::Stone, 1)],
            Recipe::Coat => &[(Item::Hide, 4)],
            Recipe::Rod => &[(Item::Wood, 4)],
            Recipe::Fence => &[(Item::Wood, 3)],
            Recipe::WatchPost => &[(Item::Wood, 15)],
            Recipe::Backpack => &[(Item::Hide, 6)],
            Recipe::Trap => &[(Item::Wood, 4)],
            Recipe::CookedFish => &[(Item::Fish, 1)],
        }
    }

    fn minutes(self) -> u32 {
        match self {
            Recipe::Campfire => 5,
            Recipe::Coal | Recipe::Axe | Recipe::Pickaxe | Recipe::Bow | Recipe::Rod => 30,
            Recipe::Arrows
            | Recipe::CookedMeat
            | Recipe::BerryBowl
            | Recipe::CookedFish
            | Recipe::Fence => 15,
            Recipe::Trap => 30,
            Recipe::WatchPost | Recipe::Backpack => 60,
            Recipe::Chest => 30,
            Recipe::Coat => 60,
            Recipe::Shelter => 2 * 60,
        }
    }

    /// Lo que se levanta en la casilla de enfrente, si levanta algo.
    fn structure(self) -> Option<Obstacle> {
        match self {
            Recipe::Campfire => Some(Obstacle::Campfire),
            Recipe::Chest => Some(Obstacle::Chest),
            Recipe::Fence => Some(Obstacle::Fence),
            Recipe::WatchPost => Some(Obstacle::WatchPost),
            Recipe::Trap => Some(Obstacle::Trap),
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

impl Fire {
    fn burns(&self, minute: u32) -> bool {
        (self.from..self.until).contains(&minute)
    }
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
            fire.burns(minute) && dx * dx + dy * dy <= WARMTH_RADIUS * WARMTH_RADIUS
        })
    }

    /// Si la fogata de esa casilla está encendida.
    pub fn lit(&self, pos: GridPos, minute: u32) -> bool {
        self.0.iter().any(|f| f.pos == pos && f.burns(minute))
    }

    /// Casillas de las fogatas encendidas.
    pub fn burning(&self, minute: u32) -> impl Iterator<Item = GridPos> + '_ {
        self.0
            .iter()
            .filter(move |f| f.burns(minute))
            .map(|f| f.pos)
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CraftingSystems;

pub struct CraftingPlugin;

impl Plugin for CraftingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Fires>()
            .init_resource::<Mode>()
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
    fires: Res<Fires>,
    animals: Res<Animals>,
    mut camp: ResMut<Camp>,
    players: Query<(&GridPos, &Facing), With<Player>>,
    mut time_spent: MessageWriter<TimeSpent>,
    mut feedback: MessageWriter<Feedback>,
) {
    for &action in actions.read() {
        match (*mode, action) {
            (Mode::Playing, MenuAction::Craft) if !open.0 => *mode = Mode::Crafting(0),
            // La tecla 0 cambia de página.
            (Mode::Crafting(page), MenuAction::Number(10)) => *mode = Mode::Crafting(1 - page),
            (Mode::Playing, MenuAction::Cook) if !open.0 => {
                let by_fire = players
                    .single()
                    .is_ok_and(|(&pos, _)| fires.warms(pos, clock.minutes()));
                if by_fire {
                    *mode = Mode::Cooking;
                } else {
                    let message = tr(
                        "Necesitas estar junto a una fogata encendida",
                        "You need to be by a lit campfire",
                    );
                    feedback.write(Feedback(message.into()));
                }
            }
            (Mode::Crafting(_), MenuAction::Craft | MenuAction::Cancel)
            | (Mode::Cooking, MenuAction::Cook | MenuAction::Cancel) => *mode = Mode::Playing,
            (Mode::Crafting(_) | Mode::Cooking, MenuAction::Number(number)) => {
                let recipes: &[Recipe] = match *mode {
                    Mode::Cooking => &Recipe::COOKING,
                    Mode::Crafting(0) => &Recipe::BUILDINGS,
                    _ => &Recipe::OBJECTS,
                };
                let Some(&recipe) = recipes.get(number as usize - 1) else {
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
                    || (recipe == Recipe::Coat && inventory.coat)
                    || (recipe == Recipe::Rod && inventory.rod)
                    || (recipe == Recipe::Backpack && inventory.backpack);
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
                let minutes = recipe.minutes();
                match recipe {
                    Recipe::Coal => {
                        inventory.add(Item::Coal, 2);
                    }
                    Recipe::Axe => inventory.axe = true,
                    Recipe::Pickaxe => inventory.pickaxe = true,
                    Recipe::Bow => inventory.bow = true,
                    Recipe::Coat => inventory.coat = true,
                    Recipe::Rod => inventory.rod = true,
                    Recipe::Backpack => inventory.backpack = true,
                    Recipe::CookedFish => {
                        inventory.add(Item::CookedFish, 1);
                    }
                    Recipe::CookedMeat => {
                        inventory.add(Item::CookedMeat, 1);
                    }
                    Recipe::BerryBowl => {
                        inventory.add(Item::BerryBowl, 1);
                    }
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
                    if structure == Obstacle::Chest {
                        camp.add_chest(target);
                    }
                    if structure == Obstacle::WatchPost {
                        camp.add_post(target);
                    }
                    if structure == Obstacle::Trap {
                        camp.add_trap(target, clock.minutes() + minutes);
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

/// Olvida los fuegos consumidos; la fogata se queda, apagada.
fn burn_out(clock: Res<GameClock>, mut fires: ResMut<Fires>) {
    let now = clock.minutes();
    if fires.0.iter().any(|fire| fire.until <= now) {
        fires.0.retain(|fire| fire.until > now);
    }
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
    fn a_campfire_is_built_unlit() {
        let mut app = app_with(&[(Item::Wood, 12)]);
        choose(&mut app, 1);
        assert_eq!(built(&app), Some(Obstacle::Campfire));
        assert_eq!(app.world().resource::<Inventory>().count(Item::Wood), 2);
        let fires = app.world().resource::<Fires>();
        assert!(!fires.lit(TARGET, GameClock::default().minutes() + 5));
    }

    #[test]
    fn a_fire_warms_four_tiles_for_twelve_hours() {
        let mut fires = Fires::default();
        fires.light(TARGET, 100);
        let edge = GridPos {
            x: TARGET.x + 4,
            y: TARGET.y,
        };
        assert!(!fires.warms(edge, 99));
        assert!(fires.warms(edge, 100));
        assert!(!fires.warms(edge, 100 + BURN_MINUTES));
        let far = GridPos {
            x: TARGET.x + 5,
            y: TARGET.y,
        };
        assert!(!fires.warms(far, 100));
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
        for number in [1, 2, 2] {
            app.world_mut().write_message(MenuAction::Craft);
            app.world_mut().write_message(MenuAction::Number(10));
            app.world_mut().write_message(MenuAction::Number(number));
            app.update();
        }
        let inventory = app.world().resource::<Inventory>();
        assert_eq!(inventory.count(Item::Coal), 2);
        assert!(inventory.axe);
        assert_eq!(inventory.count(Item::Wood), 4);
        assert_eq!(inventory.count(Item::Stone), 3);
    }

    #[test]
    fn a_shelter_can_be_entered() {
        let mut app = app_with(&[(Item::Wood, 20), (Item::Stone, 3)]);
        choose(&mut app, 3);
        assert_eq!(built(&app), Some(Obstacle::Shelter));
        assert!(app.world().resource::<Grid>().is_walkable(TARGET));
    }
}
