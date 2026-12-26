//! Supervivientes, campamento, aldeas enemigas y asaltos.

use bevy::prelude::*;

use crate::animals::{Animals, AnimalsSystems};
use crate::crafting::Fires;
use crate::gathering::{Feedback, GatheringSystems};
use crate::grid::{Biome, Direction, Grid, GridPos, Obstacle, Tile};
use crate::input::{GatherAction, MenuAction};
use crate::inventory::{Inventory, InventoryOpen, Item};
use crate::movement::{Facing, MovementSystems, Player};
use crate::survival::{Exposure, Mode, Needs, SurvivalSystems};
use crate::worldgen::random;

const LOST_PEOPLE: usize = 200;
const VILLAGES: usize = 8;
const VILLAGE_ENEMIES: usize = 6;
const VILLAGE_LOOT: [(Item, u32); 3] = [(Item::Wood, 20), (Item::Meat, 10), (Item::Hide, 8)];
/// Distancias mínimas de una aldea al inicio y a otra aldea (provisionales).
const VILLAGE_FROM_START: i32 = 50;
const VILLAGE_APART: i32 = 60;

/// Residentes por choza.
const BEDS: usize = 2;
/// Trabajan de 06:00 a 21:00.
const WORK_START: u32 = 6 * 60;
const WORK_END: u32 = 21 * 60;
/// Minutos de trabajo que dan un lote.
const BATCH: u32 = 6 * 60;

const RAID_MINUTE: u32 = 20 * 60;
const RAID_CHANCE: u64 = 7;
const RAIDERS: usize = 3;
/// Si el jugador está a esta distancia de la choza, está presente.
const PRESENT: i32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    Rest,
    Gather,
    Hunt,
    Guard,
}

impl Task {
    fn next(self) -> Self {
        match self {
            Task::Rest => Task::Gather,
            Task::Gather => Task::Hunt,
            Task::Hunt => Task::Guard,
            Task::Guard => Task::Rest,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Task::Rest => "descansar",
            Task::Gather => "recolectar",
            Task::Hunt => "cazar",
            Task::Guard => "vigilar",
        }
    }
}

struct Resident {
    home: GridPos,
    task: Task,
    needs: Needs,
    worked: u32,
}

struct Village {
    store: GridPos,
    loot: Vec<(Item, u32)>,
}

#[derive(Resource, Default)]
pub struct Camp {
    shelters: Vec<GridPos>,
    residents: Vec<Resident>,
    /// Almacén común de las chozas, en el orden de `Item::ALL`.
    store: [u32; Item::ALL.len()],
    villages: Vec<Village>,
    /// Sucesos pendientes de avisar.
    news: Vec<String>,
    rng: u64,
}

fn distance_squared(a: GridPos, b: GridPos) -> i32 {
    let (dx, dy) = (a.x - b.x, a.y - b.y);
    dx * dx + dy * dy
}

fn put(grid: &mut Grid, pos: GridPos, obstacle: Option<Obstacle>) {
    if let Some(tile) = grid.tile(pos) {
        grid.set(pos, Tile { obstacle, ..tile });
    }
}

/// Casilla de tierra, dentro del mapa.
fn is_land(grid: &Grid, pos: GridPos) -> bool {
    grid.tile(pos)
        .is_some_and(|t| t.biome != Biome::FrozenWater)
}

impl Camp {
    /// Coloca las aldeas, con sus enemigos, y las personas perdidas.
    pub fn populate(grid: &mut Grid, animals: &mut Animals, start: GridPos, seed: u64) -> Self {
        let mut camp = Self {
            rng: seed | 1,
            ..default()
        };
        let (width, height) = (grid.width as f32, grid.height as f32);
        let pick = |n: i32| GridPos {
            x: (random(seed ^ 11, n, 0) * width) as i32,
            y: (random(seed ^ 11, n, 1) * height) as i32,
        };
        let candidates: Vec<GridPos> = (0..20_000).map(pick).collect();
        for &pos in &candidates {
            if camp.villages.len() == VILLAGES {
                break;
            }
            let far = distance_squared(pos, start) >= VILLAGE_FROM_START * VILLAGE_FROM_START
                && camp
                    .villages
                    .iter()
                    .all(|v| distance_squared(pos, v.store) >= VILLAGE_APART * VILLAGE_APART);
            if far && is_land(grid, pos) {
                camp.build_village(grid, animals, pos);
            }
        }

        let mut placed = 0;
        for n in 20_000..200_000 {
            if placed == LOST_PEOPLE {
                break;
            }
            let pos = pick(n);
            let free = grid.tile(pos).is_some_and(|t| t.obstacle.is_none())
                && is_land(grid, pos)
                && pos != start
                && !animals.occupies(pos);
            if free {
                put(grid, pos, Some(Obstacle::Person));
                placed += 1;
            }
        }
        camp
    }

