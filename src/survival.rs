//! Supervivencia: salud, temperatura, hambre, energía, sueño y muerte.

use crate::i18n::tr;
use bevy::prelude::*;

use crate::animals::Animals;
use crate::camp::Camp;
use crate::clock::{ClockSystems, GameClock, TimeSpent};
use crate::crafting::{CraftingSystems, Fires};
use crate::gathering::{Feedback, GatheringSystems};
use crate::grid::{Grid, GridPos, Obstacle};
use crate::input::{EatAction, MenuAction};
use crate::inventory::{Inventory, InventoryOpen, Item};
use crate::movement::Player;
use crate::sound::Sfx;

/// Salud, temperatura y hambre se guardan en fracciones de punto para que
/// las tasas por cada 10 minutos sean números enteros.
const POINT: u32 = 288;
const FULL: u32 = 100 * POINT;
/// Por debajo de esta temperatura el frío daña la salud.
const COLD: u32 = 30 * POINT;

// La simulación avanza en pasos de 10 minutos.
const STEP_MINUTES: u32 = 10;
/// 20 por hora: baja de noche y sube de día.
const TEMPERATURE_STEP: u32 = 20 * POINT / 6;
/// 15 de salud por hora.
const COLD_DAMAGE: u32 = 15 * POINT / 6;
/// El hambre se vacía en 24 horas.
const HUNGER_STEP: u32 = FULL / (24 * 6);
/// 5 de salud por hora.
const STARVE_DAMAGE: u32 = 5 * POINT / 6;
const RECOVERY: u32 = 5 * POINT / 6;
const BERRY_FOOD: u32 = 5 * POINT;
const MEAT_FOOD: u32 = 25 * POINT;

const MAX_ENERGY: u32 = 100;
/// 12 de energía por hora dormida.
const SLEEP_ENERGY: u32 = 2;
/// Dormir 8 horas seguidas llena la energía.
const FULL_REST_MINUTES: u32 = 8 * 60;

/// De qué ha muerto el jugador.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Cause {
    Cold,
    Hunger,
    ColdAndHunger,
    Attack,
}

impl Cause {
    pub fn name(self) -> &'static str {
        match self {
            Cause::Cold => tr("frío", "cold"),
            Cause::Hunger => tr("hambre", "hunger"),
            Cause::ColdAndHunger => tr("frío y hambre", "cold and hunger"),
            Cause::Attack => tr("un ataque", "an attack"),
        }
    }
}

/// Qué protege al jugador del frío.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exposure {
    Open,
    /// Al raso con abrigo: de noche se enfría la mitad.
    Coated,
    /// Dentro de la choza: la temperatura no cambia.
    Sheltered,
    /// Junto a una fogata: la temperatura sube.
    Warm,
}

fn exposure(grid: &Grid, fires: &Fires, coat: bool, pos: GridPos, minute: u32) -> Exposure {
    if fires.warms(pos, minute) {
        Exposure::Warm
    } else if grid.tile(pos).and_then(|t| t.obstacle) == Some(Obstacle::Shelter) {
        Exposure::Sheltered
    } else if coat {
        Exposure::Coated
    } else {
        Exposure::Open
    }
}

#[derive(Resource, Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Needs {
    health: u32,
    temperature: u32,
    hunger: u32,
    energy: u32,
    /// Hay un paso dado cuya energía aún no se ha cobrado.
    half_step: bool,
    /// Minutos sobrevividos en esta partida.
    lived: u32,
    /// Cuánto baja el hambre cada 10 minutos.
    hunger_step: u32,
    death: Option<Cause>,
}

impl Default for Needs {
    fn default() -> Self {
        Self {
            health: FULL,
            temperature: FULL,
            hunger: FULL,
            energy: MAX_ENERGY,
            half_step: false,
            lived: 0,
            hunger_step: HUNGER_STEP,
            death: None,
        }
    }
}

/// Puntos enteros que se muestran: nunca 0 mientras quede algo.
fn points(value: u32) -> u32 {
    value.div_ceil(POINT)
}

impl Needs {
    /// Necesidades de un reclutado: su hambre baja a la mitad de velocidad.
    pub fn survivor() -> Self {
        Self {
            hunger_step: HUNGER_STEP / 2,
            ..default()
        }
    }

    pub fn death(self) -> Option<Cause> {
        self.death
    }

    pub fn is_dead(self) -> bool {
        self.death.is_some()
    }

    /// Recupera puntos de hambre.
    pub fn eat(&mut self, points: u32) {
        self.hunger = (self.hunger + points * POINT).min(FULL);
    }

