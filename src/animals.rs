//! Fauna: comportamiento, caza y dibujo de los animales.

use bevy::prelude::*;

use crate::clock::{GameClock, TimeSpent};
use crate::crafting::Fires;
use crate::fog::{reveal_radius, Explored};
use crate::gathering::{Feedback, GatheringSystems};
use crate::grid::{Biome, Direction, Grid, GridPos, Obstacle};
use crate::input::{GatherAction, ShootAction};
use crate::inventory::{Inventory, InventoryOpen, Item};
use crate::movement::{world_position, Facing, MovementSystems, Player};
use crate::survival::{Mode, Needs, SurvivalSystems};
use crate::worldgen::random;

/// Solo actúan los animales a esta distancia del jugador, en casillas.
const ACTIVE_RADIUS: i32 = 20;
/// Distancia a la que detectan al jugador.
const SIGHT: i32 = 3;
const ARROW_RANGE: i32 = 4;
const ATTACK_MINUTES: u32 = 10;
const ATTACK_ENERGY: u32 = 4;

// Probabilidad por casilla libre (provisional: "escasos").
const HARE_DENSITY: f32 = 1.0 / 600.0;
const REINDEER_DENSITY: f32 = 1.0 / 1800.0;
const WOLF_DENSITY: f32 = 1.0 / 800.0;

const DIRECTIONS: [Direction; 4] = [
    Direction::Up,
    Direction::Down,
    Direction::Left,
    Direction::Right,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Species {
    Hare,
    Reindeer,
    Wolf,
}

impl Species {
    fn hits(self) -> u32 {
        match self {
            Species::Hare => 1,
            Species::Reindeer | Species::Wolf => 3,
        }
    }

    fn drops(self) -> &'static [(Item, u32)] {
        match self {
            Species::Hare => &[(Item::Meat, 1), (Item::Hide, 1)],
            Species::Reindeer => &[(Item::Meat, 4), (Item::Hide, 3)],
            Species::Wolf => &[(Item::Hide, 2)],
        }
    }

    fn name(self) -> &'static str {
        match self {
            Species::Hare => "liebre",
            Species::Reindeer => "reno",
            Species::Wolf => "lobo",
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Animal {
    species: Species,
    pos: GridPos,
    hits_left: u32,
    /// Las presas huyen un turno sí y otro no.
    resting: bool,
}

impl Animal {
    fn new(species: Species, pos: GridPos) -> Self {
        Self {
            species,
            pos,
            hits_left: species.hits(),
            resting: true,
        }
    }
}

fn distance_squared(a: GridPos, b: GridPos) -> i32 {
    let (dx, dy) = (a.x - b.x, a.y - b.y);
    dx * dx + dy * dy
}

#[derive(Resource, Default)]
pub struct Animals {
    all: Vec<Animal>,
    /// Estado del generador de los pasos al azar.
    rng: u64,
}

impl Animals {
    pub fn spawn(grid: &Grid, seed: u64) -> Self {
        let mut all = Vec::new();
        for y in 0..grid.height {
            for x in 0..grid.width {
                let pos = GridPos { x, y };
                let Some(tile) = grid.tile(pos).filter(|t| t.obstacle.is_none()) else {
                    continue;
                };
                if tile.biome == Biome::FrozenWater || pos == grid.center() {
                    continue;
                }
                let roll = random(seed ^ 9, x, y);
                let wolf = tile.biome == Biome::SnowForest;
                let species = if roll < HARE_DENSITY {
                    Species::Hare
                } else if roll < HARE_DENSITY + REINDEER_DENSITY {
                    Species::Reindeer
                } else if wolf && roll < HARE_DENSITY + REINDEER_DENSITY + WOLF_DENSITY {
                    Species::Wolf
                } else {
                    continue;
                };
                all.push(Animal::new(species, pos));
            }
        }
        Self { all, rng: seed | 1 }
    }

    pub fn occupies(&self, pos: GridPos) -> bool {
        self.all.iter().any(|a| a.pos == pos)
    }

    fn roll(&mut self) -> u64 {
        // xorshift
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    /// Un turno de 10 minutos. Devuelve cuántas mordidas recibe el jugador.
    pub fn turn(&mut self, grid: &Grid, fires: &Fires, player: GridPos, minute: u32) -> u32 {
        let sheltered = grid.tile(player).and_then(|t| t.obstacle) == Some(Obstacle::Shelter);
        let protected = sheltered || fires.warms(player, minute);
        let mut bites = 0;
        for i in 0..self.all.len() {
            let mut animal = self.all[i];
            let distance = distance_squared(animal.pos, player);
            if distance > ACTIVE_RADIUS * ACTIVE_RADIUS {
                continue;
            }
            let seen = distance <= SIGHT * SIGHT;
            let wolf = animal.species == Species::Wolf;
            let free = |pos: GridPos, all: &[Animal]| {
                pos != player
                    && grid.tile(pos).is_some_and(|t| t.obstacle.is_none())
                    && !all.iter().any(|a| a.pos == pos)
                    // El lobo no entra en la luz; si ya está dentro, sale.
                    && !(wolf && !fires.warms(animal.pos, minute) && fires.warms(pos, minute))
            };
            // El lobo atrapado en la luz se aleja; si no, persigue.
            let lit = wolf && fires.warms(animal.pos, minute);
            let next = if wolf && seen && !lit {
                (distance > 1)
                    .then(|| {
                        DIRECTIONS
                            .map(|d| animal.pos.step(d))
                            .into_iter()
                            .filter(|&p| free(p, &self.all))
                            .filter(|&p| distance_squared(p, player) < distance)
                            .min_by_key(|&p| distance_squared(p, player))
                    })
                    .flatten()
            } else if seen || lit {
                animal.resting = !animal.resting;
                (wolf || !animal.resting)
                    .then(|| {
                        DIRECTIONS
                            .map(|d| animal.pos.step(d))
                            .into_iter()
                            .filter(|&p| free(p, &self.all))
                            .filter(|&p| distance_squared(p, player) > distance)
                            .max_by_key(|&p| distance_squared(p, player))
                    })
                    .flatten()
            } else {
                // Deambula: un paso al azar de vez en cuando.
                let roll = self.roll();
                let step = animal.pos.step(DIRECTIONS[(roll >> 8) as usize % 4]);
                (roll.is_multiple_of(4) && free(step, &self.all)).then_some(step)
            };
            animal.pos = next.unwrap_or(animal.pos);
            if wolf && !protected && distance_squared(animal.pos, player) == 1 {
                bites += 1;
            }
            self.all[i] = animal;
        }
        bites
    }

    /// Golpea al animal de la casilla. Devuelve su especie y si ha muerto.
    fn hit(&mut self, pos: GridPos) -> Option<(Species, bool)> {
        let i = self.all.iter().position(|a| a.pos == pos)?;
        self.all[i].hits_left -= 1;
        let species = self.all[i].species;
        let dead = self.all[i].hits_left == 0;
        if dead {
            self.all.swap_remove(i);
        }
        Some((species, dead))
    }

    /// Primer animal en línea recta; los obstáculos paran la flecha.
    fn in_line(&self, grid: &Grid, from: GridPos, direction: Direction) -> Option<GridPos> {
        let mut pos = from;
        for _ in 0..ARROW_RANGE {
            pos = pos.step(direction);
            if self.occupies(pos) {
                return Some(pos);
            }
            if grid.tile(pos).is_none_or(|t| t.obstacle.is_some()) {
                break;
            }
        }
        None
    }
}

pub struct AnimalsPlugin;

impl Plugin for AnimalsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Animals>()
            .init_resource::<Mode>()
            .init_resource::<Needs>()
            .add_message::<TimeSpent>()
            .add_message::<Feedback>()
            .add_systems(
                Update,
                attack
                    .after(MovementSystems)
                    .after(GatheringSystems)
                    .before(SurvivalSystems),
            );
    }
}

/// Dibujo aparte, para poder probar la caza sin ventana.
pub struct AnimalViewPlugin;

impl Plugin for AnimalViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_views)
            .add_systems(Update, draw.after(SurvivalSystems));
    }
}

