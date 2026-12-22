# Winterbound — Instrucciones para Claude Code

Este repositorio contiene el videojuego Winterbound (nombre de código;
nombre definitivo pendiente). Antes de implementar o modificar
cualquier funcionalidad, consulta en este orden:

1. `winterbound-three-documents/01_WINTERBOUND_MASTER_SPEC.txt` —
   fuente única de verdad del diseño. Todo lo marcado CONFIRMADO está
   aprobado; todo lo marcado POR DEFINIR o PROPUESTA PENDIENTE requiere
   preguntar al usuario antes de implementarlo. No inferir decisiones
   de diseño.
2. `winterbound-three-documents/02_WINTERBOUND_PHASES.txt` — backlog de
   fases. No define diseño, solo organiza el trabajo.
3. `winterbound-three-documents/03_WINTERBOUND_PHASE_LOG.txt` —
   registro de avance. Actualízalo al empezar, pausar o cerrar una
   fase, y registra ahí cualquier decisión de diseño nueva que también
   debas reflejar primero en el documento principal.

## Stack técnico confirmado

- Lenguaje: Rust, canal stable (sin fijar versión).
- Desarrollo en macOS y Windows (en Windows, toolchain MSVC).
- Motor: Bevy.
- Plataformas objetivo: Web (prioridad inicial), Android (fase
  futura). No hay build nativo de escritorio como objetivo de
  distribución.
- Build web: `trunk` (wasm32-unknown-unknown).

## Reglas de trabajo

- No conviertas ejemplos, valores provisionales o sugerencias en
  requisitos confirmados.
- Si falta una definición necesaria para implementar algo, pregunta al
  usuario; no inventes el valor.
- Si el usuario aprueba un cambio de diseño, actualiza primero
  `01_WINTERBOUND_MASTER_SPEC.txt`, y después ajusta el backlog de
  `02_WINTERBOUND_PHASES.txt` si corresponde.