    pub fn health(self) -> u32 {
        points(self.health)
    }

    pub fn temperature(self) -> u32 {
        points(self.temperature)
    }

    pub fn hunger(self) -> u32 {
        points(self.hunger)
    }

    pub fn energy(self) -> u32 {
        self.energy
    }

    pub fn lived(self) -> u32 {
        self.lived
    }

    fn is_cold(self) -> bool {
        self.temperature < COLD
    }

    /// Gasta la energía de una acción y devuelve lo que tarda: el doble si
    /// se empieza sin energía.
    pub fn act(&mut self, minutes: u32, cost: u32) -> u32 {
        let factor = if self.energy == 0 { 2 } else { 1 };
        self.energy = self.energy.saturating_sub(cost);
        minutes * factor
    }

    /// Un paso: cada dos cuestan 1 de energía.
    pub fn walk(&mut self, minutes: u32) -> u32 {
        let cost = u32::from(self.half_step);
        self.half_step = !self.half_step;
        self.act(minutes, cost)
    }

    /// Aplica el paso del tiempo a partir de la hora indicada. `at` resuelve
    /// cada turno: la protección contra el frío y las mordidas recibidas.
    fn pass(
        &mut self,
        mut clock: GameClock,
        minutes: u32,
        mut at: impl FnMut(u32) -> (Exposure, u32),
    ) {
        for _ in 0..minutes / STEP_MINUTES {
            if self.death.is_some() {
                return;
            }
            let (exposure, harm) = at(clock.minutes());
            self.step(clock.is_night(), exposure, harm);
            clock.advance(STEP_MINUTES);
        }
    }

    pub fn step(&mut self, night: bool, exposure: Exposure, harm: u32) {
        self.lived += STEP_MINUTES;
        let warmer = (self.temperature + TEMPERATURE_STEP).min(FULL);
        self.temperature = match exposure {
            Exposure::Warm => warmer,
            Exposure::Sheltered => self.temperature,
            Exposure::Open if night => self.temperature.saturating_sub(TEMPERATURE_STEP),
            Exposure::Coated if night => self.temperature.saturating_sub(TEMPERATURE_STEP / 2),
            Exposure::Open | Exposure::Coated => warmer,
        };
        self.hunger = self.hunger.saturating_sub(self.hunger_step);

        let cold = self.is_cold();
        let starving = self.hunger == 0;
        let damage = if cold { COLD_DAMAGE } else { 0 }
            + if starving { STARVE_DAMAGE } else { 0 }
            + harm * POINT;
        if damage == 0 {
            self.health = (self.health + RECOVERY).min(FULL);
            return;
        }
        self.health = self.health.saturating_sub(damage);
        if self.health == 0 {
            self.death = Some(match (cold, starving) {
                _ if harm > 0 => Cause::Attack,
                (true, true) => Cause::ColdAndHunger,
                (true, false) => Cause::Cold,
                _ => Cause::Hunger,
            });
        }
    }

    /// Duerme hasta `hours` horas; despierta antes si el frío empieza a
    /// dañar, si le muerden o si muere.
    fn sleep(
        &mut self,
        clock: &mut GameClock,
        hours: u32,
        mut at: impl FnMut(u32) -> (Exposure, u32),
    ) -> Rest {
        let mut slept = 0;
        let mut bitten = false;
        while slept < hours * 60 && self.death.is_none() {
            self.pass(*clock, STEP_MINUTES, |minute| {
                let turn = at(minute);
                bitten |= turn.1 > 0;
                turn
            });
            clock.advance(STEP_MINUTES);
            slept += STEP_MINUTES;
            self.energy = (self.energy + SLEEP_ENERGY).min(MAX_ENERGY);
            if self.is_cold() || bitten {
                break;
            }
        }
        if slept >= FULL_REST_MINUTES {
            self.energy = MAX_ENERGY;
        }
        Rest {
            minutes: slept,
            bitten,
        }
    }
}

/// Cómo fue un rato de sueño.
struct Rest {
    minutes: u32,
    bitten: bool,
}

/// Qué está haciendo la partida; fuera de `Playing` no hay acciones.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Playing,
    /// Menú principal.
    Menu,
    ChoosingSleep,
    Crafting,
    /// Panel de la choza situada en esa casilla.
    Camp(GridPos),
    Dead(Cause),
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SurvivalSystems;

pub struct SurvivalPlugin;

impl Plugin for SurvivalPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Needs>()
            .init_resource::<Mode>()
            .add_message::<TimeSpent>()
            .add_message::<Sfx>()
            .add_message::<Feedback>()
            .init_resource::<Camp>()
            .init_resource::<Fires>()
            .add_systems(
                Update,
                (sleep, eat, apply_time)
                    .chain()
                    .in_set(SurvivalSystems)
                    .after(GatheringSystems)
                    .after(CraftingSystems)
                    .before(ClockSystems),
            );
    }
}

