//! Capa de entrada abstracta: el juego consume acciones, no teclas.

use bevy::input::InputSystems;
use bevy::prelude::*;

use crate::grid::Direction;

/// Intención de moverse una casilla, venga de teclado o (a futuro) táctil.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveAction(pub Direction);

#[derive(Message, Clone, Copy, Debug)]
pub struct GatherAction;

#[derive(Message, Clone, Copy, Debug)]
pub struct ToggleInventory;

/// Disparar el arco.
#[derive(Message, Clone, Copy, Debug)]
pub struct ShootAction;

/// Menús de sueño y fabricación.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    /// Abrir o cerrar la pregunta de cuántas horas dormir.
    Sleep,
    /// Abrir o cerrar la lista de recetas.
    Craft,
    /// Abrir o cerrar el panel de la choza.
    Camp,
    /// Abrir o cerrar la lista de comidas que se cocinan.
    Cook,
    /// Borrar una partida (en el menú).
    Delete,
    /// Cambiar de idioma (en el menú).
    Language,
    Cancel,
    Number(u32),
}

/// Volver al menú tras morir.
#[derive(Message, Clone, Copy, Debug)]
pub struct RestartAction;

/// Teclas 1-9 y 0 (la décima), en la fila de números y en el teclado numérico.
const DIGIT_KEYS: [[KeyCode; 2]; 10] = [
    [KeyCode::Digit1, KeyCode::Numpad1],
    [KeyCode::Digit2, KeyCode::Numpad2],
    [KeyCode::Digit3, KeyCode::Numpad3],
    [KeyCode::Digit4, KeyCode::Numpad4],
    [KeyCode::Digit5, KeyCode::Numpad5],
    [KeyCode::Digit6, KeyCode::Numpad6],
    [KeyCode::Digit7, KeyCode::Numpad7],
    [KeyCode::Digit8, KeyCode::Numpad8],
    [KeyCode::Digit9, KeyCode::Numpad9],
    [KeyCode::Digit0, KeyCode::Numpad0],
];

const ARROW_KEYS: [(KeyCode, Direction); 4] = [
    (KeyCode::ArrowUp, Direction::Up),
    (KeyCode::ArrowDown, Direction::Down),
    (KeyCode::ArrowLeft, Direction::Left),
    (KeyCode::ArrowRight, Direction::Right),
];

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<MoveAction>()
            .add_message::<GatherAction>()
            .add_message::<ToggleInventory>()
            .add_message::<ShootAction>()
            .add_message::<MenuAction>()
            .add_message::<RestartAction>()
            .add_systems(
                PreUpdate,
                (read_keyboard, read_survival_keys).after(InputSystems),
            );
    }
}

/// Un paso por pulsación: mantener la flecha no repite.
fn read_keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    mut moves: MessageWriter<MoveAction>,
    mut gathers: MessageWriter<GatherAction>,
    mut toggles: MessageWriter<ToggleInventory>,
) {
    if let Some((_, direction)) = ARROW_KEYS.iter().find(|(key, _)| keys.just_pressed(*key)) {
        moves.write(MoveAction(*direction));
    }
    if keys.just_pressed(KeyCode::KeyE) {
        gathers.write(GatherAction);
    }
    if keys.just_pressed(KeyCode::KeyI) {
        toggles.write(ToggleInventory);
    }
}

fn read_survival_keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut menus: MessageWriter<MenuAction>,
    mut restarts: MessageWriter<RestartAction>,
    mut shots: MessageWriter<ShootAction>,
) {
    if keys.just_pressed(KeyCode::KeyC) {
        menus.write(MenuAction::Cook);
    }
    if keys.just_pressed(KeyCode::KeyR) {
        shots.write(ShootAction);
    }
    if keys.just_pressed(KeyCode::KeyZ) {
        menus.write(MenuAction::Sleep);
    }
    if keys.just_pressed(KeyCode::KeyB) {
        menus.write(MenuAction::Delete);
    }
    if keys.just_pressed(KeyCode::KeyL) {
        menus.write(MenuAction::Language);
    }
    if keys.just_pressed(KeyCode::KeyG) {
        menus.write(MenuAction::Camp);
    }
    if keys.just_pressed(KeyCode::KeyF) {
        menus.write(MenuAction::Craft);
    }
    if keys.just_pressed(KeyCode::Escape) {
        menus.write(MenuAction::Cancel);
    }
    if let Some(number) = (1..)
        .zip(DIGIT_KEYS)
        .find(|(_, pair)| pair.iter().any(|&key| keys.just_pressed(key)))
        .map(|(number, _)| number)
    {
        menus.write(MenuAction::Number(number));
    }
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter) {
        restarts.write(RestartAction);
    }
}
