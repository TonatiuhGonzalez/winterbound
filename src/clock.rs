//! Reloj del juego: el tiempo solo avanza con acciones en el mundo.

use bevy::prelude::*;

use crate::i18n::tr;

use crate::movement::MovementSystems;

const MINUTES_PER_DAY: u32 = 24 * 60;
const DAY_START: u32 = 6 * 60;
const NIGHT_START: u32 = 18 * 60;
/// Duración del amanecer (antes de las 06:00) y del atardecer (antes de las 18:00).
const TWILIGHT: u32 = 60;
const NIGHT_BRIGHTNESS: f32 = 0.25;

/// Tiempo consumido por una acción del jugador, en minutos de juego.
#[derive(Message, Clone, Copy, Debug)]
pub struct TimeSpent(pub u32);

/// Minutos desde las 00:00 del día 1.
#[derive(Resource, Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct GameClock {
    minutes: u32,
}

impl Default for GameClock {
    /// Una partida nueva empieza el día 1 a las 06:00.
    fn default() -> Self {
        Self { minutes: DAY_START }
    }
}

impl GameClock {
    pub fn advance(&mut self, minutes: u32) {
        self.minutes += minutes;
    }

    pub fn minutes(self) -> u32 {
        self.minutes
    }

    /// El día cambia a medianoche.
    pub fn day(self) -> u32 {
        self.minutes / MINUTES_PER_DAY + 1
    }

    fn minute_of_day(self) -> u32 {
        self.minutes % MINUTES_PER_DAY
    }

    pub fn is_night(self) -> bool {
        !(DAY_START..NIGHT_START).contains(&self.minute_of_day())
    }

    /// Luz ambiental: 1.0 de día, 0.25 de noche y gradual en las transiciones.
    pub fn brightness(self) -> f32 {
        let time = self.minute_of_day();
        // Fracción de luz de día, de 0 (noche) a 1 (día).
        let daylight = if time < DAY_START {
            time.saturating_sub(DAY_START - TWILIGHT) as f32 / TWILIGHT as f32
        } else {
            NIGHT_START.saturating_sub(time).min(TWILIGHT) as f32 / TWILIGHT as f32
        };
        NIGHT_BRIGHTNESS + (1.0 - NIGHT_BRIGHTNESS) * daylight
    }

    pub fn label(self) -> String {
        let time = self.minute_of_day();
        format!(
            "{} {} - {:02}:{:02}",
            tr("Día", "Day"),
            self.day(),
            time / 60,
            time % 60
        )
    }
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClockSystems;

pub struct ClockPlugin;

impl Plugin for ClockPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameClock>()
            .add_message::<TimeSpent>()
            .add_systems(
                Update,
                advance_clock.in_set(ClockSystems).after(MovementSystems),
            );
    }
}

fn advance_clock(mut spent: MessageReader<TimeSpent>, mut clock: ResMut<GameClock>) {
    for TimeSpent(minutes) in spent.read() {
        clock.advance(*minutes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_changes_gradually_at_dusk_and_dawn() {
        let at = |hour: u32, minute: u32| {
            GameClock {
                minutes: hour * 60 + minute,
            }
            .brightness()
        };
        assert_eq!(at(12, 0), 1.0);
        assert_eq!(at(17, 0), 1.0);
        assert_eq!(at(17, 30), 0.625);
        assert_eq!(at(18, 0), 0.25);
        assert_eq!(at(0, 0), 0.25);
        assert_eq!(at(5, 0), 0.25);
        assert_eq!(at(5, 30), 0.625);
        assert_eq!(at(6, 0), 1.0);
    }

    #[test]
    fn day_turns_into_night_and_back() {
        let mut clock = GameClock::default();
        assert_eq!(clock.label(), "Día 1 - 06:00");
        assert!(!clock.is_night());
        clock.advance(12 * 60 - 10);
        assert!(!clock.is_night());
        clock.advance(10);
        assert_eq!(clock.label(), "Día 1 - 18:00");
        assert!(clock.is_night());
        clock.advance(6 * 60);
        assert_eq!(clock.label(), "Día 2 - 00:00");
        assert!(clock.is_night());
        clock.advance(6 * 60);
        assert!(!clock.is_night());
    }
}
