//! Partida nueva tras la muerte: otro mundo y todo desde cero.

use bevy::prelude::*;

use crate::clock::GameClock;
use crate::crafting::Fires;
use crate::fog::Explored;
use crate::gathering::Damage;
use crate::grid::{Direction, GridPos};
use crate::input::RestartAction;
use crate::inventory::{Inventory, InventoryOpen};
use crate::movement::{world_position, Facing, MovementSystems, Player, Slide};
use crate::survival::{Mode, Needs};
use crate::worldgen::{new_world, PlayerStart};

pub struct RestartPlugin;

impl Plugin for RestartPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, restart.before(MovementSystems));
    }
}

#[allow(clippy::too_many_arguments)] // parámetros de un sistema de Bevy
fn restart(
    mut commands: Commands,
    mut actions: MessageReader<RestartAction>,
    mut mode: ResMut<Mode>,
    mut needs: ResMut<Needs>,
    mut clock: ResMut<GameClock>,
    mut inventory: ResMut<Inventory>,
    mut open: ResMut<InventoryOpen>,
    mut damage: ResMut<Damage>,
    mut explored: ResMut<Explored>,
    mut fires: ResMut<Fires>,
    mut players: Query<(Entity, &mut GridPos, &mut Facing, &mut Transform), With<Player>>,
) {
    if actions.read().count() == 0 || !matches!(*mode, Mode::Dead(_)) {
        return;
    }
    let Ok((entity, mut pos, mut facing, mut transform)) = players.single_mut() else {
        return;
    };
    let (grid, start, animals, camp) = new_world();
    commands.insert_resource(animals);
    commands.insert_resource(camp);
    *mode = Mode::Playing;
    *needs = Needs::default();
    *clock = GameClock::default();
    *inventory = Inventory::default();
    open.0 = false;
    *damage = Damage::default();
    *explored = Explored::default();
    *fires = Fires::default();
    *pos = start;
    facing.0 = Direction::Down;
    transform.translation = world_position(start).extend(transform.translation.z);
    commands.entity(entity).remove::<Slide>();
    commands.insert_resource(PlayerStart(start));
    commands.insert_resource(grid);
}
