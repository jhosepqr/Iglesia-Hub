# Iglesia Hub: hoja de ruta única para migrar el motor de FreeShow a Rust

Repo: https://github.com/jhosepqr/Iglesia-Hub (copia de FreeShow, GPL-3.0). Rama de integración: `rust-migration`. Nunca a `main`.
El código de FreeShow está en `src/` (electron = motor, frontend = UI Svelte, server = remote/stage, types = modelos). Objetivo: portar el comportamiento a Rust con las mismas funciones. No es una tarea de UX: no toques la UI hasta que el motor de esa rebanada pase su prueba de paridad.
Antes de empezar leé `docs/rust-migration/PLAN.md`, `ARCHITECTURE.md`, `BUGS.md` y `TESTING.md`.

## Orden cerrado (acordado en Iglesia Dev)
1. Squash de PR #11 (`ih-store`, lectura) desde la web de GitHub, y después el #10.
2. PR que copia la rama `qa/freeshow-real-folder` a `qa-fixtures/` en `rust-migration`, sin cambiar un byte (el hash del árbol tiene que seguir siendo `b4dc9e8c…`; revisar que sean datos de prueba y dejar su origen y licencia).
3. Rebanada 1, `ih-core` de solo lectura: abrir un show real, listar slides, avanzar y retroceder, mandarlo al programa. Origen: `src/frontend/components/helpers/` (`history*.ts`, `showActions.ts`, `shows.ts`, `setShow.ts`, `slides.ts`, `output.ts`, `layout.ts`), `src/frontend/show/slides.ts`, `src/electron/data/store.ts`.
4. Rebanada 2, guardado atómico de shows, proyectos y ajustes (`src/electron/data/save.ts`, `store.ts`, `backup.ts`). Leer y guardar sin cambios da el mismo resultado, y un corte a mitad de escritura no deja un show a medias.
5. Después, en orden: Biblia, proyectos, salidas y pantallas (con M49, `DisplayId` por uuid en Windows), medios y audio, importadores, servidores remote y stage, y al final NDI, Blackmagic, nube, IA y streaming.

## Reglas por PR
- Una rama `rust/<etapa>-<tema>` y un PR chico contra `rust-migration`. Cada PR cita el archivo y la línea de FreeShow que porta (por ejemplo `files.ts:1242`).
- Prueba de paridad: el resultado esperado se genera una vez corriendo la función original de FreeShow sobre `qa-fixtures` y se commitea como JSON junto al test. El test de Rust lo compara, sin necesitar Node en CI. Lectura: el hash del árbol de archivos no cambia. Escritura: leer y guardar sin cambios da archivos idénticos o JSON idéntico con los campos desconocidos conservados, y el PR dice cuál de las dos cosas prueba.
- `cargo fmt`, `cargo clippy -D warnings`, `cargo test` y `cargo deny check` en verde.
- No tocar los pins `libc =0.2.189` y `mio =1.2.4`, ni `third_party/gpui`. Nada de `cargo update` general. Única excepción: `cargo update -p sha2@0.11.2` (versión yanked), que cambia una sola línea de `Cargo.lock`.
- No renumerar los M de `BUGS.md`. Mantener `docs/rust-migration/PARIDAD.md`: función de FreeShow, archivo TS, crate Rust, estado, test. No se dice "migrado" sin esa fila con su test.
- Sin `todo!()` ni `unimplemented!()` en un módulo que se declara completo. Sin `unsafe` salvo FFI aislado. Serde con `#[serde(default)]` y campos desconocidos preservados. Mantener LICENSE y créditos a FreeShow/ChurchApps.
- Empezá cada módulo listando las funciones públicas del TypeScript que vas a portar, y recién después escribí código.

## Estado de hoy
En `rust-migration`: `ih-model` (tipos), `ih-ui` (maqueta GPUI con datos de ejemplo). Sin mergear: `ih-store` lectura (#11, #13), spike de video (#10), biblioteca de UI (#15). No existe todavía: escritura, `ih-core`, biblias, importadores, render, salidas, audio ni red.

## Módulos a migrar, en orden de prioridad
Tamaños en líneas de TypeScript, solo como referencia del esfuerzo.

| # | Crate nuevo | Origen en FreeShow | Líneas | Qué hace |
|---|---|---|---|---|
| 1 | `ih-core` (solo lectura) | `src/frontend/show/`, `src/frontend/utils/`, `src/frontend/classes/`, `src/frontend/stores.ts` | ~11k + stores | Estado del motor: shows, slides, proyectos, historial deshacer/rehacer, comandos y eventos. Es el API que usa la UI. Primero en solo lectura: abrir show, slides, Programa. |
| 2 | `ih-store` (escritura) | `src/electron/data/` | 3.7k | Guardar shows, proyectos, settings y backups sin perder datos (guardado atómico). |
| 3 | `ih-bible` | `src/frontend/converters/bible.ts`, `*Bible.ts`, y la lógica de escrituras en `src/electron/data/` | a medir | Cargar biblias, buscar por referencia y por texto. |
| 4 | `ih-import` | `src/frontend/converters/` | 10.5k | Importadores: txt, ChordPro, OpenLP, OpenSong, ProPresenter, EasyWorship (.mdb), PowerPoint, Quelea, SongBeamer, VideoPsalm, etc. |
| 5 | `ih-render` | `src/frontend/components/output`, `src/frontend/components/slide` | a medir | Componer slides (texto, imagen, transiciones) a un frame. |
| 6 | `ih-output` | `src/electron/output/`, `src/electron/utils/` (pantallas) | 3.2k + parte de 4.1k | Ventanas de salida, multipantalla, monitores que se conectan y desconectan. |
| 7 | `ih-media` + `ih-audio` | `src/electron/audio/`, `src/frontend/audio/`, `src/frontend/media/` | 6.8k | Video, imagen, miniaturas, audio con niveles. |
| 8 | `ih-net` | `src/server/` (remote 14k, stage 4.7k, controller, cam, output_stream), `src/electron/servers.ts` | ~22k | Servidores remote, stage y controller con WebSocket. En una primera vuelta se reusan los frontends web de `src/server` servidos por axum. |
| 9 | `ih-integrations` | `src/electron/ndi`, `blackmagic`, `omt`, `timecode`, `capture`, `streaming` | ~11k | NDI, Blackmagic, OMT, timecode, captura y streaming. Va al final, es lo más dependiente de hardware. |
| 10 | `ih-cloud`, `ih-ai`, `contentProviders` | `src/electron/cloud` (3.5k), `ai` (1.7k), `contentProviders` (6k) | ~11k | Sincronización con Google Drive, IA y proveedores de contenido. Opcional, después de la paridad básica. |

Estado de las filas 1 y 2: las dos ya están en curso, en ese orden. `ih-core` de solo lectura entró con el PR #19 (mergeado en `rust-migration`). El guardado atómico de `ih-store` está en el PR #20 (abierto); la cola de guardado, los backups (`src/electron/data/backup.ts`) y la limpieza de temporales quedan para un PR siguiente.

La UI en sí (`src/frontend/components`, ~126k líneas de Svelte) es del frontend y se rehace en GPUI consumiendo la API de `ih-core`. No se porta línea por línea.

## Qué NO hacer
- No pedir ni aceptar PRs que solo ajusten textos, colores o espaciado de la UI mientras `ih-core`, `ih-bible` e `ih-import` no existan.
- No dejar funciones con `todo!()` o `unimplemented!()` en un módulo que se declara completo.
- No cambiar el formato de los archivos de FreeShow.