    fn build_village(&mut self, grid: &mut Grid, animals: &mut Animals, store: GridPos) {
        let at = |dx, dy| GridPos {
            x: store.x + dx,
            y: store.y + dy,
        };
        // Un claro para la aldea, sin fauna.
        for dy in -3..=3 {
            for dx in -3..=3 {
                put(grid, at(dx, dy), None);
                animals.remove(at(dx, dy));
            }
        }
        put(grid, store, Some(Obstacle::EnemyStore));
        for (dx, dy) in [(-2, -2), (2, -2), (-2, 2), (2, 2)] {
            put(grid, at(dx, dy), Some(Obstacle::EnemyHut));
        }
        let posts = [(-2, 0), (2, 0), (0, -2), (0, 2), (-1, 1), (1, -1)];
        for (dx, dy) in posts.into_iter().take(VILLAGE_ENEMIES) {
            animals.add_raider(at(dx, dy), store, false);
        }
        self.villages.push(Village {
            store,
            loot: VILLAGE_LOOT.to_vec(),
        });
    }

    pub fn add_shelter(&mut self, pos: GridPos) {
        self.shelters.push(pos);
    }

    /// Chozas con alguien vigilando: los lobos no se acercan.
    pub fn guarded(&self) -> Vec<GridPos> {
        self.residents
            .iter()
            .filter(|r| r.task == Task::Guard)
            .map(|r| r.home)
            .collect()
    }

    fn free_shelter(&self) -> Option<GridPos> {
        self.shelters
            .iter()
            .copied()
            .find(|&s| self.residents.iter().filter(|r| r.home == s).count() < BEDS)
    }

