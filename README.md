# Winterbound

Nombre de código del proyecto (nombre definitivo pendiente — ver
`winterbound-three-documents/01_WINTERBOUND_MASTER_SPEC.txt`).

Videojuego de supervivencia 2D en Rust + Bevy. La especificación
completa del juego vive en `winterbound-three-documents/`; ese
directorio es la fuente de verdad del diseño, no este README.

Las imágenes del juego van en `assets/sprites/` (ver su README).

## Requisitos

- Rust canal stable, instalado vía [rustup](https://rustup.rs). En
  Windows, toolchain `stable-x86_64-pc-windows-msvc`.
- Target `wasm32-unknown-unknown` (`rustup target add wasm32-unknown-unknown`).
- [Trunk](https://trunkrs.dev/) para builds/servidor de desarrollo Web
  (`cargo install trunk`).
- En Windows: Visual Studio Build Tools (componente C++ / MSVC).
- En macOS: Command Line Tools de Xcode (`xcode-select --install`).

## Comandos

- Ejecutar nativo (desarrollo rápido en macOS o Windows): `cargo run`
- Compilar: `cargo build`
- Formatear: `cargo fmt`
- Lint: `cargo clippy`
- Ejecutar pruebas: `cargo test`
- Servir en el navegador (Web, destino de distribución): `trunk serve --open`
- Build de producción Web: `trunk build --release`
