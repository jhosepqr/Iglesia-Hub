# Iglesia Hub: plan maestro de migración a Rust (v1, 28/11/2026)

La [hoja de ruta de paridad funcional](PARIDAD.md) vincula las funciones de FreeShow con entregas pendientes de backend, frontend y verificación.

Repo: https://github.com/jhosepqr/Iglesia-Hub (FreeShow, GPL-3.0)
Hoy: src/electron (motor Node: data, output, audio, ndi, blackmagic, capture, streaming, timecode, contentProviders, cloud, ai, IPC, servers), src/frontend (Svelte, ~590 componentes), src/server (remote, stage, controller, cam, output_stream: web apps servidas por express + socket.io), src/types (modelos: Show, Bible, Scripture, Projects, Output, Stage, Audio, Settings, Save...).
Deps nativas clave: better-sqlite3, grandiose (NDI), macadam (Blackmagic), openmediatransport, sharp, libltc-wrapper, jzz (MIDI), osc-js, mdb-reader, word-extractor, yauzl/yazl, mp4box, music-metadata, socket.io/ws/express, bonjour, electron-store, electron-updater.

## Flujo de trabajo (bucle continuo)
- Rama de integración `rust-migration` (crear desde main). main NO se toca: el merge a main lo autoriza solo Antony.
- Cada tarea = 1 PR chico contra `rust-migration`, rama `rust/<etapa>-<tema>`. Agentes de Cursor: grok-4.7, reasoning_effort xhigh.
- Ciclo por PR: autor abre PR -> QA corre/agrega tests -> Revisor Senior comenta (bloqueante/importante/menor) -> autor corrige -> Juez da veredicto. Con APROBADO + CI verde, el Juez mergea a `rust-migration` (squash). Nunca a main.
- Al cerrar un PR, el autor toma el siguiente ítem de su etapa sin esperar instrucciones. Si se queda sin ítems, ayuda a la etapa siguiente o a QA.
- Bloqueos o desacuerdos: se postean en el grupo; Juez resuelve; si no, Nikao CEO decide. Opus 5.5 (Orquestador, effort medium) solo lo pide Nikao CEO para algo urgente.
- Al final de cada etapa, el Juez postea un resumen de cierre (PRs, tests, métricas) para que Nikao CEO le reporte a Antony.
- Nadie escribe a Antony directo. Nada de deploy ni releases públicas.

## Reglas técnicas
- rustc 1.100.1 (fijado en rust-toolchain.toml), edition 2024, workspace en `/crates`, `cargo fmt`, `cargo clippy -D warnings`, `cargo test` y `cargo deny` en CI (GitHub Actions, windows-latest + ubuntu-latest).
- Cero `unsafe` salvo FFI documentado en crates `*-sys` aislados.
- Errores con `thiserror` (libs) y `anyhow` (bin). Logs con `tracing`.
- Async con `tokio`; estado del motor en un actor único (`tokio::sync::mpsc` + `broadcast` para eventos). Nada de `Arc<Mutex>` compartido con la UI: la UI manda comandos y escucha eventos.
- Serde con `#[serde(default)]` y campos desconocidos preservados (`flatten` a `serde_json::Value`) para no perder datos de FreeShow al reescribir archivos.
- Compatibilidad: el motor Rust lee y escribe los mismos archivos y carpetas que FreeShow (shows `.show`, projects, settings, biblias). Golden files obligatorios.
- Rutas: `camino`/`dunce`, soporte largo de Windows, Unicode, unidades de red.
- Mantener LICENSE GPL-3.0 y créditos a FreeShow/ChurchApps en README y en "Acerca de".