    fn roll(&mut self) -> u64 {
        // xorshift
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    /// Un turno de 10 minutos: trabajo, necesidades y posibles asaltos.
    pub fn turn(
        &mut self,
        minute: u32,
        grid: &Grid,
        fires: &Fires,
        animals: &mut Animals,
        player: GridPos,
    ) {
        let time = minute % (24 * 60);
        let night = !(6 * 60..18 * 60).contains(&time);
        let working = (WORK_START..WORK_END).contains(&time);
        let meat = Item::Meat as usize;
        let berries = Item::Berries as usize;

        for resident in &mut self.residents {
            let exposure = if fires.warms(resident.home, minute) {
                Exposure::Warm
            } else if working {
                Exposure::Open
            } else {
                Exposure::Sheltered
            };
            resident.needs.step(night, exposure, 0);
            if self.store[meat] > 0 && resident.needs.hunger() <= 75 {
                resident.needs.eat(25);
                self.store[meat] -= 1;
            } else if self.store[berries] > 0 && resident.needs.hunger() <= 95 {
                resident.needs.eat(5);
                self.store[berries] -= 1;
            }
            if working && matches!(resident.task, Task::Gather | Task::Hunt) {
                resident.worked += 10;
                if resident.worked >= BATCH {
                    resident.worked = 0;
                    match resident.task {
                        Task::Gather => self.store[Item::Wood as usize] += 5,
                        _ => self.store[meat] += 1,
                    }
                }
            }
        }
        let before = self.residents.len();
        self.residents.retain(|r| !r.needs.is_dead());
        if self.residents.len() < before {
            self.news.push("Murió un superviviente".into());
        }

        if time == WORK_START {
            animals.end_raid();
        }
        if time == RAID_MINUTE
            && !self.shelters.is_empty()
            && self.roll().is_multiple_of(RAID_CHANCE)
        {
            self.raid(grid, animals, player);
        }
    }

    fn raid(&mut self, grid: &Grid, animals: &mut Animals, player: GridPos) {
        let guards = self.guarded().len();
        let left = RAIDERS.saturating_sub(guards);
        if left == 0 {
            self.news.push("Tus vigilantes rechazaron un asalto".into());
            return;
        }
        let target = self
            .residents
            .first()
            .map(|r| r.home)
            .or_else(|| self.shelters.last().copied());
        let Some(target) = target else {
            return;
        };
        if distance_squared(player, target) <= PRESENT * PRESENT {
            let spots = (-5..=5)
                .flat_map(|d| [(d, 5), (d, -5), (5, d), (-5, d)])
                .map(|(dx, dy)| GridPos {
                    x: target.x + dx,
                    y: target.y + dy,
                });
            let mut spawned = 0;
            for pos in spots {
                let free = grid.tile(pos).is_some_and(|t| t.obstacle.is_none())
                    && pos != player
                    && !animals.occupies(pos);
                if spawned < left && free {
                    animals.add_raider(pos, target, true);
                    spawned += 1;
                }
            }
            self.news.push("¡Asaltan tu choza!".into());
        } else {
            for count in &mut self.store {
                *count -= *count / 2;
            }
            self.news.push("Asaltaron tu almacén".into());
        }
    }

    /// Texto del panel de la choza situada en `home`.
    pub fn panel(&self, home: GridPos) -> String {
        let mut lines = vec!["Choza".to_string(), String::new()];
        let mut residents = self.residents.iter().filter(|r| r.home == home);
        for slot in 1..=BEDS {
            lines.push(match residents.next() {
                Some(r) => format!(
                    "{slot}. Superviviente: {} (salud {}, hambre {}, temp. {})",
                    r.task.name(),
                    r.needs.health(),
                    r.needs.hunger(),
                    r.needs.temperature()
                ),
                None => format!("{slot}. (cama libre)"),
            });
        }
        let stored: Vec<String> = Item::ALL
            .iter()
            .filter(|&&item| self.store[item as usize] > 0)
            .map(|&item| format!("{} {}", item.name(), self.store[item as usize]))
            .collect();
        lines.push(String::new());
        lines.push(if stored.is_empty() {
            "Almacén: vacío".into()
        } else {
            format!("Almacén: {}", stored.join(", "))
        });
        lines.push("3. Guardar comida    4. Guardar materiales".into());
        lines.push("5. Tomar comida      6. Tomar materiales".into());
        lines.push(String::new());
        lines.push("1-2: cambiar tarea   Esc: cerrar".into());
        lines.join("\n")
    }

    /// Ejecuta una opción del panel.
    fn choose(&mut self, home: GridPos, number: u32, inventory: &mut Inventory) {
        const FOOD: [Item; 2] = [Item::Meat, Item::Berries];
        const MATERIALS: [Item; 4] = [Item::Wood, Item::Stone, Item::Hide, Item::Coal];
        let items: &[Item] = match number {
            3 | 5 => &FOOD,
            4 | 6 => &MATERIALS,
            1 | 2 => {
                let resident = self
                    .residents
                    .iter_mut()
                    .filter(|r| r.home == home)
                    .nth(number as usize - 1);
                if let Some(resident) = resident {
                    resident.task = resident.task.next();
                    resident.worked = 0;
                }
                return;
            }
            _ => return,
        };
        for &item in items {
            let stored = &mut self.store[item as usize];
            if number <= 4 {
                let count = inventory.count(item);
                inventory.take(item, count);
                *stored += count;
            } else {
                *stored -= inventory.add(item, *stored);
            }
        }
    }

    /// Alojar a la persona perdida, si hay cama y comida.
    fn recruit(&mut self, inventory: &mut Inventory) -> Result<(), &'static str> {
        let home = self.free_shelter().ok_or("Necesitas una choza con sitio")?;
        let (food, quantity) = [(Item::Meat, 2), (Item::Berries, 6)]
            .into_iter()
            .find(|&(item, quantity)| inventory.count(item) >= quantity)
            .ok_or("Pide comida: 2 de carne o 6 bayas")?;
        inventory.take(food, quantity);
        self.residents.push(Resident {
            home,
            task: Task::Rest,
            needs: Needs::survivor(),
            worked: 0,
        });
        Ok(())
    }