#[allow(clippy::too_many_arguments)] // parámetros de un sistema de Bevy
fn attack(
    mut melee: MessageReader<GatherAction>,
    mut shots: MessageReader<ShootAction>,
    open: Res<InventoryOpen>,
    mode: Res<Mode>,
    grid: Res<Grid>,
    mut animals: ResMut<Animals>,
    mut inventory: ResMut<Inventory>,
    mut needs: ResMut<Needs>,
    players: Query<(&GridPos, &Facing), With<Player>>,
    mut time_spent: MessageWriter<TimeSpent>,
    mut feedback: MessageWriter<Feedback>,
) {
    let melee = melee.read().count() > 0;
    let shot = shots.read().count() > 0;
    if !(melee || shot) || open.0 || *mode != Mode::Playing {
        return;
    }
    let Ok((&pos, facing)) = players.single() else {
        return;
    };
    let target = if shot {
        let problem = if !inventory.bow {
            Some("No tienes arco")
        } else if inventory.count(Item::Arrow) == 0 {
            Some("No tienes flechas")
        } else {
            None
        };
        if let Some(problem) = problem {
            feedback.write(Feedback(problem.into()));
            return;
        }
        let Some(target) = animals.in_line(&grid, pos, facing.0) else {
            feedback.write(Feedback("No hay blanco".into()));
            return;
        };
        inventory.take(Item::Arrow, 1);
        target
    } else {
        pos.step(facing.0)
    };
    let Some((species, dead)) = animals.hit(target) else {
        return;
    };
    time_spent.write(TimeSpent(needs.act(ATTACK_MINUTES, ATTACK_ENERGY)));
    let message = if dead {
        let mut got = Vec::new();
        let mut lost = "";
        for &(item, quantity) in species.drops() {
            let added = inventory.add(item, quantity);
            got.push(format!("+{added} {}", item.name()));
            if added < quantity {
                lost = " (no cabía todo)";
            }
        }
        format!("Cazaste: {}. {}{lost}", species.name(), got.join(", "))
    } else {
        format!("Golpeaste: {}", species.name())
    };
    feedback.write(Feedback(message));
}