/// Se ejecuta antes de que el reloj avance: parte de la hora de la acción.
#[allow(clippy::too_many_arguments)] // parámetros de un sistema de Bevy
fn apply_time(
    mut spent: MessageReader<TimeSpent>,
    clock: Res<GameClock>,
    grid: Res<Grid>,
    fires: Res<Fires>,
    inventory: Res<Inventory>,
    mut animals: ResMut<Animals>,
    mut camp: ResMut<Camp>,
    players: Query<&GridPos, With<Player>>,
    mut needs: ResMut<Needs>,
    mut mode: ResMut<Mode>,
) {
    let Ok(&pos) = players.single() else {
        return;
    };
    let mut at = *clock;
    for &TimeSpent(minutes) in spent.read() {
        needs.pass(at, minutes, |minute| {
            let harm = animals.turn(&grid, &fires, &camp.guarded(), pos, minute);
            camp.turn(minute, &grid, &fires, &mut animals, pos);
            (exposure(&grid, &fires, inventory.coat, pos, minute), harm)
        });
        at.advance(minutes);
    }
    if let (Mode::Playing, Some(cause)) = (*mode, needs.death) {
        *mode = Mode::Dead(cause);
    }
}

#[allow(clippy::too_many_arguments)] // parámetros de un sistema de Bevy
fn sleep(
    mut actions: MessageReader<MenuAction>,
    grid: Res<Grid>,
    fires: Res<Fires>,
    inventory: Res<Inventory>,
    mut animals: ResMut<Animals>,
    mut camp: ResMut<Camp>,
    players: Query<&GridPos, With<Player>>,
    open: Res<InventoryOpen>,
    mut mode: ResMut<Mode>,
    mut needs: ResMut<Needs>,
    mut clock: ResMut<GameClock>,
    mut feedback: MessageWriter<Feedback>,
) {
    for &action in actions.read() {
        match (*mode, action) {
            (Mode::Playing, MenuAction::Sleep) if !open.0 => {
                if needs.is_cold() {
                    feedback.write(Feedback(
                        tr("Hace demasiado frío para dormir", "It is too cold to sleep").into(),
                    ));
                } else {
                    *mode = Mode::ChoosingSleep;
                }
            }
            (Mode::ChoosingSleep, MenuAction::Sleep | MenuAction::Cancel) => {
                *mode = Mode::Playing;
            }
            (Mode::ChoosingSleep, MenuAction::Number(hours)) => {
                let Ok(&pos) = players.single() else {
                    continue;
                };
                let rest = needs.sleep(&mut clock, hours, |minute| {
                    let harm = animals.turn(&grid, &fires, &camp.guarded(), pos, minute);
                    camp.turn(minute, &grid, &fires, &mut animals, pos);
                    (exposure(&grid, &fires, inventory.coat, pos, minute), harm)
                });
                *mode = needs.death.map_or(Mode::Playing, Mode::Dead);
                let slept = rest.minutes;
                let woken = if rest.bitten {
                    tr(". Un ataque te despertó", ". An attack woke you up")
                } else if slept < hours * 60 {
                    tr(". El frío te despertó", ". The cold woke you up")
                } else {
                    ""
                };
                let (h, m) = (slept / 60, slept % 60);
                feedback.write(Feedback(format!(
                    "{} {h} h {m:02} min{woken}",
                    tr("Dormiste", "You slept")
                )));
            }
            _ => {}
        }
    }
}