## Crates (propuesta base, Backend puede ajustarla en ARCHITECTURE.md)
- `ih-model`: tipos de src/types (Show, Slide, Item, Bible, Project, Output, Stage, Settings) + serde compatibles.
- `ih-store`: lectura/escritura de datos de usuario, migraciones de formato, backups, SQLite (`rusqlite`).
- `ih-core`: actor del motor: estado, comandos, eventos, historial undo/redo.
- `ih-import`: conversores (ProPresenter, EasyWorship .mdb, OpenLP, PowerPoint/Word texto, ChordPro, txt, biblias XML/OSIS/Zefania/JSON).
- `ih-bible`: búsqueda y referencias de escrituras.
- `ih-render`: composición de slides (texto, imágenes, transiciones) con `wgpu`; layout de texto con `cosmic-text`/`parley`.
- `ih-media`: video/audio (FFmpeg vía `ffmpeg-next` o GStreamer; decidir en Etapa 0), thumbnails (`image`).
- `ih-output`: ventanas de salida multipantalla, hot-plug de monitores, NDI (`ndi-sdk` FFI), Blackmagic (DeckLink SDK FFI), OMT.
- `ih-audio`: playback, niveles, ruteo (`cpal`).
- `ih-net`: servidor remote/stage/controller (`axum` + WebSocket), descubrimiento (`mdns-sd`), OSC (`rosc`), MIDI (`midir`), timecode LTC.
- `ih-cloud`: sync Google Drive (`reqwest`), opcional.
- `ih-app`: binario; UI GPUI (`ih-ui`), updater, tray, settings.

## Etapas
0. Análisis (en curso): ARCHITECTURE.md, UI.md, TESTING.md. Decidir FFmpeg vs GStreamer y GPUI vs Slint con prototipo mínimo en Windows.
1. Fundaciones: workspace, CI, `ih-model` completo + golden files de cada tipo (round-trip leer->escribir byte-equivalente semántico). `ih-store` leyendo carpeta real de FreeShow.
2. Motor núcleo: `ih-core` actor (shows, projects, slides, historial), `ih-bible`, `ih-import` (prioridad: txt, ChordPro, OpenLP, ProPresenter, EasyWorship). CLI de prueba `ih-cli` para cargar un proyecto y avanzar slides.
3. Render y salida: `ih-render` + `ih-output` (1 salida, luego multipantalla, hot-plug), transiciones básicas, stage display.
4. Medios y audio: video/imagen en salida, playlist, audio con niveles.
5. UI GPUI (Frontend lidera desde acá, prototipa desde Etapa 1): layout preview/programa/fuentes/audio, editor de shows, biblia, proyectos, settings. Estilo vMix simplificado y espaciado.
6. Red e integraciones: remote/stage/controller web (se pueden reusar los frontends web de src/server servidos por axum en una primera vuelta), OSC, MIDI, NDI, Blackmagic, OMT, timecode, streaming/captura.
7. Paridad y release: comparación funcional contra FreeShow, métricas (RAM, arranque en frío, CPU en vivo), instalador Windows (MSI/WiX), updater, eliminación de Electron/Svelte/TS.

Definición de "terminado": app 100% Rust en Windows que abre la carpeta de datos actual sin pérdidas, presenta canciones/biblia/medios en varias salidas, con remote y stage funcionando, tests verdes, y métricas mejores que FreeShow (objetivo: < 300 MB RAM en uso típico, arranque < 1,5 s).

## Estado de la rama de trabajo

La revisión `d4e24ea3` pasó el CI general en Windows, Linux y macOS.
En Linux pasaron 344 pruebas y se verificó el control de una lista de
medios desde el selector hasta la previa y el programa.
El flujo de Windows x64 verificó el ZIP, la instalación, el arranque y
la desinstalación del MSI y la reproducción con un dispositivo de audio
virtual. [CI general](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46557581057) · [Paquetes de Windows](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46557580947)

| Etapa | Evidencia en la rama de trabajo | Pendiente |
| --- | --- | --- |
| Datos y núcleo | Lectura de la carpeta FreeShow, proyectos, biblioteca SQLite, edición y guardado de texto, consulta bíblica e importación de TXT, ChordPro, OpenLyrics, OpenLP, letras de ProPresenter 4–6 y letras y metadatos de EasyWorship por ID | Ampliación de la cobertura de formatos |
| Proyección y medios | Texto, imágenes y video en dos salidas virtuales en Linux. Pista de video y sonido verificados en CI de Windows con salida virtual. Volumen, silencio y medidor estéreo de pista en vivo. Lista de medios locales con lectura y guardado M3U | Desconexión de monitores y latencia audiovisual con equipo físico en Windows. Captura de micrófono y ambiente |
| Consola y red | Vista previa, programa, selección de arreglos, editor y biblioteca. Control web y vista de escenario verificados en red privada. Comandos OSC locales y entrada MIDI básica en Windows | Ajustes avanzados, prueba con un controlador MIDI físico, integraciones NDI/Blackmagic, timecode y captura |
| Distribución | ZIP y MSI x64 probados en CI. Medición de tiempo hasta detectar la ventana y memoria residente al arrancar | Comparación con FreeShow bajo carga, firma y actualización automática. Integración por PR a `rust-migration` |

