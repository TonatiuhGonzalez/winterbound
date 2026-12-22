//! Capa de entrada abstracta: el juego consume acciones, no teclas.

use bevy::input::InputSystems;
use bevy::prelude::*;

use crate::grid::Direction;

/// Intención de moverse una casilla, venga de teclado o (a futuro) táctil.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveAction(pub Direction);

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
            .add_systems(PreUpdate, read_keyboard.after(InputSystems));
    }
}

/// Un paso por pulsación: mantener la flecha no repite.
fn read_keyboard(keys: Res<ButtonInput<KeyCode>>, mut actions: MessageWriter<MoveAction>) {
    if let Some((_, direction)) = ARROW_KEYS.iter().find(|(key, _)| keys.just_pressed(*key)) {
        actions.write(MoveAction(*direction));
    }
}
