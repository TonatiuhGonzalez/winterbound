//! Supervivientes, campamento, aldeas enemigas y asaltos.

use crate::i18n::tr;
use bevy::prelude::*;

use crate::animals::{Animals, AnimalsSystems};
use crate::clock::{GameClock, TimeSpent};
use crate::crafting::{Fires, WARMTH_RADIUS};
use crate::gathering::{Feedback, GatheringSystems};
use crate::grid::{Biome, Direction, Grid, GridPos, Obstacle, Tile};
use crate::input::{GatherAction, MenuAction, RestartAction};
use crate::inventory::{Inventory, InventoryOpen, Item};
use crate::movement::{Facing, MovementSystems, Player};
use crate::sound::Sfx;
use crate::survival::{degrees, Exposure, Mode, Needs, SurvivalSystems, STEP_MINUTES};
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
/// Por su cuenta comen solo por debajo de este hambre, hasta el otro.
const HUNGRY: u32 = 20;
const ENOUGH: u32 = 50;
/// Cuánto se enciende: 5 minutos, con madera o con carbón.
const LIGHT_MINUTES: u32 = 5;
const LIGHT_WOOD: u32 = 5;
const LIGHT_COAL: u32 = 2;
/// Antes de este día no hay asaltos.
const FIRST_RAID_DAY: u32 = 4;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
            Task::Rest => tr("descansar", "rest"),
            Task::Gather => tr("recolectar", "gather"),
            Task::Hunt => tr("cazar", "hunt"),
            Task::Guard => tr("vigilar", "guard"),
        }
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Resident {
    home: GridPos,
    task: Task,
    needs: Needs,
    worked: u32,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Village {
    store: GridPos,
    loot: Vec<(Item, u32)>,
}

#[derive(Resource, Default, serde::Serialize, serde::Deserialize, Clone)]
pub struct Camp {
    shelters: Vec<GridPos>,
    residents: Vec<Resident>,
    chests: Vec<GridPos>,
    /// Contenido que comparten los cofres, en el orden de `Item::ALL`.
    store: [u32; Item::ALL.len()],
    /// Lo producido por los aldeanos desde la última comida.
    produced: [u32; Item::ALL.len()],
    /// Noche de la última comida.
    last_meal: Option<u32>,
    villages: Vec<Village>,
    /// Sucesos pendientes de avisar.
    #[serde(skip)]
    news: Vec<String>,
    /// Hay un asalto del que avisar con sonido.
    #[serde(skip)]
    alarm: bool,
    rng: u64,
}

fn distance_squared(a: GridPos, b: GridPos) -> i32 {
    let (dx, dy) = (a.x - b.x, a.y - b.y);
    dx * dx + dy * dy
}

fn is_night(minute: u32) -> bool {
    !(6 * 60..18 * 60).contains(&(minute % (24 * 60)))
}

/// Número de la noche (de las 18:00 a las 06:00).
fn night_of(minute: u32) -> u32 {
    (minute + 6 * 60) / (24 * 60)
}

/// Al alcance de una fogata situada en `fire`.
fn in_village(fire: GridPos, pos: GridPos) -> bool {
    distance_squared(fire, pos) <= WARMTH_RADIUS * WARMTH_RADIUS
}

/// El siguiente alimento para quien le faltan `missing` puntos: el mayor que
/// quepa o, si ninguno cabe, el menor, aunque se desperdicie parte.
fn next_food(available: impl Fn(Item) -> u32, missing: u32) -> Option<Item> {
    if missing == 0 {
        return None;
    }
    let choices = Item::FOOD.into_iter().filter(|&item| available(item) > 0);
    choices
        .clone()
        .filter(|item| item.food() <= missing)
        .max_by_key(|item| item.food())
        .or_else(|| choices.min_by_key(|item| item.food()))
}

/// "carne 2, bayas 5"
fn listing(counts: &[u32; Item::ALL.len()]) -> String {
    let parts: Vec<String> = Item::ALL
        .iter()
        .filter(|&&item| counts[item as usize] > 0)
        .map(|&item| format!("{} {}", item.name(), counts[item as usize]))
        .collect();
    if parts.is_empty() {
        tr("nada", "nothing").into()
    } else {
        parts.join(", ")
    }
}

/// Texto del resumen de la última comida.
#[derive(Resource, Default)]
pub struct MealReport(pub String);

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

    pub fn add_chest(&mut self, pos: GridPos) {
        self.chests.push(pos);
    }

    /// Fogatas que de noche alejan a los lobos: las que tienen un aldeano
    /// vigilante cerca.
    pub fn guarded(&self, fires: &Fires, minute: u32) -> Vec<GridPos> {
        if !is_night(minute) {
            return Vec::new();
        }
        fires
            .burning(minute)
            .filter(|&fire| {
                self.residents
                    .iter()
                    .any(|r| r.task == Task::Guard && in_village(fire, r.home))
            })
            .collect()
    }

    fn guards(&self) -> usize {
        self.residents
            .iter()
            .filter(|r| r.task == Task::Guard)
            .count()
    }

    /// La comida junto a la fogata: el jugador y los aldeanos de la aldea
    /// comen del cofre, si hay uno cerca, y después del inventario.
    fn meal(&mut self, fire: GridPos, needs: &mut Needs, inventory: &mut Inventory) -> String {
        let shared = self.chests.iter().any(|&c| in_village(fire, c));
        let store = if shared {
            self.store
        } else {
            [0; Item::ALL.len()]
        };
        let totals: [u32; Item::ALL.len()] =
            std::array::from_fn(|i| store[i] + inventory.count(Item::ALL[i]));
        let mut eaten = [0; Item::ALL.len()];

        let mut diners: Vec<&mut Needs> = vec![needs];
        diners.extend(
            self.residents
                .iter_mut()
                .filter(|r| in_village(fire, r.home))
                .map(|r| &mut r.needs),
        );
        let villagers = diners.len() - 1;
        for diner in diners {
            loop {
                let available = |item: Item| {
                    let stored = if shared { self.store[item as usize] } else { 0 };
                    stored + inventory.count(item)
                };
                let Some(food) = next_food(available, 100 - diner.hunger()) else {
                    break;
                };
                if shared && self.store[food as usize] > 0 {
                    self.store[food as usize] -= 1;
                } else {
                    inventory.remove(food);
                }
                eaten[food as usize] += 1;
                diner.eat(food.food());
            }
        }

        let produced = std::mem::replace(&mut self.produced, [0; Item::ALL.len()]);
        format!(
            "{}\n\n{}: {villagers}\n{}: {}\n{}: {}\n{}: {}",
            tr("Hora de comer", "Time to eat"),
            tr("Aldeanos en la mesa", "Villagers at the table"),
            tr("Recolectado por ellos", "Gathered by them"),
            listing(&produced),
            tr("Recursos totales", "Total resources"),
            listing(&totals),
            tr("Se consume", "Eaten now"),
            listing(&eaten),
        )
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

    /// Un turno de 5 minutos: trabajo, necesidades y posibles asaltos.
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
        let has_chest = !self.chests.is_empty();

        for resident in &mut self.residents {
            let exposure = if fires.warms(resident.home, minute) {
                Exposure::Warm
            } else if working && resident.task != Task::Guard {
                Exposure::Open
            } else {
                // El vigilante duerme de día; de noche no se aleja.
                Exposure::Sheltered
            };
            resident.needs.step(night, exposure, 0);
            if resident.needs.hunger() < HUNGRY {
                while resident.needs.hunger() < ENOUGH {
                    let store = &self.store;
                    let Some(food) =
                        next_food(|i| store[i as usize], ENOUGH - resident.needs.hunger())
                    else {
                        break;
                    };
                    self.store[food as usize] -= 1;
                    resident.needs.eat(food.food());
                }
            }
            let gathering = matches!(resident.task, Task::Gather | Task::Hunt);
            if has_chest && working && gathering {
                resident.worked += STEP_MINUTES;
                if resident.worked >= BATCH {
                    resident.worked = 0;
                    let (item, quantity) = match resident.task {
                        Task::Gather => (Item::Wood, 5),
                        _ => (Item::Meat, 1),
                    };
                    self.store[item as usize] += quantity;
                    self.produced[item as usize] += quantity;
                }
            }
        }
        let before = self.residents.len();
        self.residents.retain(|r| !r.needs.is_dead());
        if self.residents.len() < before {
            self.news
                .push(tr("Murió un superviviente", "A survivor died").into());
        }

        if time == WORK_START {
            animals.end_raid();
        }
        if time == RAID_MINUTE
            && minute / (24 * 60) + 1 >= FIRST_RAID_DAY
            && !self.shelters.is_empty()
            && self.roll().is_multiple_of(RAID_CHANCE)
        {
            self.raid(grid, animals, player);
        }
    }

    fn raid(&mut self, grid: &Grid, animals: &mut Animals, player: GridPos) {
        let guards = self.guards();
        let left = RAIDERS.saturating_sub(guards);
        if left == 0 {
            self.news.push(
                tr(
                    "Tus vigilantes rechazaron un asalto",
                    "Your guards repelled a raid",
                )
                .into(),
            );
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
            self.news
                .push(tr("¡Asaltan tu choza!", "Your shelter is under attack!").into());
            self.alarm = true;
        } else if !self.chests.is_empty() {
            for count in &mut self.store {
                *count -= *count / 2;
            }
            self.news
                .push(tr("Asaltaron tu almacén", "Your store was raided").into());
            self.alarm = true;
        }
    }

    /// Texto del panel de la choza situada en `home`.
    pub fn panel(&self, home: GridPos) -> String {
        let mut lines = vec![tr("Choza", "Shelter").to_string(), String::new()];
        let mut residents = self.residents.iter().filter(|r| r.home == home);
        for slot in 1..=BEDS {
            lines.push(match residents.next() {
                Some(r) => format!(
                    "{slot}. {}: {} ({} {}, {} {}, {} {})",
                    tr("Superviviente", "Survivor"),
                    r.task.name(),
                    tr("salud", "health"),
                    r.needs.health(),
                    tr("hambre", "hunger"),
                    r.needs.hunger(),
                    tr("temp.", "temp."),
                    degrees(r.needs.temperature())
                ),
                None => format!("{slot}. {}", tr("(cama libre)", "(free bed)")),
            });
        }
        lines.push(String::new());
        lines.push(
            tr(
                "1-2: cambiar tarea   Esc: cerrar",
                "1-2: change task   Esc: close",
            )
            .into(),
        );
        lines.join("\n")
    }

    /// Texto del panel del cofre.
    pub fn chest_panel(&self) -> String {
        format!(
            "{}\n\n{}\n\n{}\n{}\n\n{}",
            tr("Cofre", "Chest"),
            listing(&self.store),
            tr(
                "1. Guardar comida    2. Guardar materiales",
                "1. Store food       2. Store materials"
            ),
            tr(
                "3. Tomar comida      4. Tomar materiales",
                "3. Take food        4. Take materials"
            ),
            tr("E o Esc: cerrar", "E or Esc: close"),
        )
    }

    /// Guarda en el cofre o saca de él.
    fn transfer(&mut self, number: u32, inventory: &mut Inventory) {
        const MATERIALS: [Item; 4] = [Item::Wood, Item::Stone, Item::Hide, Item::Coal];
        let items: &[Item] = match number {
            1 | 3 => &Item::FOOD,
            2 | 4 => &MATERIALS,
            _ => return,
        };
        for &item in items {
            let stored = &mut self.store[item as usize];
            if number <= 2 {
                let count = inventory.count(item);
                inventory.take(item, count);
                *stored += count;
            } else {
                *stored -= inventory.add(item, *stored);
            }
        }
    }

    /// Cambia la tarea de quien ocupa esa cama.
    fn next_task(&mut self, home: GridPos, slot: u32) {
        let resident = self
            .residents
            .iter_mut()
            .filter(|r| r.home == home)
            .nth(slot as usize - 1);
        if let Some(resident) = resident {
            resident.task = resident.task.next();
            resident.worked = 0;
        }
    }
    /// Alojar a la persona perdida, si hay cama y comida.
    fn recruit(&mut self, inventory: &mut Inventory) -> Result<(), &'static str> {
        let home = self.free_shelter().ok_or(tr(
            "Necesitas una choza con sitio",
            "You need a shelter with a free bed",
        ))?;
        let (food, quantity) = [(Item::Meat, 2), (Item::Berries, 6)]
            .into_iter()
            .find(|&(item, quantity)| inventory.count(item) >= quantity)
            .ok_or(tr(
                "Pide comida: 2 de carne o 6 bayas",
                "They ask for food: 2 meat or 6 berries",
            ))?;
        inventory.take(food, quantity);
        self.residents.push(Resident {
            home,
            task: Task::Rest,
            needs: Needs::default(),
            worked: 0,
        });
        Ok(())
    }

    /// Saquea el almacén enemigo; lo que no quepa se queda. `true` si se vacía.
    fn loot(&mut self, store: GridPos, inventory: &mut Inventory) -> (String, bool) {
        let Some(village) = self.villages.iter_mut().find(|v| v.store == store) else {
            return (tr("Almacén vacío", "The store is empty").into(), true);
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
            tr("Inventario lleno", "Inventory full").into()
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
            .init_resource::<Needs>()
            .init_resource::<Fires>()
            .init_resource::<GameClock>()
            .init_resource::<MealReport>()
            .add_message::<TimeSpent>()
            .add_message::<RestartAction>()
            .add_message::<Feedback>()
            .add_message::<Sfx>()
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

#[allow(clippy::too_many_arguments, clippy::type_complexity)] // sistema de Bevy
fn interact(
    mut presses: MessageReader<GatherAction>,
    mut menus: MessageReader<MenuAction>,
    mut confirms: MessageReader<RestartAction>,
    open: Res<InventoryOpen>,
    animals: Res<Animals>,
    clock: Res<GameClock>,
    mut mode: ResMut<Mode>,
    mut grid: ResMut<Grid>,
    mut camp: ResMut<Camp>,
    mut fires: ResMut<Fires>,
    mut needs: ResMut<Needs>,
    mut report: ResMut<MealReport>,
    mut inventory: ResMut<Inventory>,
    players: Query<(&GridPos, &Facing), With<Player>>,
    // Juntos porque Bevy admite 16 parámetros por sistema.
    outputs: (
        MessageWriter<TimeSpent>,
        MessageWriter<Feedback>,
        MessageWriter<Sfx>,
    ),
) {
    let (mut time_spent, mut feedback, mut sounds) = outputs;
    let pressed = presses.read().count() > 0;
    let confirmed = confirms.read().count() > 0;
    let cancelled = |a: &MenuAction| *a == MenuAction::Cancel;
    match *mode {
        Mode::Camp(home) => {
            for &action in menus.read() {
                match action {
                    MenuAction::Cancel | MenuAction::Camp => *mode = Mode::Playing,
                    MenuAction::Number(slot @ 1..=2) => camp.next_task(home, slot),
                    _ => {}
                }
            }
            return;
        }
        Mode::Chest => {
            for &action in menus.read() {
                match action {
                    MenuAction::Cancel => *mode = Mode::Playing,
                    MenuAction::Number(number) => camp.transfer(number, &mut inventory),
                    _ => {}
                }
            }
            if pressed {
                *mode = Mode::Playing;
            }
            return;
        }
        Mode::Meal => {
            if pressed || confirmed || menus.read().any(cancelled) {
                *mode = Mode::Playing;
            }
            return;
        }
        _ => {}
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
                feedback.write(Feedback(
                    tr(
                        "No hay ninguna choza al lado",
                        "There is no shelter next to you",
                    )
                    .into(),
                ));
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
    let now = clock.minutes();
    match obstacle_at(target) {
        Some(Obstacle::Chest) => *mode = Mode::Chest,
        Some(Obstacle::Campfire) if !fires.lit(target, now) => {
            let fuel = [(Item::Coal, LIGHT_COAL), (Item::Wood, LIGHT_WOOD)]
                .into_iter()
                .find(|&(item, quantity)| inventory.count(item) >= quantity);
            let message = if let Some((item, quantity)) = fuel {
                inventory.take(item, quantity);
                // Arde desde que se termina de encender.
                fires.light(target, now + LIGHT_MINUTES);
                time_spent.write(TimeSpent(LIGHT_MINUTES));
                tr("Enciendes la fogata", "You light the campfire")
            } else {
                tr(
                    "Para encenderla: 5 de madera o 2 de carbón",
                    "To light it: 5 wood or 2 coal",
                )
            };
            feedback.write(Feedback(message.into()));
        }
        Some(Obstacle::Campfire) => {
            let problem = if !is_night(now) {
                Some(tr("La comida es de noche", "Dinner is at night"))
            } else if camp.last_meal == Some(night_of(now)) {
                Some(tr("Ya comiste esta noche", "You already ate tonight"))
            } else {
                None
            };
            if let Some(problem) = problem {
                feedback.write(Feedback(problem.into()));
                return;
            }
            camp.last_meal = Some(night_of(now));
            report.0 = camp.meal(target, &mut needs, &mut inventory);
            sounds.write(Sfx::Eat);
            *mode = Mode::Meal;
        }
        Some(Obstacle::Person) => match camp.recruit(&mut inventory) {
            Ok(()) => {
                put(&mut grid, target, None);
                feedback.write(Feedback(
                    tr("Un superviviente se une a ti", "A survivor joins you").into(),
                ));
            }
            Err(problem) => {
                feedback.write(Feedback(problem.into()));
            }
        },
        Some(Obstacle::EnemyStore) => {
            if animals.defends(target) {
                feedback.write(Feedback(
                    tr("Elimina antes a los enemigos", "Defeat the enemies first").into(),
                ));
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

fn tell_news(
    mut camp: ResMut<Camp>,
    mut feedback: MessageWriter<Feedback>,
    mut sounds: MessageWriter<Sfx>,
) {
    // Sin novedades no se toca: el guardado vigila los cambios.
    if camp.news.is_empty() {
        return;
    }
    feedback.write(Feedback(camp.news.join(". ")));
    camp.news.clear();
    if std::mem::take(&mut camp.alarm) {
        sounds.write(Sfx::Raid);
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
        for minute in (from..from + minutes).step_by(STEP_MINUTES as usize) {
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
    fn six_hours_of_work_fill_the_chest_if_there_is_one() {
        let mut camp = camp_with(Task::Gather);
        run(&mut camp, 6 * 60, 6 * 60);
        assert_eq!(camp.store[Item::Wood as usize], 0);
        camp.add_chest(HOME);
        run(&mut camp, 6 * 60, 6 * 60);
        assert_eq!(camp.store[Item::Wood as usize], 5);
    }

    #[test]
    fn residents_eat_below_20_up_to_50() {
        let mut camp = camp_with(Task::Rest);
        camp.store[Item::Meat as usize] = 10;
        // Con 48 horas de hambre, bajan de 20 a las 38 h 40 min.
        run(&mut camp, 6 * 60, 38 * 60);
        assert_eq!(camp.store[Item::Meat as usize], 10);
        run(&mut camp, 20 * 60, 60);
        assert_eq!(camp.store[Item::Meat as usize], 7);
        assert!(camp.residents[0].needs.hunger() >= ENOUGH);
    }

    #[test]
    fn a_meal_feeds_everyone_from_the_chest_and_then_the_inventory() {
        let mut camp = camp_with(Task::Rest);
        camp.add_chest(HOME);
        camp.store[Item::CookedMeat as usize] = 1;
        let mut needs = Needs::default();
        for _ in 0..24 * 12 {
            needs.step(false, Exposure::Open, 0);
            camp.residents[0].needs.step(false, Exposure::Open, 0);
        }
        let mut inventory = Inventory::default();
        inventory.add(Item::CookedMeat, 5);
        camp.meal(HOME, &mut needs, &mut inventory);
        assert_eq!(
            (needs.hunger(), camp.residents[0].needs.hunger()),
            (100, 100)
        );
        assert_eq!(camp.store[Item::CookedMeat as usize], 0);
        assert_eq!(inventory.count(Item::CookedMeat), 2);
    }

    #[test]
    fn nobody_full_eats_and_the_rest_fill_up_even_if_it_is_wasted() {
        let mut camp = Camp::default();
        let mut needs = Needs::default();
        let mut inventory = Inventory::default();
        inventory.add(Item::CookedMeat, 2);
        camp.meal(HOME, &mut needs, &mut inventory);
        assert_eq!(inventory.count(Item::CookedMeat), 2);
        for _ in 0..12 {
            needs.step(false, Exposure::Open, 0);
        }
        camp.meal(HOME, &mut needs, &mut inventory);
        assert_eq!(
            (needs.hunger(), inventory.count(Item::CookedMeat)),
            (100, 1)
        );
    }

    #[test]
    fn only_a_guard_makes_the_fire_keep_wolves_away() {
        let mut fires = Fires::default();
        fires.light(HOME, 0);
        let mut camp = camp_with(Task::Rest);
        assert!(camp.guarded(&fires, 0).is_empty());
        camp.residents[0].task = Task::Guard;
        assert_eq!(camp.guarded(&fires, 0), vec![HOME]);
        assert!(camp.guarded(&fires, 8 * 60).is_empty());
    }

    #[test]
    fn an_unattended_raid_takes_half_and_guards_stop_it() {
        let grid = Grid::filled(60, 60, Tile::PLAIN);
        let far = GridPos { x: 50, y: 50 };
        let mut camp = camp_with(Task::Rest);
        camp.add_chest(HOME);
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
