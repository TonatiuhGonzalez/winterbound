//! Información en pantalla.

use bevy::prelude::*;

use crate::camp::{Camp, MealReport};
use crate::clock::{ClockSystems, GameClock};
use crate::crafting::Fires;
use crate::crafting::Recipe;
use crate::fishing::Angling;
use crate::gathering::Feedback;
use crate::grid::{Grid, GridPos};
use crate::i18n::tr;
use crate::inventory::{Inventory, InventoryOpen, Item};
use crate::movement::Player;
use crate::session::Session;
use crate::survival::{by_the_hearth, degrees, warming_forecast, Mode, Needs, SurvivalSystems};

/// Fira Mono completa (licencia en `assets/fonts/OFL.txt`): la fuente por
/// defecto de Bevy no incluye acentos.
const FONT: &[u8] = include_bytes!("../assets/fonts/FiraMono-Regular.ttf");

/// Segundos reales que dura un aviso en pantalla.
const FEEDBACK_SECONDS: f32 = 2.0;

/// Ayuda fija de teclas al pie de la pantalla.
fn controls() -> &'static str {
    tr(
        "Flechas: moverse   E: recolectar/golpear/usar   R: disparar   F: fabricar   Z: dormir   I: inventario   G: choza\n\
         C: cocinar   1-9 y 0: elegir   Esc: cancelar o menú   Enter: menú al morir",
        "Arrows: move   E: gather/hit/use   R: shoot   F: craft   Z: sleep   I: inventory   G: shelter\n\
         C: cook   1-9 and 0: choose   Esc: cancel or menu   Enter: menu when dead",
    )
}

#[derive(Component)]
struct HelpText;

#[derive(Component)]
struct ClockText;

#[derive(Component)]
struct FeedbackText(Timer);

#[derive(Component)]
struct InventoryPanel;

#[derive(Component)]
struct NeedsText;

/// Pantalla central: pregunta de sueño y fin de partida.
#[derive(Component)]
struct Overlay;

#[derive(Component)]
struct OverlayText;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_hud).add_systems(
            Update,
            (
                update_clock.after(ClockSystems),
                update_feedback.after(SurvivalSystems),
                update_inventory.after(SurvivalSystems),
                update_needs.after(SurvivalSystems),
                update_overlay.after(SurvivalSystems),
                update_help,
            ),
        );
    }
}

