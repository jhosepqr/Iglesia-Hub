# Spike de video en GPUI

Decodificar un clip y mostrarlo en una ventana GPUI, en `windows-latest`, midiendo los frames que el buzón pisa. No es el binario de producto. No habla con el motor. No se mergea solo: el PR es draft contra `rust-migration`.

Iglesia Hub es una copia de FreeShow (ChurchApps), GPL-3.0-only. No se toca `LICENSE`. GPUI es Apache-2.0, Zed Industries, pin `69e2130295c2649963eb639fc70b4f2ee8ea1624` (tag `gpui-v0.2.2`). El código de este spike está en `crates/ih-video-spike`.

El hueco que cierra está en la propuesta de Frontend ([PR #9](https://github.com/jhosepqr/Iglesia-Hub/pull/9), `docs/rust-migration/UI.md` §8.7 pregunta 2): en este pin, en Windows, no hay textura externa para el video. Esta nota mide el único camino que el pin sí tiene para subir pixels, y deja la recomendación atada a esos números.

## Qué se probó

El buzón es un solo lugar. El hilo del decoder publica y sigue. La ventana toma el más nuevo sin lock que se espere y sin `.await`. Si el frame anterior nadie lo tomó, cuenta como descarte. El trait está en `crates/ih-video-spike/src/mailbox.rs` (`FrameMailbox`). Cuando exista el slot de Backend (`EngineHandle` / `Command` / `Event`), se reemplaza ese módulo. La implementación de hoy es `ArcSwapOption` más un `AtomicU8` por frame (`FRESH`, `TAKEN`, `DROPPED`). Después de que los hilos paran, `publicados == descartados + tomados + frescos`.

`VideoFrame` lleva `generation`, `pts_us`, `width`, `height` y `bgra: Arc<[u8]>`. GPUI guarda BGRA. El `pts_us` es el índice del frame por el período pedido, no un reloj de presentación.

### Decoder

`openh264` `0.9.10` (feature `source`), BSD-2-Clause. El núcleo es OpenH264 de Cisco, BSD-2-Clause. El wrapper es de Ralf Biedert, también BSD-2-Clause. `openh264-sys2` `0.9.10` trae el C y lo compila con `cc` (`g++` o `cl`). No hace falta ffmpeg ni el binario de Cisco, y en `windows-latest` no hay que instalar nada a mano. Si `nasm` no está, el `build.rs` del sys crate sigue sin assembly (`try_compile_nasm`, si `compile_objects` falla imprime y vuelve).

No usé Media Foundation (`windows`): el crate tiene que compilar también en el job de Linux. No usé ffmpeg del sistema: `windows-latest` no lo trae, y la consigna es no instalarlo a mano.

El clip no está en el repo. Lo genera el mismo encoder al arrancar: barras de color y un cuadrado blanco que se mueve. Default 1920×1080, 30 fps, 30 frames distintos, y el decoder los recorre en bucle a 30 fps (duerme el resto del cuadro, de a 5 ms, y mira `stop`). Ancho y alto quedan múltiplos de 8, que es lo que pide el SIMD. El encoder pide 4 Mbps, `Complexity::Low`, `ScreenContentRealTime`, un intra al principio del clip y `skip_frames(false)`. OpenH264 avisa que, con el skip apagado, no controla el bitrate. El tamaño medido está más abajo: no salió un stream de 4 Mbps.

### Render en este pin

Leído en el checkout del rev, no de memoria:

| Qué | Dónde, en el pin |
| --- | --- |
| `DirectXRenderer::draw_surfaces` vuelve `Ok(())` sin dibujar, haya superficies o no | `crates/gpui/src/platform/windows/directx_renderer.rs:572-577` |
| `Window::paint_surface` solo existe en macOS y recibe un `CVPixelBuffer` | `crates/gpui/src/window.rs:3180`, detrás de `cfg(target_os = "macos")` |
| El camino que sí copia pixels es `Window::paint_image` | `crates/gpui/src/window.rs:3129-3175`. Entra a `sprite_atlas.get_or_insert_with` |
| La copia a la textura D3D11 es `UpdateSubresource` | `crates/gpui/src/platform/windows/directx_atlas.rs:261-283` |
| Sacar la imagen del atlas | `Window::drop_image`, `window.rs:3198-3209` |
| La página nueva es `max(tamaño del frame, 1024)` y no pasa de 16384 | `directx_atlas.rs:153-163` |

`paint_image` solo vale en la fase de paint. El spike lo llama desde un `canvas`. Cada `RenderImage::new` saca un `ImageId` nuevo, así que el frame nuevo no pega en la caché y vuelve a subir. El frame anterior se libera con `drop_image` en el cuadro siguiente, después del present de ese cuadro y antes de subir el nuevo. Si el atlas responde `failed to allocate` (el texto del pin, `directx_atlas.rs:87`), el siguiente frame va a la mitad y después a un cuarto. El JSON dice `factor_de_subida` y el tamaño que sí entró.

El timer de upload envuelve `paint_image`. Incluye el allocate del atlas y el `UpdateSubresource`. No es una query de timestamp de la GPU: el driver copia los bytes antes de devolver, y el GPU puede seguir después. `prepare_*` es otra cosa: armar el `ImageBuffer` y el `RenderImage` en CPU, antes del paint.

`draw_surfaces` no se llama desde este spike. No hay un camino de textura externa que probar en Windows con este pin.

## Métricas

El JSON sale en `target/ih-video-spike.json` (o `IH_VIDEO_REPORT`). El reloj de los 10 s arranca en el primer frame presentado, no en el arranque del proceso: el encode queda afuera. `ram_inicio_bytes` es el RSS antes de codificar. `ram_primer_frame_bytes` es el del primer present. `ram_fin_bytes` es el de cuando se escribe el JSON. La señal de fuga del atlas es fin menos primer frame. Fin menos inicio incluye el clip y no dice nada del atlas.

`descartados` son frames pisados sin que el consumidor ganara el `FRESH → TAKEN`. `presentados` son subidas nuevas que `paint_image` aceptó. `tomados` puede ser mayor que `presentados` si la subida falla. Los percentiles son rango más cercano sobre una copia ordenada. Sin muestras, el campo queda `null`. No se inventa un cero.

## Medido en Linux, sin ventana

Máquina de esta corrida: Linux, 4 vCPU, `Intel(R) Xeon(R) Processor` (el `lscpu` no da un modelo más fino), rustc 1.100.1. No hay escritorio usable para GPUI acá. Estos números son el codec, no la subida al atlas.

Self-test release (`cargo run --release --no-default-features -- --self-test --clip-frames 30 --width 1920 --height 1080 --fps 30`), 30 frames, exit 0, el frame no salió de un solo color:

| Campo | Valor |
| --- | --- |
| `encode_ms` | 882 |
| decode, los 30 frames | 196 ms (la nota del JSON) |
| `decodificados` | 30 |
| `clip_bytes` | 11681 |
| `ancho` × `alto` | 1920 × 1080 |
| `ram_inicio_bytes` | 4198400 |
| `ram_fin_bytes` | 290324480 |

882 / 30 = 29,4 ms de encode por frame si se reparte parejo. 196 / 30 = 6,5 ms de decode por frame, del mismo modo. Es una cuenta sobre el total, no un timer por frame. A 6,5 ms el decode de este clip pasa los 30 fps. El hilo, en la ventana, igual duerme hasta el cuadro de 33 ms.

El salto de RAM (4 MiB → 276 MiB) es el self-test, que se queda con los 30 BGRA. 30 × 1920 × 1080 × 4 = 248832000 bytes, unos 237 MiB. No es una fuga del atlas: esa corrida no abre ventana.

El mismo self-test en debug, 4 frames 1080p: encode 662 ms, decode 722 ms, `clip_bytes` 7586, RSS 12320768 → 84332544. En debug la conversión YUV→BGRA del crate `openh264` no llega a 30 fps (722 ms / 4 ≈ 180 ms por frame, misma cuenta). Por eso la captura de CI corre `--release`. El C++ de OpenH264 lo compila `cc` con optimización también en debug; lo que se cae es el Rust del wrapper.

El bitstream de 11681 bytes para 30 frames de 1080p no es un stream de cámara. Son barras casi planas, y OpenH264 avisó que con `skip_frames(false)` no sostiene el bitrate de 4 Mbps. El tiempo de decode igual incluye `write_rgba8` de un frame entero. Supuesto, no medido: un MP4 real suma residual y no cambia el tamaño del BGRA que después se sube.

## Medido en Windows

Todavía no. Esta nota no inventa `upload_p50_us`, fps, descartados ni la RAM de la ventana. Esos campos salen del artifact `ih-video-spike-metrics` del job `windows-latest` (binario `--release`, unos 10 s de presentación, JSON y PNG). Cuando ese archivo exista, esta sección se reemplaza por la tabla y la captura deja de ser un hueco.

Lo que sí está definido, para no mezclarlo después:

- La ventana se llama `Iglesia Hub video`, abre en 0,0, y la captura lee el escritorio real y recorta el rectángulo visible. La técnica es la del job de `rust/1-ui-layout` (PR #8): DPI, área útil, `CopyFromScreen` y si no `PrintWindow`.
- El runner no tiene GPU dedicada. GPUI toma el primer adaptador D3D11. Sin GPU, ese device es el raster de software (WARP). No se elige WARP a mano.
- `presentados == 0` falla el paso de captura. El paso está en `continue-on-error` para no tumbar fmt, clippy ni test. Un job verde no quiere decir que la ventana haya mostrado un frame: hay que leer el outcome del paso y el JSON.

## Tests

`cargo test --workspace --locked`: 13 tests del spike y el de `ih-model`. El buzón cubre último-gana, tomar no cuenta como descarte, pisar sin tomar descarta solo ese, leer dos veces no suma otro tomado, `latest` vacío no bloquea (20 000 lecturas), `latest` no espera a un productor que publica sin parar, y dos productores con un consumidor cierran la cuenta. El clip de 64×48 × 3 frames se decodifica, cambia entre el primero y el tercero, y la barra roja queda con R > B en BGRA.

`cargo clippy --workspace --all-targets --locked -- -D warnings` y `cargo deny --locked check` (0.22.2) pasaron en esta máquina. `target-lexicon` 0.12.16 trae `Apache-2.0 WITH LLVM-exception` por `image` → `ravif` → `rav1e`. La excepción es de ese crate, igual que la de `ar_archive_writer`. No se abrió la licencia en la lista global.

## Recomendación

Falta el número de Windows. Sin el p95 de `paint_image` y sin la RAM entre el primer frame y el final, no elijo camino.

La regla, para cuando el JSON esté: si el p95 se come una parte grande del cuadro de 33 ms, o la RAM crece un atlas por frame, el atlas pone pixels en pantalla y no es un camino razonable para el proyector en el hilo de la consola (UI.md §8, opción A, la Iris Xe). La alternativa concreta es un parche al fork de `draw_surfaces` en Windows que componga una textura BGRA de afuera (DXGI compartida o un swapchain), no reabrir la opción B (ventana `winit` + `wgpu` aparte), que esa propuesta ya cerró. Si el p95 es chico y la RAM queda plana con una sola imagen viva, el atlas de una imagen alcanza para una previa a 30 fps y sigue sin ser el camino del proyector, porque corre en el mismo hilo que la consola.
