//! Supervivencia: salud, temperatura, hambre, sueño y muerte.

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

/// Salud y hambre se guardan en fracciones de punto para que las tasas por
/// cada turno sean números enteros.
const POINT: u32 = 1152;
const FULL: u32 = 100 * POINT;
/// La temperatura se guarda en fracciones de grado.
const DEGREE: u32 = 240;
/// 37.0 grados.
const WARMEST: u32 = 37 * DEGREE;
/// 34.5 grados: aquí el frío empieza a dañar la salud.
const COLD: u32 = 34 * DEGREE + DEGREE / 2;
/// 33.0 grados: aquí daña el doble.
const COLDEST: u32 = 33 * DEGREE;

/// La simulación avanza en turnos de 5 minutos.
pub const STEP_MINUTES: u32 = 5;
const STEPS_PER_HOUR: u32 = 60 / STEP_MINUTES;
/// Medio grado por hora: baja de noche y sube de día.
const TEMPERATURE_STEP: u32 = DEGREE / 2 / STEPS_PER_HOUR;
/// 15 de salud por hora.
const COLD_DAMAGE: u32 = 15 * POINT / STEPS_PER_HOUR;
/// El hambre se vacía en 48 horas.
const HUNGER_STEP: u32 = FULL / (48 * STEPS_PER_HOUR);
/// 5 de salud por hora.
const STARVE_DAMAGE: u32 = 5 * POINT / STEPS_PER_HOUR;
const RECOVERY: u32 = 5 * POINT / STEPS_PER_HOUR;
const BERRY_FOOD: u32 = 5 * POINT;
const MEAT_FOOD: u32 = 25 * POINT;
/// Horas que se pueden elegir al dormir.
pub const MAX_SLEEP_HOURS: u32 = 9;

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
    /// Minutos sobrevividos en esta partida.
    lived: u32,
    /// Cuánto baja el hambre en cada turno.
    hunger_step: u32,
    death: Option<Cause>,
}

impl Default for Needs {
    fn default() -> Self {
        Self {
            health: FULL,
            temperature: WARMEST,
            hunger: FULL,
            lived: 0,
            hunger_step: HUNGER_STEP,
            death: None,
        }
    }
}

/// Décimas de grado, redondeadas hacia arriba: solo se ve 34.5 cuando de
/// verdad se ha llegado.
fn tenths(temperature: u32) -> u32 {
    temperature.div_ceil(DEGREE / 10)
}

/// Texto de una temperatura en décimas, como "36.5°".
pub fn degrees(tenths: u32) -> String {
    format!("{}.{}°", tenths / 10, tenths % 10)
}

/// Temperatura (en décimas) al despertar tras dormir 1, 2... horas junto a
/// las fogatas que calientan `pos`, contando cuándo se apagan.
pub fn warming_forecast(needs: Needs, fires: &Fires, pos: GridPos, minute: u32) -> Vec<u32> {
    let mut temperature = needs.temperature;
    (0..MAX_SLEEP_HOURS)
        .map(|hour| {
            for step in 0..STEPS_PER_HOUR {
                let at = minute + (hour * STEPS_PER_HOUR + step) * STEP_MINUTES;
                if fires.warms(pos, at) {
                    temperature = (temperature + TEMPERATURE_STEP).min(WARMEST);
                }
            }
            tenths(temperature)
        })
        .collect()
}