/// Máximo de animales dibujados a la vez.
const VIEWS: usize = 64;

#[derive(Component)]
struct AnimalView;

fn spawn_views(mut commands: Commands) {
    for _ in 0..VIEWS {
        commands.spawn((
            AnimalView,
            Sprite::from_color(Color::NONE, Vec2::ONE),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
}

fn draw(
    animals: Res<Animals>,
    clock: Res<GameClock>,
    fires: Res<Fires>,
    grid: Res<Grid>,
    explored: Res<Explored>,
    players: Query<&GridPos, With<Player>>,
    mut views: Query<(&mut Sprite, &mut Transform, &mut Visibility), With<AnimalView>>,
) {
    let Ok(&player) = players.single() else {
        return;
    };
    let radius = reveal_radius(*clock);
    let mut visible = animals.all.iter().filter(|a| {
        explored.contains(&grid, a.pos)
            && (distance_squared(a.pos, player) <= radius * radius
                || fires.warms(a.pos, clock.minutes()))
    });
    for (mut sprite, mut transform, mut visibility) in &mut views {
        let Some(animal) = visible.next() else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let (size, [r, g, b]) = match animal.species {
            Species::Hare => (6.0, [0.75, 0.60, 0.42]),
            Species::Reindeer => (12.0, [0.50, 0.30, 0.15]),
            Species::Wolf => (10.0, [0.12, 0.08, 0.16]),
        };
        let light = if fires.warms(animal.pos, clock.minutes()) {
            1.0
        } else {
            clock.brightness()
        };
        sprite.color = Color::srgb(r * light, g * light, b * light);
        sprite.custom_size = Some(Vec2::splat(size));
        transform.translation = world_position(animal.pos).extend(0.5);
        visibility.set_if_neq(Visibility::Inherited);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::Tile;

    const PLAYER: GridPos = GridPos { x: 5, y: 5 };

    fn with(species: Species, x: i32) -> (Grid, Animals) {
        let grid = Grid::filled(20, 11, Tile::PLAIN);
        let animals = Animals {
            all: vec![Animal::new(species, GridPos { x, y: 5 })],
            rng: 1,
        };
        (grid, animals)
    }

    #[test]
    fn a_wolf_closes_in_and_bites() {
        let (grid, mut animals) = with(Species::Wolf, 8);
        let fires = Fires::default();
        assert_eq!(animals.turn(&grid, &fires, PLAYER, 0), 0);
        assert_eq!(animals.all[0].pos.x, 7);
        assert_eq!(animals.turn(&grid, &fires, PLAYER, 0), 1);
        assert_eq!(animals.all[0].pos.x, 6);
    }

    #[test]
    fn fire_and_shelter_keep_the_wolf_off() {
        let (mut grid, mut animals) = with(Species::Wolf, 6);
        let mut fires = Fires::default();
        fires.light(PLAYER, 0);
        assert_eq!(animals.turn(&grid, &fires, PLAYER, 0), 0);
        assert!(animals.all[0].pos.x > 6);

        let (_, mut animals) = with(Species::Wolf, 6);
        grid.set(
            PLAYER,
            Tile {
                obstacle: Some(Obstacle::Shelter),
                ..Tile::PLAIN
            },
        );
        assert_eq!(animals.turn(&grid, &Fires::default(), PLAYER, 0), 0);
    }

    #[test]
    fn prey_flees_at_half_speed() {
        let (grid, mut animals) = with(Species::Hare, 7);
        for _ in 0..2 {
            animals.turn(&grid, &Fires::default(), PLAYER, 0);
        }
        assert_eq!(distance_squared(animals.all[0].pos, PLAYER), 9);
    }

    #[test]
    fn a_reindeer_takes_three_hits() {
        let (_, mut animals) = with(Species::Reindeer, 6);
        let target = GridPos { x: 6, y: 5 };
        assert_eq!(animals.hit(target), Some((Species::Reindeer, false)));
        assert_eq!(animals.hit(target), Some((Species::Reindeer, false)));
        assert_eq!(animals.hit(target), Some((Species::Reindeer, true)));
        assert!(!animals.occupies(target));
    }

    #[test]
    fn arrows_reach_four_tiles_and_stop_at_obstacles() {
        let (mut grid, animals) = with(Species::Hare, 9);
        let target = GridPos { x: 9, y: 5 };
        assert_eq!(
            animals.in_line(&grid, PLAYER, Direction::Right),
            Some(target)
        );
        let back = GridPos { x: 4, y: 5 };
        assert_eq!(animals.in_line(&grid, back, Direction::Right), None);
        grid.set(
            GridPos { x: 7, y: 5 },
            Tile {
                obstacle: Some(Obstacle::Tree),
                ..Tile::PLAIN
            },
        );
        assert_eq!(animals.in_line(&grid, PLAYER, Direction::Right), None);
    }
}