La [guía de Windows](WINDOWS-PORTABLE.md) contiene la prueba con dos pantallas
y un altavoz. Las mediciones de CI usan un proyecto pequeño y sirven como
referencia de arranque antes de medir una sesión real.

## Responsables
- Backend: Etapas 1, 2, 3 (render/salida), 4, 6.
- Frontend: Etapa 5 y prototipos desde Etapa 1; consume solo la API de `ih-core`.
- QA: golden files, tests de regresión/propiedad/fuzz por PR, benchmarks de RAM y arranque desde Etapa 3, checklist de paridad en Etapa 7.
- Revisor Senior: revisa todos los PRs; mantiene un BUGS.md con riesgos abiertos.
- Juez: veredictos, merge a `rust-migration`, resumen de cierre por etapa.

## Comparación funcional de la consola

| Flujo | Implementación de FreeShow | Implementación en Rust y trabajo pendiente |
| --- | --- | --- |
| Ensayar y enviar un video | [Video.svelte](../../src/frontend/components/media/Video.svelte), [Preview.svelte](../../src/frontend/components/output/preview/Preview.svelte) y [VideoSlider.svelte](../../src/frontend/components/output/VideoSlider.svelte) | [Previa de video](../../crates/ih-ui/src/view/preview.rs) y [decodificador](../../crates/ih-media/src/lib.rs). El operador obtiene el primer cuadro, reproduce, pausa y recorre la línea de tiempo en silencio. Programa inicia desde el principio. Quedan los bucles, subtítulos y ajustes de reproducción avanzados. |
| Operar pantallas | [MultiOutputs.svelte](../../src/frontend/components/output/preview/MultiOutputs.svelte), [ClearButtons.svelte](../../src/frontend/components/output/preview/ClearButtons.svelte) y [output.ts](../../src/frontend/components/helpers/output.ts) | [Consola y proyección](../../crates/ih-ui/src/view.rs). Enviar en vivo proyecta a pantalla completa cuando hay un único monitor adicional y mantiene Programa en la consola cuando solo hay una pantalla. Pantallas concentra la elección de monitor y las salidas adicionales. Quedan los perfiles persistentes, la limpieza por capas y los dispositivos de salida especializados. |
| Organizar fuentes y elegir diapositivas | [MediaGrid.svelte](../../src/frontend/components/drawer/media/MediaGrid.svelte), [Folder.svelte](../../src/frontend/components/drawer/media/Folder.svelte) y [Show.svelte](../../src/frontend/components/show/Show.svelte) | [Medios locales](../../crates/ih-ui/src/view/media.rs) y [consola](../../crates/ih-ui/src/view.rs). Los archivos se agrupan por carpeta durante la sesión y se pueden guardar como M3U. Al cargar una presentación aparecen sus diapositivas para elegir cuál preparar. Quedan el catálogo persistente, las carpetas anidadas y los proveedores de medios. |
| Ajustar sonido | [AudioMixers.svelte](../../src/frontend/components/drawer/audio/AudioMixers.svelte) y [AudioMixersGroup.svelte](../../src/frontend/components/drawer/audio/AudioMixersGroup.svelte) | [Control de pista](../../crates/ih-ui/src/view.rs) y [ganancia de PCM](../../crates/ih-media/src/gain.rs). El valor se aplica durante el arrastre y en Windows se lee al llenar el búfer del dispositivo. Quedan la captura, el ruteo por dispositivo, los efectos y la medición de la latencia audible en Windows. |
| Consultar Escrituras | [Scripture.svelte](../../src/frontend/components/drawer/bible/Scripture.svelte) y [scripture.ts](../../src/frontend/components/drawer/bible/scripture.ts) | [Consulta bíblica](../../crates/ih-ui/src/view/bible.rs). La Reina-Valera 1909 viene integrada. Se pueden abrir FSB y SQLite de MyBible locales o usar Biblias de una biblioteca de FreeShow. Quedan la consulta de varias versiones a la vez y los proveedores en línea. |

La pantalla inicial muestra medios y controles de programa. Las presentaciones, Biblias y opciones de pantalla aparecen cuando el operador abre su sección. La paridad general sigue el inventario de etapas anterior e incluye edición visual, escenario avanzado, captura, streaming, sincronización, integraciones y distribución.
