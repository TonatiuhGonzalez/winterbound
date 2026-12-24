//! Movimiento del jugador: la posición lógica cambia al instante y el
//! deslizamiento es solo visual.

use std::time::Duration;

use bevy::prelude::*;

use crate::animals::Animals;
use crate::clock::TimeSpent;
use crate::grid::{Direction, Grid, GridPos};
use crate::input::MoveAction;
use crate::inventory::InventoryOpen;
use crate::survival::{Mode, Needs};

pub const TILE_SIZE: f32 = 16.0;
/// Moverse una casilla cuesta 10 minutos de juego.
const MOVE_MINUTES: u32 = 10;
const SLIDE_DURATION: Duration = Duration::from_millis(100);

#[derive(Component)]
pub struct Player;

/// Hacia dónde mira el jugador: la última flecha pulsada.
#[derive(Component, Clone, Copy, Debug)]
pub struct Facing(pub Direction);

#[derive(Component)]
pub struct Slide {
    from: Vec2,
    to: Vec2,
    timer: Timer,
}

pub fn world_position(pos: GridPos) -> Vec2 {
    Vec2::new(pos.x as f32, pos.y as f32) * TILE_SIZE
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct MovementSystems;

pub struct MovementPlugin;

impl Plugin for MovementPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InventoryOpen>()
            .init_resource::<Mode>()
            .init_resource::<Needs>()
            .init_resource::<Animals>()
            .add_message::<TimeSpent>()
            .add_systems(Update, (start_moves, slide).chain().in_set(MovementSystems));
    }
}

/// Mientras dura un deslizamiento se descartan las pulsaciones nuevas.
#[allow(clippy::too_many_arguments)] // parámetros de un sistema de Bevy
fn start_moves(
    mut commands: Commands,
    mut actions: MessageReader<MoveAction>,
    mut time_spent: MessageWriter<TimeSpent>,
    grid: Res<Grid>,
    animals: Res<Animals>,
    open: Res<InventoryOpen>,
    mode: Res<Mode>,
    mut needs: ResMut<Needs>,
    mut players: Query<(Entity, &mut GridPos, &mut Facing, Has<Slide>), With<Player>>,
) {
    let action = actions.read().last().copied();
    let Ok((entity, mut pos, mut facing, sliding)) = players.single_mut() else {
        return;
    };
    let Some(MoveAction(direction)) = action else {
        return;
    };
    if sliding || open.0 || *mode != Mode::Playing {
        return;
    }
    facing.0 = direction;
    let target = pos.step(direction);
    if !grid.is_walkable(target) || animals.occupies(target) {
        return;
    }
    commands.entity(entity).insert(Slide {
        from: world_position(*pos),
        to: world_position(target),
        timer: Timer::new(SLIDE_DURATION, TimerMode::Once),
    });
    *pos = target;
    time_spent.write(TimeSpent(needs.walk(MOVE_MINUTES)));
}

fn slide(
    mut commands: Commands,
    time: Res<Time>,
    mut sliding: Query<(Entity, &mut Transform, &mut Slide)>,
) {
    for (entity, mut transform, mut slide) in &mut sliding {
        slide.timer.tick(time.delta());
        let position = slide.from.lerp(slide.to, slide.timer.fraction());
        transform.translation = position.extend(transform.translation.z);
        if slide.timer.is_finished() {
            commands.entity(entity).remove::<Slide>();
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::time::TimeUpdateStrategy;

    use super::*;
    use crate::grid::Tile;

    fn app_with_player(start: GridPos) -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, MovementPlugin))
            .add_message::<MoveAction>()
            .insert_resource(Grid::filled(5, 5, Tile::PLAIN))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                20,
            )));
        let player = app
            .world_mut()
            .spawn((Player, Facing(Direction::Down), start, Transform::default()))
            .id();
        app.update();
        (app, player)
    }

    fn press(app: &mut App, direction: Direction) {
        app.world_mut().write_message(MoveAction(direction));
        app.update();
    }

    #[test]
    fn logical_position_changes_before_the_slide_ends() {
        let (mut app, player) = app_with_player(GridPos { x: 1, y: 1 });
        press(&mut app, Direction::Right);
        assert_eq!(
            app.world().get::<GridPos>(player),
            Some(&GridPos { x: 2, y: 1 })
        );
        let x = app.world().get::<Transform>(player).unwrap().translation.x;
        assert!(x < 2.0 * TILE_SIZE);
        for _ in 0..5 {
            app.update();
        }
        let x = app.world().get::<Transform>(player).unwrap().translation.x;
        assert_eq!(x, 2.0 * TILE_SIZE);
    }

    #[test]
    fn presses_during_a_slide_are_ignored() {
        let (mut app, player) = app_with_player(GridPos { x: 1, y: 1 });
        press(&mut app, Direction::Right);
        press(&mut app, Direction::Right);
        assert_eq!(
            app.world().get::<GridPos>(player),
            Some(&GridPos { x: 2, y: 1 })
        );
    }

    #[test]
    fn only_successful_moves_spend_time() {
        let (mut app, _) = app_with_player(GridPos { x: 0, y: 0 });
        press(&mut app, Direction::Left);
        assert!(app.world().resource::<Messages<TimeSpent>>().is_empty());
        press(&mut app, Direction::Right);
        assert_eq!(app.world().resource::<Messages<TimeSpent>>().len(), 1);
    }

    #[test]
    fn blocked_tiles_stop_the_player() {
        let (mut app, player) = app_with_player(GridPos { x: 0, y: 0 });
        press(&mut app, Direction::Left);
        assert_eq!(
            app.world().get::<GridPos>(player),
            Some(&GridPos { x: 0, y: 0 })
        );
    }
}
