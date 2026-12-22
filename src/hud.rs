//! Información en pantalla.

use bevy::prelude::*;

use crate::clock::{ClockSystems, GameClock};

/// Fira Mono completa (licencia en `assets/fonts/OFL.txt`): la fuente por
/// defecto de Bevy no incluye acentos.
const FONT: &[u8] = include_bytes!("../assets/fonts/FiraMono-Regular.ttf");

#[derive(Component)]
struct ClockText;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_clock)
            .add_systems(Update, update_clock.after(ClockSystems));
    }
}

fn spawn_clock(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    commands.spawn((
        ClockText,
        Text::default(),
        TextFont {
            font: fonts.add(Font::from_bytes(FONT.to_vec())).into(),
            font_size: FontSize::Px(24.0),
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            top: px(12),
            left: px(12),
            ..default()
        },
    ));
}

fn update_clock(clock: Res<GameClock>, mut texts: Query<&mut Text, With<ClockText>>) {
    for mut text in &mut texts {
        let label = clock.label();
        if text.0 != label {
            text.0 = label;
        }
    }
}
