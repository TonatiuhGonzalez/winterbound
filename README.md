# Winterbound

Nombre de código del proyecto (nombre definitivo pendiente — ver
`winterbound-three-documents/01_WINTERBOUND_MASTER_SPEC.txt`).

Videojuego de supervivencia 2D en Rust + Bevy. La especificación
completa del juego vive en `winterbound-three-documents/`; ese
directorio es la fuente de verdad del diseño, no este README.

## Requisitos

- Rust (toolchain `stable-x86_64-pc-windows-msvc`), instalado vía
  [rustup](https://rustup.rs).
- Target `wasm32-unknown-unknown` (`rustup target add wasm32-unknown-unknown`).
- [Trunk](https://trunkrs.dev/) para builds/servidor de desarrollo Web
  (`cargo install trunk`).
- Visual Studio Build Tools (componente C++ / MSVC).

## Comandos

- Ejecutar nativo (desarrollo rápido en Windows): `cargo run`
- Compilar: `cargo build`
- Formatear: `cargo fmt`
- Lint: `cargo clippy`
- Ejecutar pruebas: `cargo test`
- Servir en el navegador (Web, destino de distribución): `trunk serve --open`
- Build de producción Web: `trunk build --release`
