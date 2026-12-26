//! Imágenes aportadas en `assets/sprites`; lo que falte se dibuja plano.

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;

/// Generado por `build.rs`.
const SPRITES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/sprites.rs"));

#[derive(Resource, Default)]
pub struct Art(HashMap<&'static str, Handle<Image>>);

impl Art {
    pub fn get(&self, name: &str) -> Option<Handle<Image>> {
        self.0.get(name).cloned()
    }
}

pub struct ArtPlugin;

impl Plugin for ArtPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Art>().add_systems(PreStartup, load);
    }
}

fn load(mut art: ResMut<Art>, mut images: ResMut<Assets<Image>>) {
    for &(name, bytes) in SPRITES {
        let image = Image::from_buffer(
            bytes,
            ImageType::Extension("png"),
            CompressedImageFormats::NONE,
            true,
            ImageSampler::nearest(),
            RenderAssetUsages::default(),
        );
        match image {
            Ok(image) => {
                art.0.insert(name, images.add(image));
            }
            Err(error) => warn!("No se pudo leer {name}.png: {error}"),
        }
    }
}