fn spawn_hud(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    let font = fonts.add(Font::from_bytes(FONT.to_vec()));
    let text_font = |size| TextFont {
        font: font.clone().into(),
        font_size: FontSize::Px(size),
        ..default()
    };
    let corner = |top: Val, bottom: Val| Node {
        position_type: PositionType::Absolute,
        top,
        bottom,
        left: px(12),
        ..default()
    };
    commands.spawn((
        ClockText,
        Text::default(),
        text_font(24.0),
        corner(px(12), Val::Auto),
    ));
    commands.spawn((
        NeedsText,
        Text::default(),
        text_font(20.0),
        corner(px(44), Val::Auto),
    ));
    commands.spawn((
        Overlay,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::NONE),
        GlobalZIndex(1),
        Visibility::Hidden,
        children![(OverlayText, Text::default(), text_font(24.0))],
    ));
    commands.spawn((
        FeedbackText(Timer::from_seconds(FEEDBACK_SECONDS, TimerMode::Once)),
        Text::default(),
        text_font(20.0),
        // Por encima de la ayuda aunque esta ocupe tres líneas.
        corner(Val::Auto, px(84)),
    ));
    commands.spawn((
        HelpText,
        Text::default(),
        text_font(16.0),
        Node {
            padding: UiRect::axes(px(8), px(4)),
            ..corner(Val::Auto, px(8))
        },
        BackgroundColor(Color::srgba(0.05, 0.05, 0.08, 0.85)),
    ));
    commands.spawn((
        InventoryPanel,
        Text::default(),
        text_font(20.0),
        Node {
            position_type: PositionType::Absolute,
            top: px(12),
            right: px(12),
            padding: UiRect::all(px(16)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.05, 0.05, 0.08, 0.92)),
        Visibility::Hidden,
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

fn update_feedback(
    time: Res<Time>,
    mut messages: MessageReader<Feedback>,
    mut texts: Query<(&mut Text, &mut FeedbackText)>,
) {
    let latest = messages.read().last();
    for (mut text, mut feedback) in &mut texts {
        if let Some(Feedback(message)) = latest {
            text.0 = message.clone();
            feedback.0.reset();
        } else if feedback.0.tick(time.delta()).just_finished() {
            text.0.clear();
        }
    }
}

fn update_inventory(
    open: Res<InventoryOpen>,
    inventory: Res<Inventory>,
    mut panels: Query<(&mut Text, &mut Visibility), With<InventoryPanel>>,
) {
    for (mut text, mut visibility) in &mut panels {
        visibility.set_if_neq(if open.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let summary = inventory.summary();
        if text.0 != summary {
            text.0 = summary;
        }
    }
}

fn update_needs(needs: Res<Needs>, mut texts: Query<&mut Text, With<NeedsText>>) {
    let label = format!(
        "{} {}  {} {}  {} {}",
        tr("Salud", "Health"),
        needs.health(),
        tr("Temp.", "Temp."),
        degrees(needs.temperature()),
        tr("Hambre", "Hunger"),
        needs.hunger()
    );
    for mut text in &mut texts {
        if text.0 != label {
            text.0 = label.clone();
        }
    }
}

#[allow(clippy::too_many_arguments)] // parámetros de un sistema de Bevy
fn update_overlay(
    mode: Res<Mode>,
    needs: Res<Needs>,
    inventory: Res<Inventory>,
    camp: Res<Camp>,
    report: Res<MealReport>,
    angling: Res<Angling>,
    session: Res<Session>,
    mut overlays: Query<(&mut Visibility, &mut BackgroundColor), With<Overlay>>,
    mut texts: Query<&mut Text, With<OverlayText>>,
    clock: Res<GameClock>,
    grid: Res<Grid>,
    fires: Res<Fires>,
    players: Query<&GridPos, With<Player>>,
) {
    let (content, darkness) = match *mode {
        Mode::Playing => (String::new(), 0.0),
        Mode::Menu => (session.menu(), 1.0),
        Mode::Camp(home) => (camp.panel(home), 0.85),
        Mode::Chest => (camp.chest_panel(), 0.85),
        Mode::Meal => (
            format!(
                "{}\n\n{}",
                report.0,
                tr("Enter, E o Esc: continuar", "Enter, E or Esc: continue")
            ),
            0.9,
        ),
        Mode::Fishing => (
            format!(
                "{}\n\n{}\n\n{}",
                tr("Pesca", "Fishing"),
                angling.result,
                tr("E: pescar   Esc: cancelar", "E: fish   Esc: cancel")
            ),
            0.5,
        ),
        Mode::Cooking => {
            let lines: Vec<String> = Recipe::COOKING
                .iter()
                .enumerate()
                .map(|(i, recipe)| format!("{}. {}", i + 1, recipe.menu_line()))
                .collect();
            let content = format!(
                "{}\n\n{}\n\n{}",
                tr("Cocinar", "Cook"),
                lines.join("\n"),
                tr("C o Esc: cerrar", "C or Esc: close")
            );
            (content, 0.85)
        }
        Mode::Crafting(page) => {
            let (title, recipes, other): (_, &[Recipe], _) = if page == 0 {
                (
                    tr("Construir", "Build"),
                    &Recipe::BUILDINGS,
                    tr("0: objetos", "0: items"),
                )
            } else {
                (
                    tr("Fabricar objetos", "Craft items"),
                    &Recipe::OBJECTS,
                    tr("0: construir", "0: build"),
                )
            };
            let lines: Vec<String> = recipes
                .iter()
                .enumerate()
                .map(|(i, recipe)| format!("{}. {}", i + 1, recipe.menu_line()))
                .collect();
            let content = format!(
                "{title}\n\n{}\n\n{other}   {}",
                lines.join("\n"),
                tr("F o Esc: cerrar", "F or Esc: close")
            );
            (content, 0.85)
        }
        Mode::ChoosingSleep => {
            let mut content = tr(
                "¿Cuántas horas quieres dormir? (1-9)\nZ o Esc: cancelar",
                "How many hours do you want to sleep? (1-9)\nZ or Esc: cancel",
            )
            .to_string();
            let minute = clock.minutes();
            if let Ok(&pos) = players.single() {
                if by_the_hearth(&grid, &fires, pos, minute) && needs.temperature() < 370 {
                    content += tr(
                        "\n\nJunto al fuego, despertarás con:",
                        "\n\nBy the fire, you will wake up at:",
                    );
                    let forecast = warming_forecast(*needs, &fires, pos, minute);
                    for (hour, &temperature) in forecast.iter().enumerate() {
                        content += &format!("\n{} h: {}", hour + 1, degrees(temperature));
                    }
                }
            }
            (content, 0.8)
        }
        Mode::Dead(cause) => {
            let lived = needs.lived();
            let resources: Vec<String> = Item::ALL
                .iter()
                .map(|&item| format!("{} {}", item.name(), inventory.count(item)))
                .collect();
            let content = format!(
                "{}\n\n{}: {}\n{}: {} {}, {} h {:02} min\n{}: {}\n\n{}",
                tr("Has muerto", "You died"),
                tr("Causa", "Cause"),
                cause.name(),
                tr("Sobreviviste", "You survived"),
                lived / (24 * 60),
                tr("días", "days"),
                lived / 60 % 24,
                lived % 60,
                tr("Recursos", "Resources"),
                resources.join(", "),
                tr("Enter: menú principal", "Enter: main menu")
            );
            (content, 0.95)
        }
    };
    for (mut visibility, mut background) in &mut overlays {
        visibility.set_if_neq(if *mode == Mode::Playing {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
        background.set_if_neq(BackgroundColor(Color::srgba(0.02, 0.02, 0.04, darkness)));
    }
    for mut text in &mut texts {
        if text.0 != content {
            text.0 = content.clone();
        }
    }
}

fn update_help(mut texts: Query<&mut Text, With<HelpText>>) {
    for mut text in &mut texts {
        if text.0 != controls() {
            text.0 = controls().into();
        }
    }
}
