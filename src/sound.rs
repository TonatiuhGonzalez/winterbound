//! Efectos cortos generados por el propio juego.

use bevy::prelude::*;

use crate::survival::Mode;

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sfx {
    Hit,
    Eat,
    Death,
    Raid,
}

const RATE: u32 = 22_050;

/// Onda WAV mono de 16 bits con las muestras de `wave` (de -1 a 1).
fn wav(seconds: f32, wave: impl Fn(f32) -> f32) -> Vec<u8> {
    let samples = (seconds * RATE as f32) as u32;
    let data = samples * 2;
    let mut bytes = Vec::with_capacity(44 + data as usize);
    bytes.extend(b"RIFF");
    bytes.extend((36 + data).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes()); // PCM
    bytes.extend(1u16.to_le_bytes()); // mono
    bytes.extend(RATE.to_le_bytes());
    bytes.extend((RATE * 2).to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(data.to_le_bytes());
    for i in 0..samples {
        let t = i as f32 / RATE as f32;
        // Se apaga hacia el final para que no chasquee.
        let fade = 1.0 - t / seconds;
        let sample = (wave(t) * fade * 0.4).clamp(-1.0, 1.0);
        bytes.extend(((sample * i16::MAX as f32) as i16).to_le_bytes());
    }
    bytes
}

fn tone(frequency: f32, t: f32) -> f32 {
    (std::f32::consts::TAU * frequency * t).sin()
}

fn noise(t: f32) -> f32 {
    ((t * 12_345.678).sin() * 43_758.547).fract()
}

fn sound(sfx: Sfx) -> Vec<u8> {
    match sfx {
        Sfx::Hit => wav(0.12, |t| noise(t) * 0.6 + tone(110.0, t)),
        // Dos mordiscos.
        Sfx::Eat => wav(0.25, |t| if t % 0.12 < 0.06 { noise(t) } else { 0.0 }),
        Sfx::Death => wav(1.2, |t| tone(220.0 - 120.0 * t, t)),
        // Alarma de dos notas.
        Sfx::Raid => wav(0.8, |t| tone(if t % 0.3 < 0.15 { 660.0 } else { 440.0 }, t)),
    }
}

#[derive(Resource)]
struct Sounds(Vec<Handle<AudioSource>>);

pub struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Sfx>()
            .add_systems(Startup, load)
            .add_systems(PostUpdate, play);
    }
}

fn load(mut commands: Commands, mut sources: ResMut<Assets<AudioSource>>) {
    // En el orden de `Sfx`.
    let sounds = [Sfx::Hit, Sfx::Eat, Sfx::Death, Sfx::Raid]
        .map(|sfx| {
            sources.add(AudioSource {
                bytes: sound(sfx).into(),
            })
        })
        .to_vec();
    commands.insert_resource(Sounds(sounds));
}

fn play(
    mut commands: Commands,
    mut requests: MessageReader<Sfx>,
    mode: Res<Mode>,
    sounds: Res<Sounds>,
    mut was_dead: Local<bool>,
) {
    let dead = matches!(*mode, Mode::Dead(_));
    let died = dead && !*was_dead;
    *was_dead = dead;
    for sfx in requests.read().copied().chain(died.then_some(Sfx::Death)) {
        commands.spawn((
            AudioPlayer(sounds.0[sfx as usize].clone()),
            PlaybackSettings::DESPAWN,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_a_complete_wav() {
        for sfx in [Sfx::Hit, Sfx::Eat, Sfx::Death, Sfx::Raid] {
            let bytes = sound(sfx);
            assert_eq!(&bytes[..4], b"RIFF");
            let data = u32::from_le_bytes(bytes[40..44].try_into().unwrap());
            assert_eq!(bytes.len(), 44 + data as usize);
        }
    }
}
