# Spike de video en GPUI

Decodificar un clip y mostrarlo en una ventana GPUI, en `windows-latest`, midiendo los frames que el buzón pisa. No es el binario de producto. No habla con el motor. No se mergea solo: el PR es draft contra `rust-migration`.

Iglesia Hub es una copia de FreeShow (ChurchApps), GPL-3.0-only. No se toca `LICENSE`. GPUI es Apache-2.0, Zed Industries, pin `69e2130295c2649963eb639fc70b4f2ee8ea1624` (tag `gpui-v0.2.2`). El código de este spike está en `crates/ih-video-spike`.

El hueco que cierra está en la propuesta de Frontend ([PR #9](https://github.com/jhosepqr/Iglesia-Hub/pull/9), `docs/rust-migration/UI.md` §8.7 pregunta 2): en este pin, en Windows, no hay textura externa para el video. Esta nota mide el único camino que el pin sí tiene para subir pixels, y deja la recomendación atada a esos números.

## Qué se probó

El buzón es un solo lugar. El hilo del decoder publica y sigue. La ventana toma el más nuevo sin lock que se espere y sin `.await`. Si el frame anterior nadie lo tomó, cuenta como descarte. El trait está en `crates/ih-video-spike/src/mailbox.rs` (`FrameMailbox`). Cuando exista el slot de Backend (`EngineHandle` / `Command` / `Event`), se reemplaza ese módulo. La implementación de hoy es `ArcSwapOption` más un `AtomicU8` por frame (`FRESH`, `TAKEN`, `DROPPED`). Después de que los hilos paran, `publicados == descartados + tomados + frescos`.

`VideoFrame` lleva `generation`, `pts_us`, `width`, `height` y los bytes BGRA en un `Vec` detrás de `Arc<Mutex<_>>`. GPUI guarda BGRA. El `pts_us` es el índice del frame por el período pedido, no un reloj de presentación. No es `Clone`: el buzón lo guarda en un `Arc<VideoFrame>`, y un clon del struct compartiría el mismo buffer. `latest` hace hasta tres CAS. Si los tres salen `DROPPED`, devuelve `None`: no entrega un frame sin reclamarlo, porque ese frame se pintaría y el productor lo contaría después como descarte. En ese caso la ventana vuelve a pintar el último frame que sí entró, en vez de dejar el cuadro en blanco.

### Decoder

`openh264` `=0.9.10`, sin apagar los default features. El default del crate es `source`, que prende `openh264-sys2/source`. El código llama `OpenH264API::from_source()` (`clip.rs`), y eso arma `DynamicAPI::Source` (`openh264-sys2` `src/lib.rs`, `from_source`). El sys crate trae el C de Cisco y lo compila con `cc` (`g++` o `cl`). En `Cargo.lock`, `openh264-sys2` depende de `cc`, `nasm-rs` y `walkdir`. No depende de `libloading`. Este build no baja el binario de Cisco. Si `nasm` no está, el `build.rs` sigue sin assembly (`try_compile_nasm`: si `compile_objects` falla, imprime y vuelve).

No usé Media Foundation: el crate tiene que compilar también en el job de Linux. No usé FFmpeg. El detalle de licencia y de patentes está en [Licencias](#licencias).

El clip no está en el repo. Lo genera el mismo encoder al arrancar: barras de color y un cuadrado blanco que se mueve. Default 1920×1080, 30 fps, 30 frames distintos, y el decoder los recorre en bucle a 30 fps (duerme el resto del cuadro, de a 5 ms, y mira `stop`). Si el decode se atrasa más de un slot, el reloj del productor pasa a `ahora` en vez de quedar en el pasado y publicar en ráfaga. Ancho y alto quedan múltiplos de 8, que es lo que pide el SIMD. El encoder pide 4 Mbps, `Complexity::Low`, `ScreenContentRealTime`, un intra al principio del clip y `skip_frames(false)`. OpenH264 avisa que, con el skip apagado, no controla el bitrate. El tamaño medido está más abajo: no salió un stream de 4 Mbps.

OpenH264 en este spike solo toma H.264 Annex-B crudo, el que el propio encoder acaba de escribir. No hay demux de MP4 ni de MOV, ni HEVC, ni VP9. Los mp4 de la iglesia y un 4K no están medidos. El BGRA de un 1080p son 1920×1080×4 bytes igual con residual de cámara o sin él; lo que cambia, y no se midió, es el tiempo de decode.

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

`paint_image` solo vale en la fase de paint. El spike lo llama desde un `canvas`. Cada `RenderImage::new` saca un `ImageId` nuevo, así que el frame nuevo no pega en la caché y vuelve a subir. El frame anterior se libera en el cuadro siguiente, antes de subir el nuevo, con `cx.drop_image(imagen, Some(window))`. Eso es `App::drop_image` (`app.rs:2071` del pin): durante el render la ventana no está en `App.windows`, y el método pide el `Window` actual. Adentro llama a `Window::drop_image` (`window.rs:3198`), que saca el tile del atlas. En este pin esa función siempre vuelve `Ok(())`. `DirectXAtlas::remove` (`directx_atlas.rs:95-119`), si la textura queda sin usos, la mueve a una free-list. No llama a `Release`. El JSON guarda el RSS justo antes y justo después del primer drop y del último (`primer_drop`, `ultimo_drop`). Si el atlas responde `failed to allocate` (el texto del pin, `directx_atlas.rs:87`), la misma generación se rearma a la mitad desde la preparación guardada, y después a un cuarto. `take_bytes` ya vació el frame: sin esa preparación el reintento armaría un buffer de largo 0 y sumaría `errores_de_subida` en cada render. El JSON dice `factor_de_subida` y el tamaño que sí entró.

El timer de upload envuelve `paint_image`. Incluye el allocate del atlas y el `UpdateSubresource`. No es una query de timestamp de la GPU: el driver copia los bytes antes de devolver, y el GPU puede seguir después. `prepare_*` es armar el `ImageBuffer` y el `RenderImage` en CPU, antes del paint. En las corridas de 10 s ese armado copiaba los 8 MiB con `to_vec`. Ahora la ventana se lleva el `Vec` (`take_bytes`) y `ImageBuffer::from_raw` lo recibe por move. El `take_bytes`, y el downscale si el factor pasa de 1, corren antes de ese timer. El `prepare_p50_us` de 0 µs en las corridas de 60 s es el `from_raw`, no el armado del buffer.

`draw_surfaces` no se llama desde este spike. No hay un camino de textura externa que probar en Windows con este pin.

## Métricas

El JSON sale en `target/ih-video-spike.json` (o `IH_VIDEO_REPORT`). El reloj arranca en el primer frame presentado, no en el arranque del proceso: el encode queda afuera. El default local es 10 s. `--duration 60` (y `--seconds`, el mismo campo) pide otra ventana, hasta 120. El job de Windows arranca el binario con `--duration 120` desde `2680de9d`. `ram_inicio_bytes` es el RSS antes de codificar. `ram_primer_frame_bytes` es el del primer present. `ram_fin_bytes` es el de cuando se escribe el JSON. `ram_por_segundo` es el RSS desde ese primer present, una muestra por segundo, más el punto del cierre. Cada punto trae `t_s` (segundos desde el primer present) y `bytes`. Fin menos primer frame, solo, no separa una meseta de una recta: hace falta la serie. Fin menos inicio incluye el clip y no dice nada del atlas.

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

Dos corridas de `windows-latest` sobre el mismo commit `bc354442`, binario `--release`, unos 10 s de presentación. El runner no tiene GPU dedicada: GPUI toma el primer adaptador D3D11 y, sin GPU, ese device es el raster de software (WARP). No se elige WARP a mano, y no es la Iris Xe de UI.md §8. La ventana se llama `Iglesia Hub video`, abre en 0,0, y la captura lee el escritorio real y recorta el rectángulo visible (la técnica del PR #8). Las dos capturas salieron `success`, no `continue-on-error` disfrazado: el paso del script terminó en 0.

| | push [`46218311584`](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46218311584) | pull_request [`46218324800`](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46218324800) |
| --- | --- | --- |
| `segundos` | 10,0343338 | 10,0380096 |
| `encode_ms` | 719 | 1563 |
| `clip_bytes` | 11681 | 11681 |
| `decodificados` / `publicados` | 303 / 303 | 303 / 303 |
| `descartados` | 7 | 18 |
| `tomados` / `presentados` | 295 / 295 | 284 / 284 |
| `fps` | 29,399 | 28,292 |
| `upload_p50_us` / `upload_p95_us` | 487 / 595 | 1010 / 1278 |
| `prepare_p50_us` / `prepare_p95_us` | 1064 / 1485 | 2018 / 4951 |
| `muestras_upload` | 295 | 284 |
| `factor_de_subida` | 1 (1920×1080) | 1 (1920×1080) |
| `errores_de_subida` / `errores_de_drop` | 0 / 0 | 0 / 0 |
| `imagenes_liberadas` | 294 | 283 |
| `ram_inicio_bytes` | 10014720 | 10018816 |
| `ram_primer_frame_bytes` | 95776768 | 95268864 |
| `ram_fin_bytes` | 120868864 | 162390016 |
| fin − primer frame | 25092096 bytes | 67121152 bytes |

Artifacts del push: [captura PNG](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46218311584/artifacts/15292049513) (`ih-video-spike-screenshot`, id 15292049513) y [JSON](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46218311584/artifacts/15292353641) (`ih-video-spike-metrics`, id 15292353641). Artifacts del pull_request: [captura PNG](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46218324800/artifacts/15292269361) (id 15292269361) y [JSON](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46218324800/artifacts/15292468949) (id 15292468949).

La cuenta `publicados − descartados − tomados` da 1 en las dos corridas: un frame fresco quedó en el lugar al cortar el reloj. No es un campo del JSON.

El PNG del push es `CopyFromScreen` de 1009×713. Se ven las seis barras, el cuadrado blanco sobre la roja y la barra de estado `gen 303 · presentados 296 · descartados 7 · 1920x1080 · pin 69e2130`. El 296 no contradice el 295 del JSON: el JSON se escribe al cumplir los 10 s y la ventana sigue un frame más, en el hold, antes de la captura. El paso del pull_request también pasó el mismo filtro (no es un color plano y `presentados` ≥ 1). No abrí ese PNG píxel por píxel.

595 µs y 1278 µs de p95 son el `paint_image` de un 1920×1080 entero, atlas incluido. 1278 µs son 1,278 ms. 28,292 fps y 18 descartados de 303 son el JSON del pull_request, no un redondeo. 1278 / 33333 ≈ 0,038: menos del 4 % de un cuadro de 33,3 ms. Es una cuenta sobre el p95 medido, no un timer aparte. `prepare` en estas corridas incluye la copia de 8 MiB (`to_vec`). En la peor, el p95 queda en 4951 µs. Sigue lejos de 33 ms. Esa copia ya no está: el `Vec` entra al `ImageBuffer` por move, y el `prepare_*` de la corrida de 60 s no mide lo mismo.

La RAM de estas dos corridas es fin menos primer frame, no fin menos inicio. 23,9 MiB y 64,0 MiB (25092096 / 1048576 = 23,94 y 67121152 / 1048576 = 64,01). Una página de atlas por frame presentado serían 294 × 1920 × 1080 × 4 = 2438553600 bytes en la primera corrida, unos 2,3 GiB. Lo medido no es eso, y `drop_image` no registró errores. 64,0 MiB en 10 s son unos 8 frames BGRA de 1080p (8 × 1920 × 1080 × 4 = 66355200). Con un solo delta no se distingue una meseta de una recta. La serie de 60 s está en la sección siguiente.

## Medido en Windows, 60 s

Cuatro corridas de `--duration 60`, release, WARP, 1080p entero. Las dos de `8f29c736` liberan con `window.drop_image`. Las dos de `3b71197f` liberan con `cx.drop_image(image, Some(window))` y anotan el RSS justo antes y justo después. El binario de `3b71197f` es el de `8f29c736` más ese cambio de API. `prepare_p50_us` salió 0 y `prepare_p95_us` salió 1 en las cuatro: la copia de 8 MiB ya no está en ese timer. Ese timer no incluye el `take_bytes`.

| | 8f29c736 push | 8f29c736 pull_request | 3b71197f push | 3b71197f pull_request |
|---|---:|---:|---:|---:|
| Run | [46220362221](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46220362221) | [46220365961](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46220365961) | [46220867956](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46220867956) | [46220871832](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46220871832) |
| Segundos | 60,035 | 60,031 | 60,028 | 60,038 |
| Decodificados / publicados | 1801 | 1800 | 1800 | 1796 |
| Descartados | 101 | 96 | 99 | 107 |
| Presentados | 1699 | 1704 | 1701 | 1688 |
| fps | 28,300 | 28,385 | 28,337 | 28,115 |
| `upload_p50_us` / `upload_p95_us` | 772 / 938 | 820 / 985 | 756 / 949 | 1341 / 2197 |
| Errores de subida / drop | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| RSS a 0 s | 95477760 | 96169984 | 95490048 | 96034816 |
| RSS a ~10 s | 129232896 | 129572864 | 127844352 | 121122816 |
| RSS a ~30 s | 120975360 | 129617920 | 129343488 | 129499136 |
| RSS a ~60 s | 137605120 | 107749376 | 129384448 | 154533888 |
| 60 s − 0 s | +42127360 | +11579392 | +33894400 | +58499072 |

Los `t_s` del punto usado son 0,000, y el más cercano a 10, 30 y 60: en el push de `8f29c736`, 10,120 / 30,331 / 60,035; en su pull_request, 10,153 / 30,343 / 60,031; en el push de `3b71197f`, 10,103 / 30,265 / 60,028; en su pull_request, 10,099 / 30,336 / 60,038. Cada serie tiene 61 puntos.

En MiB (bytes / 1048576): el delta 60 s − 0 s es +40,18, +11,04, +32,32 y +55,79 (58499072 / 1048576 = 55,79). Si los 64,01 MiB de los 10 s fueran una recta, 60 s sumarían 384 MiB. Ninguna corrida llega a eso. Una queda plana entre 30 y 60 s: el push de `3b71197f` pasa de 129343488 a 129384448, 40960 bytes. Otra sigue subiendo (el pull_request de `3b71197f`, de 121122816 a los 10 s hasta 154533888 a los 60 s). El pull_request de `8f29c736` baja entre 30 y 60 s, de 129617920 a 107749376. No es una página por frame y tampoco es la misma curva en las cuatro.

`cx.drop_image` no movió el RSS fuera de esa dispersión. Las dos corridas con `window.drop_image` cierran en +11,04 MiB y +40,18 MiB. Las dos con `cx.drop_image` cierran en +32,32 MiB y +55,79 MiB. El primer drop de las dos corridas nuevas midió lo mismo: 8290304 bytes menos (112422912 → 104132608 en el pull_request, 103837696 → 95547392 en el push). Un frame 1920×1080×4 son 8294400 bytes: el drop suelta cerca de un frame y le faltan 4096 bytes para cerrar la cuenta. El último drop del pull_request bajó 7122944 bytes (161656832 → 154533888) y el del push bajó 10141696 (129396736 → 119255040). `DirectXAtlas::remove` deja la textura en la free-list y no llama a `Release`. El working set igual baja en cada drop. El resto, esos 11 a 56 MiB, queda sin causa identificada.

Artifacts de `8f29c736`: push [PNG](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46220362221/artifacts/15293457646) (id 15293457646) y [JSON](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46220362221/artifacts/15294200520) (id 15294200520); pull_request [PNG](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46220365961/artifacts/15294195626) (id 15294195626) y [JSON](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46220365961/artifacts/15293562276) (id 15293562276). Artifacts de `3b71197f`: push [PNG](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46220867956/artifacts/15293567036) (id 15293567036) y [JSON](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46220867956/artifacts/15293916438) (id 15293916438); pull_request [PNG](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46220871832/artifacts/15293936408) (id 15293936408) y [JSON](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46220871832/artifacts/15293976455) (id 15293976455).

El push de `dd6ea1c3` ([46226112756](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46226112756), [JSON](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46226112756/artifacts/15296251829) id 15296251829, [PNG](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46226112756/artifacts/15296246984) id 15296246984) es el camino feliz con la preparación guardada. 60,026 s, 1685 presentados, 115 descartados de 1800, 28,071 fps, upload p50/p95 846/1082 µs, prepare 0/1 µs, factor 1, errores de subida y de drop 0. RSS a 0 / 10,103 / 30,268 / 60,026 s: 87482368, 129019904, 146071552, 128327680. 60 − 0 = +40845312 bytes, +38,95 MiB. El primer drop bajó 8290304 bytes (104001536 → 95711232), los mismos que en las dos corridas de `3b71197f`. El delta a los 60 s queda dentro de los +11,04 a +55,79 MiB de arriba. A los 30 s esta corrida está más alta (146071552) y después baja. No es la recta de 384 MiB.

## Pendiente de la RSS

La regresión es de `bytes / 1048576` contra `t_s`, con las muestras de `ram_por_segundo`. En las corridas de 60 s entran las de `t_s` ≥ 30. La diferencia simple es el punto más cercano a 60 menos el más cercano a 30. Las cinco de 60 s no cierran en la misma recta, así que el job de `2680de9d` midió 120 s y la pendiente de abajo usa las muestras con `t_s` ≥ 60.

| Corrida | 0 s | ~10 s | ~30 s | ~60 s | Pendiente MiB/s | RSS(60) − RSS(30) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `8f29c736` push | 95477760 | 129232896 | 120975360 | 137605120 | +0,1285 | +16629760 (+15,86 MiB) |
| `8f29c736` pull_request | 96169984 | 129572864 | 129617920 | 107749376 | −0,1148 | −21868544 (−20,86 MiB) |
| `3b71197f` push | 95490048 | 127844352 | 129343488 | 129384448 | −0,0382 | +40960 (+0,04 MiB) |
| `3b71197f` pull_request | 96034816 | 121122816 | 129499136 | 154533888 | +0,6635 | +25034752 (+23,88 MiB) |
| `dd6ea1c3` push | 87482368 | 129019904 | 146071552 | 128327680 | −0,0388 | −17743872 (−16,92 MiB) |

El push de `2680de9d` ([46226689726](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46226689726), [JSON](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46226689726/artifacts/15296014161) id 15296014161, [PNG](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46226689726/artifacts/15296103820) id 15296103820) duró 120,047 s, factor 1, errores 0, 3511 presentados, 91 descartados de 3603, 29,247 fps, upload p95 795 µs.

| | 0 s | ~10 s | ~30 s | ~60 s | ~90 s | ~120 s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| RSS | 96198656 | 120844288 | 129232896 | 112750592 | 112627712 | 128040960 |
| `t_s` | 0,000 | 10,130 | 30,276 | 59,573 | 89,851 | 120,047 |

Pendiente de los últimos 60 s, 60 muestras con `t_s` ≥ 60: **+0,2018 MiB/s**. R² = 0,116. RSS(120) − RSS(60) = 128040960 − 112750592 = +15290368 bytes, **+14,58 MiB**. RSS(120) − RSS(30) = 128040960 − 129232896 = −1191936 bytes, **−1,14 MiB**.

Se aplana. +0,2018 MiB/s queda por encima del ejemplo de 0,1, y +14,58 MiB queda por encima de 1 MiB, pero no es una subida pareja: el R² es 0,116. De los 60 a los 90 s el RSS oscila entre 112627712 y 121135104. A los 90,923 s salta a 154103808 y a los 95,965 s ya está en 108625920. De los 110 s al cierre se queda entre 119738368 y 128098304. A los 120 s el nivel es el de los 30 s. Una fuga de una página por frame serían unos 8 MiB por frame presentado, del orden de 6 MiB/s. Esta serie no es eso. La recomendación del atlas queda. No es una condición para que el video entre a la Etapa 3.

El rebase sobre `2bed4a85` no cambió el spike. El job de Windows volvió a medir 120 s en `1cc3a0e4`. Los números se movieron. Las dos pendientes de los últimos 60 s quedan cerca de 0 y del lado negativo.

| | push [46227642839](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46227642839) | pull_request [46227646373](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46227646373) |
| --- | ---: | ---: |
| duración | 120,061 s | 120,035 s |
| presentados | 3485 | 3499 |
| descartados | 117 de 3603 | 103 de 3602 |
| fps | 29,027 | 29,150 |
| upload p50 / p95 | 630 / 866 µs | 619 / 803 µs |
| RSS 0 s | 95555584 | 95604736 |
| RSS ~10 s | 129249280 | 120733696 |
| RSS ~30 s | 112656384 | 129187840 |
| RSS ~60 s | 115675136 | 121282560 |
| RSS ~90 s | 121094144 | 129626112 |
| RSS ~120 s | 118587392 | 109051904 |
| pendiente, últimos 60 s | −0,0532 MiB/s, R² 0,0585 | −0,0836 MiB/s, R² 0,0927 |
| RSS(120) − RSS(60) | +2912256 bytes (+2,78 MiB) | −12230656 bytes (−11,66 MiB) |
| RSS(120) − RSS(30) | +5931008 bytes (+5,66 MiB) | −20135936 bytes (−19,20 MiB) |

Los `t_s` son, en el push, 0,000 / 10,097 / 30,348 / 59,603 / 89,920 / 120,061, y en el pull_request, 0,000 / 10,072 / 30,304 / 59,582 / 89,843 / 120,035. Cada serie tiene 120 puntos con `t_s` ≥ 60. Factor 1, errores de subida 0, prepare 0/1 µs. El primer drop bajó 8290304 bytes en las dos (112173056 → 103882752 y 103927808 → 95637504). JSON: [15297360010](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46227642839/artifacts/15297360010), [15297535675](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46227646373/artifacts/15297535675). Sigue sin ser la recta de unos 6 MiB/s.

## Licencias

No se usa FFmpeg.

El decoder de este spike es `openh264` `=0.9.10` compilado desde fuente. La licencia del crate y de `openh264-sys2` es BSD-2-Clause (Cisco el núcleo, Ralf Biedert el wrapper). BSD-2-Clause está en la allowlist de `deny.toml` y `cargo deny --locked check` pasó en las dos corridas. Es compatible con GPL-3.0-only.

Este build es el feature `source`, no `libloading`. `from_source()` linkea el C que el crate trae y que `cc` compila en el build. No hay una descarga del DLL de Cisco ni en el compile ni en el arranque. La feature `libloading` está apagada: es la que carga un binario ya armado, y el propio crate dice que el uso con cobertura de Cisco es bajar ese binario en la instalación (`openh264-sys2` `src/lib.rs`, el comentario de `from_blob_path`, que cita el FAQ de <https://www.openh264.org/faq.html>).

Nota de patentes. La promesa de Cisco de cubrir el pool AVC/H.264 de MPEG LA alcanza solo a su binario oficial. El FAQ, copiado en `openh264-sys2` `src/lib.rs` (fecha que pone el crate: 2024-01-06), dice que un build propio del fuente no está cubierto: Cisco no paga esas regalías, y el binario oficial hay que bajarlo en la máquina del usuario al instalar. Cisco tampoco garantiza reclamos fuera de ese pool.

Eso bloquea la Etapa 3. No se acepta como riesgo. `openh264` compilado desde fuente queda solo en este spike. El camino de producto es el decoder del sistema (Media Foundation en Windows, VideoToolbox en macOS) o cargar en runtime el binario oficial de Cisco.

## Tests

`cargo test --workspace --locked`: 17 tests del spike y el de `ih-model`. Una subida que falla no vuelve a preparar el frame vacío: el reintento reusa la preparación, `errores_de_subida` suma una vez, y con factor 2 el frame sale a la mitad. Si el buzón no tiene frame, queda el último pintado. `--duration 60` fija la ventana de medición. El buzón cubre último-gana, tomar no cuenta como descarte, pisar sin tomar descarta solo ese, leer dos veces no suma otro tomado, `latest` vacío no bloquea (20 000 lecturas), `latest` no espera a un productor que publica sin parar, y dos productores con un consumidor cierran la cuenta. El clip de 64×48 × 3 frames se decodifica, cambia entre el primero y el tercero, y la barra roja queda con R > B en BGRA. El reloj del productor, si arranca 200 ms atrás, se reacomoda sin dormir ese atraso.

`cargo clippy --workspace --all-targets --locked -- -D warnings` y `cargo deny --locked check` (0.22.2) pasaron en esta máquina. `target-lexicon` 0.12.16 trae `Apache-2.0 WITH LLVM-exception` por `image` → `ravif` → `rav1e`. La excepción es de ese crate, igual que la de `ar_archive_writer`. No se abrió la licencia en la lista global.

## Recomendación

En 60 s, WARP y 1080p entero, el p95 de `paint_image` fue 938, 985, 949 y 2197 µs, a 28,1–28,4 fps. Para una previa alcanza. Para el proyector no: sigue en el hilo de la consola, y el parche es `draw_surfaces` en el fork.

La RSS se aplana. En la corrida de 120 s de `2680de9d` el nivel a los 120 s es el de los 30 s (−1,14 MiB) y la pendiente de los últimos 60 s es +0,2018 MiB/s con R² 0,116. El rebase la volvió a medir en `1cc3a0e4`: −0,0532 y −0,0836 MiB/s. No es una fuga pareja y no condiciona la Etapa 3. El detalle está en [Pendiente de la RSS](#pendiente-de-la-rss).

El H.264 compilado desde fuente bloquea la Etapa 3. El camino de producto es Media Foundation, VideoToolbox, o el binario oficial de Cisco en runtime.