/// Dentro de una choza y con una fogata en rango.
pub fn by_the_hearth(grid: &Grid, fires: &Fires, pos: GridPos, minute: u32) -> bool {
    grid.tile(pos).and_then(|t| t.obstacle) == Some(Obstacle::Shelter) && fires.warms(pos, minute)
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

    /// Temperatura en décimas de grado.
    pub fn temperature(self) -> u32 {
        tenths(self.temperature)
    }

    pub fn hunger(self) -> u32 {
        points(self.hunger)
    }

    pub fn lived(self) -> u32 {
        self.lived
    }

    pub fn is_cold(self) -> bool {
        self.temperature <= COLD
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
        let warmer = (self.temperature + TEMPERATURE_STEP).min(WARMEST);
        let colder = |by: u32| (self.temperature - by).max(COLDEST);
        self.temperature = match exposure {
            Exposure::Warm => warmer,
            Exposure::Sheltered => self.temperature,
            Exposure::Open if night => colder(TEMPERATURE_STEP),
            Exposure::Coated if night => colder(TEMPERATURE_STEP / 2),
            Exposure::Open | Exposure::Coated => warmer,
        };
        self.hunger = self.hunger.saturating_sub(self.hunger_step);

        let cold = self.is_cold();
        let starving = self.hunger == 0;
        let freezing = self.temperature <= COLDEST;
        let chill = match (cold, freezing) {
            (_, true) => 2 * COLD_DAMAGE,
            (true, false) => COLD_DAMAGE,
            _ => 0,
        };
        let damage = chill + if starving { STARVE_DAMAGE } else { 0 } + harm * POINT;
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

    /// Duerme hasta `hours` horas; despierta antes si pasa frío sin fuego
    /// que lo caliente, si le muerden o si muere.
    fn sleep(
        &mut self,
        clock: &mut GameClock,
        hours: u32,
        mut at: impl FnMut(u32) -> (Exposure, u32),
    ) -> Rest {
        let mut slept = 0;
        let mut bitten = false;
        let mut warm = false;
        while slept < hours * 60 && self.death.is_none() {
            self.pass(*clock, STEP_MINUTES, |minute| {
                let turn = at(minute);
                bitten |= turn.1 > 0;
                warm = turn.0 == Exposure::Warm;
                turn
            });
            clock.advance(STEP_MINUTES);
            slept += STEP_MINUTES;
            if (self.is_cold() && !warm) || bitten {
                break;
            }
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
                let warmed = players
                    .single()
                    .is_ok_and(|&pos| by_the_hearth(&grid, &fires, pos, clock.minutes()));
                if needs.is_cold() && !warmed {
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

    fn at_temperature(tenths_of_degree: u32) -> Needs {
        Needs {
            temperature: tenths_of_degree * DEGREE / 10,
            ..default()
        }
    }

    /// Reloj adelantado hasta las 18:00 del día 1.
    fn nightfall() -> GameClock {
        let mut clock = GameClock::default();
        clock.advance(12 * 60);
        clock
    }

    #[test]
    fn a_fire_or_a_shelter_get_you_through_the_night() {
        let mut needs = Needs::default();
        needs.pass(nightfall(), 12 * 60, |_| (Exposure::Warm, 0));
        assert_eq!((needs.temperature(), needs.health()), (370, 100));
        let mut needs = at_temperature(350);
        needs.pass(nightfall(), 12 * 60, |_| (Exposure::Sheltered, 0));
        assert_eq!((needs.temperature(), needs.health()), (350, 100));
    }

    #[test]
    fn health_drops_from_34_and_a_half_and_twice_as_fast_at_33() {
        let mut needs = Needs::default();
        needs.pass(nightfall(), 5 * 60 - 5, open);
        assert_eq!(needs.health(), 100);
        needs.pass(nightfall(), 65, open);
        assert_eq!(needs.temperature(), 340);
        // 1 h 05 min a 15 por hora, contando el turno en que llegó a 34.5.
        assert_eq!(needs.health(), 84);
        let mut needs = Needs {
            health: FULL,
            ..at_temperature(330)
        };
        needs.pass(nightfall(), 60, open);
        assert_eq!((needs.temperature(), needs.health()), (330, 70));
    }

    #[test]
    fn a_night_without_fire_kills_at_a_quarter_to_four() {
        let mut needs = Needs::default();
        needs.pass(nightfall(), 12 * 60, open);
        assert_eq!(needs.death, Some(Cause::Cold));
        // De las 18:00 a las 03:45.
        assert_eq!(needs.lived(), 9 * 60 + 45);
    }

    #[test]
    fn a_coat_halves_the_night_and_bites_can_kill() {
        let mut needs = Needs::default();
        needs.pass(nightfall(), 6 * 60, |_| (Exposure::Coated, 0));
        assert_eq!((needs.temperature(), needs.health()), (355, 100));
        let mut needs = Needs::default();
        needs.pass(GameClock::default(), 50, |_| (Exposure::Open, 10));
        assert_eq!(needs.death, Some(Cause::Attack));
    }

    #[test]
    fn a_bite_wakes_the_sleeper() {
        let mut needs = Needs::default();
        let mut clock = GameClock::default();
        let rest = needs.sleep(&mut clock, 8, |_| (Exposure::Open, 10));
        assert!(rest.bitten);
        assert_eq!((rest.minutes, needs.health()), (5, 90));
    }

    #[test]
    fn a_fire_lets_you_sleep_off_the_cold() {
        let mut needs = at_temperature(340);
        let mut clock = nightfall();
        let rest = needs.sleep(&mut clock, 4, |_| (Exposure::Warm, 0));
        assert_eq!((rest.minutes, needs.temperature()), (4 * 60, 360));
        // Sin fuego, el frío despierta enseguida.
        let mut needs = at_temperature(340);
        let rest = needs.sleep(&mut clock, 4, |_| (Exposure::Sheltered, 0));
        assert_eq!(rest.minutes, 5);
    }

    #[test]
    fn the_forecast_stops_rising_when_the_fire_goes_out() {
        let pos = GridPos { x: 5, y: 5 };
        let mut fires = Fires::default();
        fires.light(pos, 0);
        // La fogata arde 12 horas: quedan 2.
        let forecast = warming_forecast(at_temperature(330), &fires, pos, 10 * 60);
        assert_eq!(forecast[..4], [335, 340, 340, 340]);
    }

    #[test]
    fn daylight_restores_temperature_and_health() {
        let mut needs = Needs {
            health: 50 * POINT,
            ..at_temperature(350)
        };
        needs.pass(GameClock::default(), 60, open);
        assert_eq!(needs.temperature(), 355);
        assert_eq!(needs.health(), 55);
    }

    #[test]
    fn hunger_runs_out_in_two_days_and_then_hurts() {
        let mut needs = Needs::default();
        for _ in 0..48 * STEPS_PER_HOUR {
            needs.step(false, Exposure::Open, 0);
        }
        assert_eq!(needs.hunger(), 0);
        for _ in 0..STEPS_PER_HOUR {
            needs.step(false, Exposure::Open, 0);
        }
        assert!(needs.health() < 100);
    }

    #[test]
    fn the_cold_wakes_the_sleeper() {
        let mut needs = Needs::default();
        let mut clock = nightfall();
        assert_eq!(needs.sleep(&mut clock, 9, open).minutes, 5 * 60);
        assert_eq!(clock.label(), "Día 1 - 23:00");
    }
}