/// Solo con el inventario abierto; no gasta tiempo.
fn eat(
    mut actions: MessageReader<EatAction>,
    open: Res<InventoryOpen>,
    mode: Res<Mode>,
    mut needs: ResMut<Needs>,
    mut inventory: ResMut<Inventory>,
    mut feedback: MessageWriter<Feedback>,
    mut sounds: MessageWriter<Sfx>,
) {
    let Some(&EatAction(food)) = actions.read().last() else {
        return;
    };
    if !open.0 || *mode != Mode::Playing {
        return;
    }
    let (value, eaten, missing) = if food == Item::Meat {
        (
            MEAT_FOOD,
            tr("Comiste carne", "You ate meat"),
            tr("No tienes carne", "You have no meat"),
        )
    } else {
        (
            BERRY_FOOD,
            tr("Comiste una baya", "You ate a berry"),
            tr("No tienes bayas", "You have no berries"),
        )
    };
    let message = if needs.hunger >= FULL {
        tr("No tienes hambre", "You are not hungry")
    } else if inventory.remove(food) {
        needs.hunger = (needs.hunger + value).min(FULL);
        sounds.write(Sfx::Eat);
        eaten
    } else {
        missing
    };
    feedback.write(Feedback(message.into()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(_: u32) -> (Exposure, u32) {
        (Exposure::Open, 0)
    }

    #[test]
    fn a_fire_or_a_shelter_get_you_through_the_night() {
        let mut needs = Needs::default();
        needs.pass(nightfall(), 12 * 60, |_| (Exposure::Warm, 0));
        assert_eq!((needs.temperature(), needs.health()), (100, 100));
        let mut needs = Needs {
            temperature: 50 * POINT,
            ..default()
        };
        needs.pass(nightfall(), 12 * 60, |_| (Exposure::Sheltered, 0));
        assert_eq!((needs.temperature(), needs.health()), (50, 100));
    }

    /// Reloj adelantado hasta las 18:00 del día 1.
    fn nightfall() -> GameClock {
        let mut clock = GameClock::default();
        clock.advance(12 * 60);
        clock
    }

    #[test]
    fn a_night_without_fire_kills_at_ten_past_four() {
        let mut needs = Needs::default();
        needs.pass(nightfall(), 3 * 60 + 30, open);
        assert_eq!(needs.health(), 100);
        let mut needs = Needs::default();
        needs.pass(nightfall(), 12 * 60, open);
        assert_eq!(needs.death, Some(Cause::Cold));
        // De las 18:00 a las 04:10.
        assert_eq!(needs.lived(), 10 * 60 + 10);
    }

    #[test]
    fn a_coat_halves_the_night_and_bites_can_kill() {
        let mut needs = Needs::default();
        needs.pass(nightfall(), 6 * 60, |_| (Exposure::Coated, 0));
        assert_eq!((needs.temperature(), needs.health()), (40, 100));
        let mut needs = Needs::default();
        needs.pass(GameClock::default(), 100, |_| (Exposure::Open, 10));
        assert_eq!(needs.death, Some(Cause::Attack));
    }

    #[test]
    fn a_bite_wakes_the_sleeper() {
        let mut needs = Needs::default();
        let mut clock = GameClock::default();
        let rest = needs.sleep(&mut clock, 8, |_| (Exposure::Open, 10));
        assert!(rest.bitten);
        assert_eq!((rest.minutes, needs.health()), (10, 90));
    }

    #[test]
    fn daylight_restores_temperature_and_health() {
        let mut needs = Needs {
            temperature: 40 * POINT,
            health: 50 * POINT,
            ..default()
        };
        needs.pass(GameClock::default(), 60, open);
        assert_eq!(needs.temperature(), 60);
        assert_eq!(needs.health(), 55);
    }

    #[test]
    fn hunger_runs_out_in_a_day_and_then_hurts() {
        let mut needs = Needs::default();
        for _ in 0..24 * 6 {
            needs.step(false, Exposure::Open, 0);
        }
        assert_eq!(needs.hunger(), 0);
        for _ in 0..6 {
            needs.step(false, Exposure::Open, 0);
        }
        assert!(needs.health() < 100);
    }

    #[test]
    fn without_energy_actions_take_twice_as_long() {
        let mut needs = Needs {
            energy: 3,
            ..default()
        };
        assert_eq!(needs.act(10, 6), 10);
        assert_eq!(needs.energy(), 0);
        assert_eq!(needs.act(10, 2), 20);
    }

    #[test]
    fn two_steps_cost_one_energy() {
        let mut needs = Needs::default();
        needs.walk(10);
        assert_eq!(needs.energy(), 100);
        needs.walk(10);
        assert_eq!(needs.energy(), 99);
    }

    #[test]
    fn eight_hours_of_sleep_restore_all_energy() {
        let mut needs = Needs {
            energy: 0,
            ..default()
        };
        let mut clock = GameClock::default();
        assert_eq!(needs.sleep(&mut clock, 3, open).minutes, 180);
        assert_eq!(needs.energy(), 36);
        needs.energy = 0;
        assert_eq!(needs.sleep(&mut clock, 8, open).minutes, 480);
        assert_eq!(needs.energy(), 100);
    }

    #[test]
    fn the_cold_wakes_the_sleeper() {
        let mut needs = Needs::default();
        let mut clock = nightfall();
        assert_eq!(needs.sleep(&mut clock, 9, open).minutes, 3 * 60 + 40);
        assert_eq!(clock.label(), "Día 1 - 21:40");
    }
}
