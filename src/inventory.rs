//! Inventario con límite de peso y recursos apilables.

use crate::i18n::tr;
use bevy::prelude::*;

use crate::input::ToggleInventory;
use crate::survival::Mode;

/// Los pesos se guardan en medias unidades para evitar decimales.
const CAPACITY: u32 = 100;
const BACKPACK_CAPACITY: u32 = 160;
const MAX_STACK: u32 = 99;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Item {
    Wood,
    Stone,
    Berries,
    Coal,
    Meat,
    Hide,
    Arrow,
    CookedMeat,
    BerryBowl,
    Fish,
    CookedFish,
}

/// Una cantidad por cada `Item`.
pub type Counts = [u32; Item::ALL.len()];

/// Lee las cantidades de una partida, aunque se guardara con menos objetos.
pub fn counts<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Counts, D::Error> {
    let saved: Vec<u32> = serde::Deserialize::deserialize(deserializer)?;
    let mut counts = Counts::default();
    for (slot, value) in counts.iter_mut().zip(saved) {
        *slot = value;
    }
    Ok(counts)
}

impl Item {
    pub const ALL: [Item; 11] = [
        Item::Wood,
        Item::Stone,
        Item::Berries,
        Item::Coal,
        Item::Meat,
        Item::Hide,
        Item::Arrow,
        Item::CookedMeat,
        Item::BerryBowl,
        Item::Fish,
        Item::CookedFish,
    ];

    /// Lo que se puede comer.
    pub const FOOD: [Item; 6] = [
        Item::Meat,
        Item::Berries,
        Item::CookedMeat,
        Item::BerryBowl,
        Item::Fish,
        Item::CookedFish,
    ];

    /// Puntos de hambre que recupera.
    pub fn food(self) -> u32 {
        match self {
            Item::Berries => 5,
            Item::Meat => 15,
            Item::CookedMeat => 30,
            Item::BerryBowl => 35,
            Item::Fish => 10,
            Item::CookedFish => 25,
            _ => 0,
        }
    }

    fn half_weight(self) -> u32 {
        match self {
            Item::Wood => 4,
            Item::Stone => 6,
            Item::Berries => 1,
            Item::Coal
            | Item::Meat
            | Item::Hide
            | Item::CookedMeat
            | Item::Fish
            | Item::CookedFish => 2,
            Item::BerryBowl => 5,
            Item::Arrow => 1,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Item::Wood => tr("madera", "wood"),
            Item::Stone => tr("piedra", "stone"),
            Item::Berries => tr("bayas", "berries"),
            Item::Coal => tr("carbón", "coal"),
            Item::Meat => tr("carne", "meat"),
            Item::Hide => tr("piel", "hide"),
            Item::Arrow => tr("flechas", "arrows"),
            Item::CookedMeat => tr("carne asada", "roast meat"),
            Item::BerryBowl => tr("bowl de bayas", "berry bowl"),
            Item::Fish => tr("pez", "fish"),
            Item::CookedFish => tr("pescado asado", "roast fish"),
        }
    }
}

#[derive(Resource, Default, serde::Serialize, serde::Deserialize, Clone)]
pub struct Inventory {
    #[serde(deserialize_with = "counts")]
    counts: Counts,
    /// Las herramientas no pesan ni se rompen.
    pub axe: bool,
    pub pickaxe: bool,
    pub bow: bool,
    pub coat: bool,
    #[serde(default)]
    pub rod: bool,
    #[serde(default)]
    pub backpack: bool,
}

impl Inventory {
    pub fn count(&self, item: Item) -> u32 {
        self.counts[item as usize]
    }

    fn half_weight(&self) -> u32 {
        Item::ALL
            .iter()
            .map(|&item| self.count(item) * item.half_weight())
            .sum()
    }

    fn capacity(&self) -> u32 {
        if self.backpack {
            BACKPACK_CAPACITY
        } else {
            CAPACITY
        }
    }

    /// Añade lo que quepa y devuelve cuántas unidades entraron.
    pub fn add(&mut self, item: Item, quantity: u32) -> u32 {
        let free = self.capacity().saturating_sub(self.half_weight());
        let added = quantity.min(free / item.half_weight());
        self.counts[item as usize] += added;
        added
    }

    /// Quita una unidad; `false` si no queda ninguna.
    pub fn remove(&mut self, item: Item) -> bool {
        let count = &mut self.counts[item as usize];
        let had = *count > 0;
        *count = count.saturating_sub(1);
        had
    }

    /// Gasta unidades que se sabe que están.
    pub fn take(&mut self, item: Item, quantity: u32) {
        let count = &mut self.counts[item as usize];
        *count = count.saturating_sub(quantity);
    }

    /// Texto del panel: una línea por pila y el peso total.
    pub fn summary(&self) -> String {
        let mut lines = vec![tr("Inventario", "Inventory").to_string(), String::new()];
        for item in Item::ALL {
            let mut left = self.count(item);
            while left > 0 {
                let stack = left.min(MAX_STACK);
                lines.push(format!("{} x{stack}", item.name()));
                left -= stack;
            }
        }
        if self.axe {
            lines.push(tr("hacha", "axe").to_string());
        }
        if self.pickaxe {
            lines.push(tr("pico", "pickaxe").to_string());
        }
        if self.bow {
            lines.push(tr("arco", "bow").to_string());
        }
        if self.rod {
            lines.push(tr("caña de pescar", "fishing rod").to_string());
        }
        if self.backpack {
            lines.push(tr("mochila", "backpack").to_string());
        }
        if self.coat {
            lines.push(tr("abrigo (puesto)", "coat (worn)").to_string());
        }
        if lines.len() == 2 {
            lines.push(tr("(vacío)", "(empty)").to_string());
        }
        lines.push(String::new());
        lines.push(format!(
            "{} {} / {}",
            tr("Peso", "Weight"),
            self.half_weight() as f32 / 2.0,
            self.capacity() / 2
        ));
        lines.join("\n")
    }
}

/// Con el panel abierto el jugador no actúa y el tiempo no avanza.
#[derive(Resource, Default)]
pub struct InventoryOpen(pub bool);

pub struct InventoryPlugin;

impl Plugin for InventoryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Inventory>()
            .init_resource::<InventoryOpen>()
            .init_resource::<Mode>()
            .add_systems(PreUpdate, toggle.after(bevy::input::InputSystems));
    }
}

fn toggle(
    mut actions: MessageReader<ToggleInventory>,
    mode: Res<Mode>,
    mut open: ResMut<InventoryOpen>,
) {
    for _ in actions.read() {
        if *mode == Mode::Playing {
            open.0 = !open.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_what_fits() {
        let mut inventory = Inventory::default();
        assert_eq!(inventory.add(Item::Wood, 23), 23);
        assert_eq!(inventory.add(Item::Wood, 5), 2);
        assert_eq!(inventory.count(Item::Wood), 25);
        assert_eq!(inventory.add(Item::Berries, 3), 0);
    }

    #[test]
    fn stacks_split_at_ninety_nine() {
        let mut inventory = Inventory::default();
        inventory.add(Item::Berries, 100);
        let summary = inventory.summary();
        assert!(summary.contains("bayas x99\nbayas x1\n"));
        assert!(summary.ends_with("Peso 50 / 50"));
    }
}