    /// Saquea el almacén enemigo; lo que no quepa se queda. `true` si se vacía.
    fn loot(&mut self, store: GridPos, inventory: &mut Inventory) -> (String, bool) {
        let Some(village) = self.villages.iter_mut().find(|v| v.store == store) else {
            return ("Almacén vacío".into(), true);
        };
        let mut got = Vec::new();
        for (item, left) in &mut village.loot {
            let added = inventory.add(*item, *left);
            *left -= added;
            if added > 0 {
                got.push(format!("+{added} {}", item.name()));
            }
        }
        let empty = village.loot.iter().all(|&(_, left)| left == 0);
        let message = if got.is_empty() {
            "Inventario lleno".into()
        } else {
            got.join(", ")
        };
        (message, empty)
    }
}

pub struct CampPlugin;

impl Plugin for CampPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Camp>()
            .init_resource::<Mode>()
            .add_message::<Feedback>()
            .add_systems(
                Update,
                (
                    interact
                        .after(MovementSystems)
                        .after(GatheringSystems)
                        .after(AnimalsSystems)
                        .before(SurvivalSystems),
                    tell_news.after(SurvivalSystems),
                ),
            );
    }
}

#[allow(clippy::too_many_arguments)] // parámetros de un sistema de Bevy
fn interact(
    mut presses: MessageReader<GatherAction>,
    mut menus: MessageReader<MenuAction>,
    open: Res<InventoryOpen>,
    animals: Res<Animals>,
    mut mode: ResMut<Mode>,
    mut grid: ResMut<Grid>,
    mut camp: ResMut<Camp>,
    mut inventory: ResMut<Inventory>,
    players: Query<(&GridPos, &Facing), With<Player>>,
    mut feedback: MessageWriter<Feedback>,
) {
    let pressed = presses.read().count() > 0;
    if let Mode::Camp(home) = *mode {
        for &action in menus.read() {
            match action {
                MenuAction::Cancel | MenuAction::Camp => *mode = Mode::Playing,
                MenuAction::Number(number) => camp.choose(home, number, &mut inventory),
                _ => {}
            }
        }
        return;
    }
    let wants_panel = menus.read().any(|&a| a == MenuAction::Camp);
    if open.0 || *mode != Mode::Playing {
        return;
    }
    let Ok((&pos, facing)) = players.single() else {
        return;
    };
    if wants_panel {
        // La choza que se pisa o una contigua.
        let around = [
            Direction::Up,
            Direction::Down,
            Direction::Left,
            Direction::Right,
        ];
        let home = std::iter::once(pos)
            .chain(around.map(|d| pos.step(d)))
            .find(|&p| grid.tile(p).and_then(|t| t.obstacle) == Some(Obstacle::Shelter));
        match home {
            Some(home) => *mode = Mode::Camp(home),
            None => {
                feedback.write(Feedback("No hay ninguna choza al lado".into()));
            }
        }
        return;
    }
    if !pressed {
        return;
    }
    let target = pos.step(facing.0);
    if animals.occupies(target) {
        return;
    }
    let obstacle_at = |p| grid.tile(p).and_then(|t| t.obstacle);
    match obstacle_at(target) {
        Some(Obstacle::Person) => match camp.recruit(&mut inventory) {
            Ok(()) => {
                put(&mut grid, target, None);
                feedback.write(Feedback("Un superviviente se une a ti".into()));
            }
            Err(problem) => {
                feedback.write(Feedback(problem.into()));
            }
        },
        Some(Obstacle::EnemyStore) => {
            if animals.defends(target) {
                feedback.write(Feedback("Elimina antes a los enemigos".into()));
                return;
            }
            let (message, empty) = camp.loot(target, &mut inventory);
            if empty {
                put(&mut grid, target, None);
            }
            feedback.write(Feedback(message));
        }
        _ => {}
    }
}

