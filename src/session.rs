//! Menú principal, ranuras de partida y guardado automático.

use bevy::prelude::*;

use crate::camp::Camp;
use crate::clock::GameClock;
use crate::gathering::Feedback;
use crate::grid::GridPos;
use crate::i18n::{english, set_english, tr};
use crate::input::{MenuAction, RestartAction};
use crate::inventory::{Inventory, InventoryOpen};
use crate::movement::{Facing, MovementSystems};
use crate::save::{self, parse};
use crate::storage;
use crate::survival::{Mode, Needs};
use crate::worldgen::new_seed;

pub const SLOTS: usize = 3;
/// Segundos reales mínimos entre dos guardados.
const SAVE_EVERY: f32 = 0.25;
const LANGUAGE_KEY: &str = "winterbound.language";

fn key(slot: usize) -> String {
    format!("winterbound.slot{}", slot + 1)
}

/// Lo que se muestra de cada ranura.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Slot {
    #[default]
    Empty,
    Alive(u32),
    Dead(u32),
    Broken,
}

impl Slot {
    fn read(slot: usize) -> Self {
        let Some(text) = storage::load(&key(slot)) else {
            return Slot::Empty;
        };
        match parse(&text) {
            Some(save) if save.needs.death().is_some() => Slot::Dead(save.clock.day()),
            Some(save) => Slot::Alive(save.clock.day()),
            None => Slot::Broken,
        }
    }
}

#[derive(Resource, Default)]
pub struct Session {
    current: Option<usize>,
    seed: u64,
    slots: [Slot; SLOTS],
    deleting: bool,
    notice: String,
}

impl Session {
    fn refresh(&mut self) {
        for (i, slot) in self.slots.iter_mut().enumerate() {
            *slot = Slot::read(i);
        }
    }

    /// Texto del menú principal.
    pub fn menu(&self) -> String {
        let mut lines = vec!["WINTERBOUND".to_string(), String::new()];
        for (i, slot) in self.slots.iter().enumerate() {
            let state = match slot {
                Slot::Empty => tr("vacía: partida nueva", "empty: new game").to_string(),
                Slot::Alive(day) => {
                    format!("{} {day}", tr("continuar, día", "continue, day"))
                }
                Slot::Dead(day) => {
                    format!("{} {day}", tr("terminada en el día", "ended on day"))
                }
                Slot::Broken => tr("no compatible", "not compatible").to_string(),
            };
            lines.push(format!("{}. {state}", i + 1));
        }
        lines.push(String::new());
        lines.push(if self.deleting {
            tr(
                "¿Qué ranura quieres borrar? (1-3)   B o Esc: cancelar",
                "Which slot do you want to delete? (1-3)   B or Esc: cancel",
            )
            .into()
        } else {
            tr(
                "B: borrar una partida   L: English",
                "B: delete a game   L: Español",
            )
            .into()
        });
        lines.push(
            tr(
                "Durante la partida, Esc vuelve aquí. Se guarda sola.",
                "While playing, Esc returns here. The game saves itself.",
            )
            .into(),
        );
        lines.push(self.notice.clone());
        lines.join("\n")
    }
}

/// Guarda ya la partida en curso.
fn save_current(world: &mut World) {
    let session = world.resource::<Session>();
    let (Some(slot), seed) = (session.current, session.seed) else {
        return;
    };
    let written = save::snapshot(world, seed)
        .and_then(|save| serde_json::to_string(&save).ok())
        .is_some_and(|text| storage::store(&key(slot), &text));
    if !written {
        let message = tr("No se pudo guardar", "Could not save");
        world.write_message(Feedback(message.into()));
    }
}

/// Entra en la partida de la ranura, creando una si está vacía.
fn open_slot(world: &mut World, slot: usize) {
    let saved = storage::load(&key(slot)).and_then(|text| parse(&text));
    let seed = saved.as_ref().map_or_else(new_seed, |s| s.seed);
    let mut session = world.resource_mut::<Session>();
    session.current = Some(slot);
    session.seed = seed;
    session.notice.clear();
    save::start(world, seed, saved);
    save_current(world);
}

fn to_menu(world: &mut World) {
    save_current(world);
    let mut session = world.resource_mut::<Session>();
    session.current = None;
    session.deleting = false;
    session.notice.clear();
    session.refresh();
    world.insert_resource(Mode::Menu);
}

pub struct SessionPlugin;

impl Plugin for SessionPlugin {
    fn build(&self, app: &mut App) {
        set_english(storage::load(LANGUAGE_KEY).as_deref() == Some("en"));
        let mut session = Session::default();
        session.refresh();
        app.insert_resource(session)
            // El juego arranca en el menú.
            .insert_resource(Mode::Menu)
            .add_systems(Update, menu.before(MovementSystems))
            .add_systems(Last, autosave);
    }
}

fn menu(
    mut commands: Commands,
    mut actions: MessageReader<MenuAction>,
    mut confirms: MessageReader<RestartAction>,
    mode: Res<Mode>,
    mut open: ResMut<InventoryOpen>,
    mut session: ResMut<Session>,
) {
    let confirmed = confirms.read().count() > 0;
    let action = actions.read().last().copied();
    match (*mode, action) {
        (Mode::Menu, Some(MenuAction::Number(n))) if (1..=SLOTS as u32).contains(&n) => {
            let slot = n as usize - 1;
            if session.deleting {
                storage::remove(&key(slot));
                session.deleting = false;
                session.notice.clear();
                session.refresh();
                return;
            }
            match session.slots[slot] {
                Slot::Dead(_) => {
                    session.notice = tr(
                        "Esa partida terminó: bórrala con B",
                        "That game is over: delete it with B",
                    )
                    .into();
                }
                Slot::Broken => {
                    session.notice = tr(
                        "Partida de otra versión o dañada: bórrala con B",
                        "Old or damaged save: delete it with B",
                    )
                    .into();
                }
                _ => commands.queue(move |world: &mut World| open_slot(world, slot)),
            }
        }
        (Mode::Menu, Some(MenuAction::Delete)) => session.deleting = !session.deleting,
        (Mode::Menu, Some(MenuAction::Cancel)) => session.deleting = false,
        (Mode::Menu, Some(MenuAction::Language)) => {
            set_english(!english());
            storage::store(LANGUAGE_KEY, if english() { "en" } else { "es" });
            session.notice.clear();
        }
        (Mode::Playing, Some(MenuAction::Cancel)) => {
            if open.0 {
                open.0 = false;
            } else {
                commands.queue(to_menu);
            }
        }
        (Mode::Dead(_), _) if confirmed => commands.queue(to_menu),
        _ => {}
    }
}

/// Guarda tras cada cambio; al morir, sin esperar.
// Los parámetros y consultas de un sistema de Bevy son así de largos.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn autosave(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mode: Res<Mode>,
    clock: Res<GameClock>,
    needs: Res<Needs>,
    inventory: Res<Inventory>,
    camp: Res<Camp>,
    moved: Query<(), Or<(Changed<GridPos>, Changed<Facing>)>>,
    mut dirty: Local<bool>,
    mut waited: Local<f32>,
) {
    if *mode == Mode::Menu {
        *dirty = false;
        return;
    }
    *dirty |= mode.is_changed()
        || clock.is_changed()
        || needs.is_changed()
        || inventory.is_changed()
        || camp.is_changed()
        || !moved.is_empty();
    *waited += time.delta_secs();
    if *dirty && (*waited >= SAVE_EVERY || matches!(*mode, Mode::Dead(_))) {
        commands.queue(save_current);
        *dirty = false;
        *waited = 0.0;
    }
}