fn tell_news(mut camp: ResMut<Camp>, mut feedback: MessageWriter<Feedback>) {
    if !camp.news.is_empty() {
        feedback.write(Feedback(camp.news.join(". ")));
        camp.news.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: GridPos = GridPos { x: 5, y: 5 };

    fn camp_with(task: Task) -> Camp {
        let mut camp = Camp {
            rng: 1,
            ..default()
        };
        camp.add_shelter(HOME);
        let mut inventory = Inventory::default();
        inventory.add(Item::Meat, 2);
        camp.recruit(&mut inventory).unwrap();
        camp.residents[0].task = task;
        camp
    }

    fn run(camp: &mut Camp, from: u32, minutes: u32) {
        let grid = Grid::filled(30, 30, Tile::PLAIN);
        let mut animals = Animals::default();
        for minute in (from..from + minutes).step_by(10) {
            camp.turn(minute, &grid, &Fires::default(), &mut animals, HOME);
        }
    }

    #[test]
    fn recruiting_needs_a_bed_and_food() {
        let mut camp = Camp::default();
        let mut inventory = Inventory::default();
        assert!(camp.recruit(&mut inventory).is_err());
        camp.add_shelter(HOME);
        assert!(camp.recruit(&mut inventory).is_err());
        inventory.add(Item::Berries, 18);
        assert!(camp.recruit(&mut inventory).is_ok());
        assert!(camp.recruit(&mut inventory).is_ok());
        assert!(camp.recruit(&mut inventory).is_err());
        assert_eq!(inventory.count(Item::Berries), 6);
    }

    #[test]
    fn six_hours_of_work_fill_the_store() {
        let mut camp = camp_with(Task::Gather);
        run(&mut camp, 6 * 60, 6 * 60);
        assert_eq!(camp.store[Item::Wood as usize], 5);
        let mut camp = camp_with(Task::Hunt);
        run(&mut camp, 6 * 60, 6 * 60);
        assert_eq!(camp.store[Item::Meat as usize], 1);
    }

    #[test]
    fn residents_survive_nights_but_starve_without_food() {
        let mut camp = camp_with(Task::Gather);
        run(&mut camp, 6 * 60, 24 * 60);
        assert_eq!(camp.residents[0].needs.health(), 100);
        assert_eq!(camp.residents[0].needs.hunger(), 50);
        run(&mut camp, 6 * 60, 5 * 24 * 60);
        assert!(camp.residents.is_empty());
    }

    #[test]
    fn an_unattended_raid_takes_half_and_guards_stop_it() {
        let grid = Grid::filled(60, 60, Tile::PLAIN);
        let far = GridPos { x: 50, y: 50 };
        let mut camp = camp_with(Task::Rest);
        camp.store[Item::Wood as usize] = 10;
        camp.raid(&grid, &mut Animals::default(), far);
        assert_eq!(camp.store[Item::Wood as usize], 5);
        let mut animals = Animals::default();
        camp.raid(&grid, &mut animals, HOME);
        assert!(animals.defends(HOME) || animals.occupies(GridPos { x: 0, y: 10 }));
        let mut inventory = Inventory::default();
        inventory.add(Item::Meat, 4);
        camp.add_shelter(far);
        camp.recruit(&mut inventory).unwrap();
        camp.recruit(&mut inventory).unwrap();
        for resident in &mut camp.residents {
            resident.task = Task::Guard;
        }
        camp.store[Item::Wood as usize] = 10;
        camp.raid(&grid, &mut Animals::default(), far);
        assert_eq!(camp.store[Item::Wood as usize], 10);
    }

    #[test]
    fn the_village_and_the_lost_are_placed() {
        let mut grid = Grid::filled(600, 600, Tile::PLAIN);
        let mut animals = Animals::default();
        let center = grid.center();
        let camp = Camp::populate(&mut grid, &mut animals, center, 7);
        assert_eq!(camp.villages.len(), VILLAGES);
        let village = camp.villages[0].store;
        assert!(animals.defends(village));
        let people = (0..600)
            .flat_map(|y| (0..600).map(move |x| GridPos { x, y }))
            .filter(|&p| grid.tile(p).unwrap().obstacle == Some(Obstacle::Person))
            .count();
        assert_eq!(people, LOST_PEOPLE);
    }
}
