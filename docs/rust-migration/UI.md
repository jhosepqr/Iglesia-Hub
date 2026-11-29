# UI nativa (Etapa 0)

Diseño de la consola que reemplaza la interfaz Svelte de Iglesia Hub. Este archivo no cambia el build de Electron, no crea `/crates` y no mete GPUI ni Slint en el workspace de producto. El código que se compiló para comparar vive en la rama `rust/0-ui-spike-gpui` (commit `17a969c8`), bajo `spikes/`, y no entra en este PR.

La Etapa 1 no crea `ih-ui`. `ih-app` arranca la UI recién en la Etapa 5. Hasta entonces el motor no depende de un toolkit (ARCHITECTURE §1.5).

Contrato de motor que usa este texto:

- [ARCHITECTURE.md](https://github.com/jhosepqr/Iglesia-Hub/blob/11727d31034b9b1654d30aafdba9c093ff47d66d/docs/rust-migration/ARCHITECTURE.md) en `11727d3` (`rust-migration`, squash del PR #1, que incluye `48c702d`). Cuando este PR entre, el archivo queda al lado de este.
- [TESTING.md](./TESTING.md) en `d1f78fa3`, ya mergeado en `rust-migration`.
- [PLAN.md](https://github.com/jhosepqr/Iglesia-Hub/blob/11727d31034b9b1654d30aafdba9c093ff47d66d/docs/rust-migration/PLAN.md), el plan maestro, en el mismo `11727d3`. Donde ARCHITECTURE precisa una frase del plan, manda ARCHITECTURE. Donde TESTING aprieta un caso (cola llena, fader, save), manda el caso de TESTING y este archivo dice qué muestra la UI.

Este documento sigue `11727d3`: oneshot, un incremento de versión = un evento, `try_send`. No un broadcast de snapshots.

Snapshot de la app de hoy: FreeShow `1.6.8-beta.4`, commit `c8ec93ae`. Licencia del programa: GPL-3.0. Créditos: FreeShow / ChurchApps. No se toca `LICENSE`.

## 1. Qué hay hoy

No hay crates Rust en `main`. La ventana es Electron. El renderer es Svelte + TypeScript. PLAN.md cuenta unos 590 componentes bajo `src/frontend`.

`src/frontend/App.svelte` elige la ventana con `currentWindow`:

| Ventana | Qué dibuja |
| --- | --- |
| principal (el resto) | `MainLayout.svelte`, popups, búsqueda, toasts |
| `output` | `MainOutput.svelte`, la superficie que va al proyector |
| `media` | `MediaSource.svelte` |
| `pdf` | `components/export/Pdf.svelte` |

`MainLayout.svelte` cambia de página con `activePage`. La barra de `components/main/Top.svelte` tiene `show`, `edit`, `stage`, `draw` y `settings`.

| Página | Izquierda | Centro | Derecha |
| --- | --- | --- | --- |
| `show` | `Projects` | `components/show/Show.svelte` (y el modo foco) | `output/preview/Preview.svelte` |
| `edit` | `edit/Navigation.svelte` | `edit/Editor.svelte` | el mismo preview, más las herramientas de edición |
| `stage` | `stage/StageLayouts.svelte` | `stage/StageLayout.svelte` | preview |
| `draw` | `draw/DrawTabs.svelte` | `draw/Slide.svelte` | preview |
| `settings` | `settings/SettingsTabs.svelte` | `settings/Settings.svelte` | preview |

El cajón (`components/drawer/Drawer.svelte`) solo aparece en `show` y `edit`. Las pestañas están en `src/frontend/values/tabs.ts`: `shows`, `media`, `audio`, `overlays`, `templates`, `scripture`, `calendar`, `functions`.

Settings, el mismo archivo, lista `general`, `display_settings`, `styles`, `audio`, `connection`, `files`, `profiles`, `theme`, `ai`, `other`.

El tema por defecto (`components/settings/tabs/defaultThemes.ts`) es oscuro con acento magenta: primario `#242832`, más oscuro `#191923`, el más oscuro `#12121c`, texto `#f0f0ff`, secundario `#F0008C`.

### El panel de la derecha no es un bus de preview

`setOutput` (`components/helpers/output.ts`, línea 146) escribe el store de la salida que ya está al aire. Tocar un slide en el show lo manda a esa salida, salvo que `outLocked` lo frene. `Preview.svelte` es el monitor del operador sobre lo que el público ya está viendo. FreeShow no tiene, en ese camino, una previa distinta del programa.

Las capas por defecto son `background`, `slide`, `overlays` (`defaultLayers`, línea 1862 del mismo archivo).

Los tipos de ítem de proyecto (`ShowType` en `src/types/Show.ts`, línea 682) son `DIVIDER`, `show`, `image`, `video`, `audio`, `player`, `section`, `overlay`, `effect`, `pdf`, `ppt`, `screen`, `ndi`, `camera`, `folder`, `show_placeholder`.

El proceso main habla con la ventana por IPC (`src/types/Channels.ts`, `IPC/Main.ts`, `IPC/ToMain.ts`). ARCHITECTURE §5 agrupa esos canales en comandos del actor. La UI nueva no reimplementa `invoke()`: manda `try_send` y sigue.

## 2. La consola

La primera pantalla de la UI nativa es una consola chica, del estilo de un vMix simple: dos monitores arriba, las fuentes abajo, el audio al costado. El operador arma la previa y recién después la manda al aire. Eso es un cambio de hábito respecto de FreeShow, y el motor tiene que tener dos buses para que sea verdad (está en los pedidos, §5).

```
+------------------------------------------------------------------+
| Iglesia Hub        Culto del domingo           salidas: estado   |
+------------------------------------------------------------------+
| Cargando… / Reconectando… / Motor ocupado… / sincronizando       |
+----------------------------------+-------------------------------+
| PREVIEW                          | PROGRAMA                      |
| título y líneas del slot         | título y líneas del slot      |
| [Anterior]  [Siguiente]          | [Al aire]  [Fundido]          |
+----------------------------------+-------------------------------+
| canto | escritura | imagen | video | negro | logo                |
+-------------------------------+
| audio                           |
| canal   [−]  nivel  [+]  mute   |
| medidor (lee el slot, no el bus)|
+-------------------------------+
```

```mermaid
flowchart TB
  subgraph ui [Hilo de la UI]
    Frame["cada cuadro: try_send, try_recv, lectura del slot"]
  end
  Actor["actor de ih-core"]
  Slot["ArcSwap de frame y de medidor"]
  Frame -->|"Command"| Actor
  Actor -->|"oneshot del comando, y broadcast de un hecho por versión"| Frame
  Slot --> Frame
```

### Tokens

Tema sobrio. El magenta de FreeShow no es el acento de la consola: el ámbar marca la previa y el rojo marca el programa, para que no se confundan a distancia.

| Token | Valor |
| --- | --- |
| lienzo | `#12141a` |
| panel | `#1c1f27` |
| tarjeta | `#262a33` |
| línea | `#3a3f4a` |
| texto | `#f2f3f5` |
| texto secundario | `#a8aeb8` |
| preview | `#d4a24c` |
| programa | `#c4453c` |

Espaciado: 4, 8, 12, 16 y 24. Texto de base cerca de 18 px. Títulos de 28 a 32. Controles de la consola con alto mínimo de 56 px. Cualquier blanco táctil, 44 px o más. Esos números están en el spike de GPUI (`spikes/ui-gpui/crates/ih-ui/src/console.rs`).

### Componentes de base

| Componente | Rol |
| --- | --- |
| `AppShell` | barra, banner y las tres zonas |
| `Monitor` | un bus: rótulo, título, líneas, borde del color del bus |
| `SourceCard` | una fuente. El toque la carga en preview |
| `AudioFader` | nivel, mute y medidor |
| `PrimaryButton` | Al aire, Fundido, Anterior, Siguiente |
| `Banner` | el aviso de cola, de resincronización o de motor cerrado |

El spike pinta letras de prueba escritas para el prototipo (un canto propio, una línea de escritura parafraseada). No usa canciones con copyright ni un texto de biblia publicada.

## 3. Cómo habla la UI con el motor

`ih-ui` consume `EngineHandle` de `ih-core` y nada más. No lee `EngineState`, no toma un `Mutex` del documento y no depende de `ih-render` para enterarse de un hecho. Los píxeles son otra cosa: los lee de un slot, §3.4.

`spawn` devuelve solo el handle. Cada cliente llama `subscribe()` y recibe su `broadcast::Receiver`. El orden es fijo: primero `subscribe()`, después `Command::RequestSnapshot { reply }`. Pedir el snapshot antes de suscribirse pierde los hechos que el actor emitió en el medio (ARCHITECTURE §8, TESTING M1).

### 3.1 Comandos

`EngineHandle::try_send` devuelve `Result<(), EngineError>`. Las únicas variantes de ese resultado son `Busy` (la cola no aceptó el comando; ARCHITECTURE §8 y §9 lo nombran así) y `Closed` (el actor ya no escucha). `TrySendError` de tokio no sale del handle. El spike llama a lo mismo `SendFail`: es el nombre del mock, y un test de producto matchea `EngineError`.

Un id que no está en el proyecto, o un `delta` que no es `1` ni `-1`, no es `Busy` ni `Closed`. Ese fallo viaja en el oneshot, con otro tipo: `ProjectError`. `UnknownItem` es el id. `BadDelta` es el delta. Si `try_send` no devolvió `Ok`, el oneshot no nace y `ProjectError` no aparece.

El resultado puntual vuelve en el `oneshot` que viaja dentro del comando. El hilo de la UI guarda el `Receiver` y en un cuadro posterior llama `try_recv`. No hace `.await` de ese oneshot. «En este cuadro todavía no llegó» reemplaza el timeout de 15 s de `requestToMain`. Si `try_send` no devuelve `Ok`, ese oneshot no nace.

`try_send_full_is_busy_under_100ms`: capacidad 1, actor pausado, vuelve en menos de 100 ms, el botón sigue habilitado, el texto es exactamente «Motor ocupado. No se aplicó. Tocá de nuevo.». `try_send_closed_is_not_busy`: el canal cerrado no se reporta como `Busy`.

#### La consola, con firma

Esto es lo que QA puede assertar de la consola. `Take` y `Fade` siguen siendo pedido: no están en ARCHITECTURE §5 y no son API hasta que el PR del motor les ponga nombre.

| Comando | Quién lo encola | Oneshot | Error |
| --- | --- | --- | --- |
| `RequestSnapshot { reply }` | hilo de UI, `try_send` | `Snapshot` | `Busy` o `Closed` en el `try_send`. Si no entró, el oneshot no nace |
| `ProjectSelectItem { item_id, reply }` | hilo de UI | `Result<BusView, ProjectError>` | `UnknownItem` si el id no está en el proyecto. Carga la previa |
| `ProjectAdvance { delta: i32, reply }` | hilo de UI | `Result<BusView, ProjectError>` | `delta` es `1` o `-1`. Otro valor es `BadDelta` y no se aplica |
| `Take { reply }` | pedido, no está en §5 | el tipo lo pone el PR que le dé nombre | corte de la previa al programa. No es `EngineError` y no es API todavía |
| `Fade { duration_ms, reply }` | pedido, no está en §5 | el tipo lo pone el PR que le dé nombre | igual, con duración. No es `EngineError` y no es API todavía |
| `SetFader` | hilo de UI, coalesce. El nombre lo cierra el mismo PR que `coalesce_fader`. El spike dice `AudioGain` | sin oneshot | el hecho versionado confirma el valor. Con la cola llena queda el último pendiente |
| `ShowSave { version, reply }` | hilo de UI, `try_send`. Un pendiente por show | `Result<(), StoreError>`, se completa en `ShowSaveFinished` | `version` es la del documento. Por ruta, `version` menor o igual a la última aceptada responde `Superseded` y no escribe. `Conflict` y `SharingViolation` son error. `Busy` no es de este oneshot: es el `try_send`, y se reintenta con backoff (§3.5) |
| `ShowRename { id, new_name, reply }` | hilo de UI, `try_send`. Misma cola FIFO que `ShowSave` | `Result<(), StoreError>` | Texto de ARCHITECTURE §12 en `11727d3`: un `ShowSave` pendiente con el nombre viejo se reencamina a la ruta nueva o sale `Superseded`. No vuelve a crear el archivo viejo. En la Etapa 2 manda [BUGS.md](./BUGS.md) N8: el pendiente sale `Superseded` sin reencaminar, y el corte va por `ShowId` |

`OpenShow { id, reply }` → `Result<ShowFile, EngineError>` es la firma de ARCHITECTURE §1.4. Ese `EngineError` es el del oneshot de abrir; §1.4 no lista sus variantes, y un fallo de abrir no se muestra como `Busy`. La tabla §5 dice `ShowOpen`: es el mismo comando. El test usa `OpenShow`.

`ProjectAdvance`, `ShowRename` y `ShowSave` son los nombres del enum. No hay alias corto. QA alinea TESTING con esos tres.

#### Quién más manda, y no es la consola

Un comando tiene un solo emisor. Si la consola y `ih-output` mandaran el mismo, el test de unplug no sabría a quién mirar.

| Comando | Emisor | Qué vuelve |
| --- | --- | --- |
| `DisplaysChanged { displays }` | el backend de ventana (ARCHITECTURE §10) | la consola no lo manda. Se entera por `OutputDisplaced` |
| `OutputPresented { output_id, generation }` | `ih-output` | sin píxeles |
| `TriggerAction` | `ih-net` | la consola se entera por el hecho, si ese hecho sube la versión |
| `MediaOpen` / `MediaStop` | el crate de medios (ARCHITECTURE §9, «Qué no corre en el actor»; no están en la tabla §5) | sin `ffmpeg` el oneshot es `MediaError::FfmpegMissing` y el actor sigue vivo (TESTING `media_open_without_ffmpeg`). §9 nombra los comandos y no ese error |
| `MediaThumb` | la consola, cuando pide una miniatura | id de slot y `generation`. Los bytes se leen del slot |
| `MediaLocate` | la consola | el path, o un `StoreError` de ese archivo |

#### Nombres heredados, firma en el PR del crate

`ShowDelete`, `LibraryList`, `ProjectOpen`, `BibleOpen`, `BibleQuery`, `SettingsGet`, `SettingsSet`, `OutputsApply`, `DisplayLayoutChanged`, `Undo` y `Redo` están en ARCHITECTURE §5. Este documento no les inventa campos. La firma y el `EngineError` o `StoreError` de cada uno se escriben en el PR del crate que los implemente. `ProjectAdvance`, `ShowRename` y `ShowSave` ya tienen la firma de arriba.

`Snapshot` es un DTO de solo lectura: shows recortados, proyecto activo, ítem y slide lógicos, salidas con bounds, display id y `displaced`. No lleva `Sender`, ventanas ni frames.

### 3.2 Eventos

El broadcast lleva un enum cerrado. Cada variante tiene `version`. Si `version` pasa de `n` a `n+1`, hay un solo `Event` con esa versión, y es una de estas:

| Evento | Campos | Qué no lleva |
| --- | --- | --- |
| `SlideChanged` | `version`, `bus` (`Preview` o `Program`), `item_id`, `slide_index` | el texto de la letra. El cuerpo queda en el snapshot o en el slot del frame. Sin `bus` el test no sabe qué monitor cambió |
| `OutputDisplaced` | `version`, `id`, `displaced: bool` | `true`: se deja de presentar y no se salta al primario. `false`: el replug limpió `displaced`. §1.4 y §10 lo nombran `{ version, id }` (en §10, `{ id, version }`). El `bool` es el campo que falta para poder limpiar el aviso |
| `AudioChanged` | `version` y el canal aceptado | solo cuando el actor aceptó una ganancia o un mute. El nombre de producto sale con `coalesce_fader`. La aguja del medidor no viaja acá |
| `ShowSaved` | `version`, `id` | el save que ya había entrado y quedó en disco |
| `ShowOpened` | `id`, `version` | opcional. Si se emite, es el único evento de esa versión. El cuerpo del show está en el oneshot (TESTING `open_show_reply_is_oneshot`) |
| `OutputStatus` | `version`, `output_id` | a pocos Hz, sin píxeles. Si el actor lo emite, es esta variante y consume ese número. La UI lo aplica y no pide snapshot |

El `EngineError` de `try_send` no se republica. ARCHITECTURE §5 nombra `EngineError` en el broadcast cuando el fallo lo tienen que ver todos los clientes. El enum de §1.4 no trae esa variante: lista `ShowSaved { version, id }` y `OutputDisplaced { version, id }`. Hasta que el PR del motor la agregue con `version`, la consola no la espera. El banner de cola llena sale del `EngineError::Busy` local, y de ningún otro lado. `EngineBusy` no está en §1.4 ni en §5. Dos fuentes prenderían el aviso dos veces. `busy_is_visible` se cumple con ese error local.

No hay variante `Snapshot` ni `Reply`. No hay PNG, ni bytes de frame, ni el show completo (TESTING `broadcast_has_no_frame_bytes`, tope de ejemplo 4 KiB).

Una variante que esta UI no conoce, con `version == last + 1`, avanza `last` y no pide snapshot. El test es `unknown_event_does_not_resync`. Un hueco (`version != last + 1`) sigue pidiendo snapshot. Así un hecho futuro contiguo no dispara un resync en cada status.

### 3.3 La compuerta de versión

La UI guarda `last`, la última versión que aplicó.

1. Antes del primer snapshot, los eventos se acumulan y no se aplican. El buffer tiene tope: la misma capacidad del broadcast (el ejemplo es 64). Si se llena, se descarta y se trata como `Lagged` (estado derivado afuera, snapshot de nuevo). El test es `pre_snapshot_buffer_is_bounded`. El spike hoy hace `buffered.push` sin tope; el producto no.
2. `RecvError::Lagged(n)`: se loguea `n`, se tira el estado derivado de eventos, se pide un snapshot. Un solo snapshot en vuelo.
3. Llega el snapshot con versión `V`. Se instala. `last = V`. Se descartan los eventos acumulados con `version <= V`.
4. Los que tienen `version > V` se aplican en orden. El siguiente número válido es `last + 1`.
5. Un hueco (`version != last + 1`) tira el estado derivado y pide otro snapshot.
6. Un `Lagged` mientras el oneshot del snapshot sigue abierto no abre un segundo oneshot: cuando vuelve la respuesta, se pide de nuevo.
7. Un evento con `version <= last` se ignora.
8. Una variante desconocida con `version == last + 1` avanza `last` y no pide snapshot (`unknown_event_does_not_resync`).

El `watch` del `SlideView` que leen `ih-render` e `ih-output` no incrementa la versión del documento. Si el operador tiene que ver el cambio, el actor emite un `SlideChanged` y ese es el único evento de ese incremento.

### 3.4 Frames y medidores

Un frame 1080p a 60 Hz no entra al actor ni al broadcast. `ih-render` e `ih-output` comparten una textura `wgpu` o un `arc_swap::ArcSwap<Frame>` por salida. El productor pisa el frame anterior. La UI, en el cuadro, hace `load_full()` (o samplea la textura) y dibuja eso. El actor, si necesita el dato, recibe `OutputPresented` o un `OutputStatus` a pocos Hz, sin píxeles.

El medidor de audio es el mismo patrón: un `ArcSwap` que el compositor pisa. La aguja no es un evento versionado. Cuando el actor acepta una ganancia o un mute, ahí sí hay un hecho chico (`AudioChanged` en el spike; el nombre de producto se pide en §5) y ese hecho sí suma uno a la versión.

`request_animation_frame` de GPUI despierta la vista en cada cuadro para poder samplear el slot. En producto la vista se despierta cuando cambia el `generation` del slot, o con un tick del motor. Un cuadro por frame con la consola quieta gasta CPU en la notebook de referencia (i5 con Iris Xe). Eso entra como criterio de la Etapa 3, junto con la meta de RAM ([BUGS.md](./BUGS.md) M1). El spike sigue pidiendo el cuadro siguiente siempre, para que el video de prueba se mueva.

### 3.5 Cola llena

Capacidad de ejemplo: 256 comandos, 64 eventos. El hilo de la UI no es un runtime de tokio. El envío es `try_send` y el tipo que vuelve es `EngineError` (§3.1). `Ok` significa que el comando quedó en la cola, no que el motor terminó. `Busy` significa que no entró. `Closed` significa que el actor ya no escucha, y no es un `Busy`.

| Clase | Ejemplos | Si `try_send` vuelve `Busy` | Si vuelve `Ok` | Si el canal está cerrado |
| --- | --- | --- | --- | --- |
| Discreto | corte, fundido, slide, abrir, tarjeta | El banner dice «Motor ocupado. No se aplicó. Tocá de nuevo.» El botón sigue habilitado. La UI no reintenta sola y no finge que el corte entró. | Se apaga ese banner. El rótulo del monitor cambia cuando llega el evento o el `try_recv`. | «El motor no responde.» Se deshabilitan las acciones. |
| Coalescido | fader, mute | Queda el último valor, un solo comando pendiente, y se reintenta en el cuadro siguiente. El control muestra el valor pedido y el texto «sincronizando». | El pendiente se marca encolado. «sincronizando» se va cuando `AudioChanged` confirma ese valor. | Igual que arriba. |
| Resync | `RequestSnapshot` | «Reconectando…» en los monitores. Reintento en el cuadro siguiente. Un solo pedido en vuelo. | «Cargando…» hasta que el `try_recv` trae el snapshot. | Igual que arriba. |

Eso deja escrito el comportamiento que TESTING `coalesce_fader` y `busy_is_visible` piden fijar. Cambiar el coalesce es un cambio de test, no un silencio.

#### `ShowSave` y `ShowRename`: cola FIFO por ruta

Alineado con ARCHITECTURE §9 y §12, como quedaron en `11727d3` (el squash incluye `48c702d`). El hilo de la UI manda `ShowSave` y `ShowRename` con `try_send`. No usa `send().await` ni `blocking_send`. Hay a lo sumo un `ShowSave` pendiente por show: la `version` del documento y los bytes de ese momento. Un cambio más nuevo reemplaza ese pendiente antes de que entre.

Si `try_send` devuelve `EngineError::Busy`, el cuadro no espera. El reintento es un backoff: 20 ms, se duplica, tope 500 ms. Cada intento manda el pendiente de ahora, que es el estado más nuevo. Un `ShowSave` que recibió `Busy` no se manda después si ya hubo una edición más nueva. El test es `retried_save_does_not_override_newer`.

La cola del actor es FIFO por ruta, con un solo writer. `ShowSave` y `ShowRename` del mismo show entran en esa cola. Gana la `version` más nueva. Si dos traen la misma `version`, se queda la ya aceptada y la que llega después es `Superseded`. Por ruta, el actor descarta todo `ShowSave` con `version` menor o igual a la última aceptada: el oneshot es `StoreError::Superseded` y no crea temporal. El que ya está escribiendo termina, y después arranca el pendiente. `ShowRename` reencamina un `ShowSave` pendiente con el nombre viejo, o ese save sale `Superseded`. No vuelve a crear el archivo viejo (`rename_with_pending_save_no_resurrect`). «Por ruta» y «reencamina» son el texto de ARCHITECTURE §12 en `11727d3`. Para la Etapa 2, el rename sube la `version`, el pendiente sale `Superseded` sin reencaminar, y el corte de versión va por `ShowId`, no por ruta ([BUGS.md](./BUGS.md) N8). Cuando ARCHITECTURE cambie, estas dos frases cambian en el mismo PR.

La UI muestra «Guardado pendiente» mientras el payload no entró, y «Guardando…» desde el `Ok` del `try_send` hasta el oneshot, que se completa en `ShowSaveFinished`. Con el canal cerrado, el texto es «El motor no responde» y el pendiente queda como no guardado.

`Superseded` es un resultado normal, no un error. El texto es «Quedó un save más nuevo.» y no usa el color del banner de error. `EngineError::Busy` durante el backoff tampoco es ese error: el botón sigue habilitado y el texto de pendiente se queda.

Los errores del oneshot, distintos de «Guardando…» y de la cola llena (`save_errors_have_a_banner`):

| `StoreError` | Banner |
| --- | --- |
| `Conflict` | «El archivo cambió en disco.» |
| `SharingViolation` | «El archivo está en uso.» |

`SharingViolation` es el archivo bloqueado. La cola llena es solo `EngineError::Busy`.

El spike implementa las tres clases de la tabla de cola en `spikes/ui-gpui/crates/ih-core/src/policy.rs` y las cubre con tests. El save y los banners de `StoreError` no están en el mock: esas reglas son las del `ih-ui` de producto.

### 3.6 El lazo, y en qué se diferencia el spike

En producto, cada cuadro del hilo de UI hace solo esto:

```rust
// try_send de lo que el operador tocó en este cuadro
// si el backoff del ShowSave pendiente ya venció, try_send de ese pendiente
// try_recv de los oneshot que siguen abiertos
// try_recv del broadcast (Lagged, hueco o aplicar)
// load_full() de los slots de frame y de medidor
```

No hay `send().await` ni `blocking_send` en ese hilo. El backoff del `ShowSave` no espera adentro del cuadro: agenda el próximo `try_send`.

El spike hace una variante que hay que leer como está, sin tomarla por el contrato. `spawn_mock` suscribe al bridge antes de que la consola pueda pedir el snapshot. Un thread con un `LocalSet` espera los oneshot y reenvía `Incoming` por un `async_channel`. La tarea de GPUI espera ese canal (se parquea; no bloquea el `mpsc` del actor). El `try_send` sigue estando solo en el hilo que pinta. El contrato de `ih-ui` cuando exista es el `try_recv` del cuadro, el de ARCHITECTURE §9. El bridge es el sustituto mientras no hay un runtime de tokio dentro de GPUI.

### 3.7 Tests de la consola, sin toolkit

Los 8 tests del spike no cubren esto. Cuatro son la aritmética de la compuerta, tres le pasan un `Err(SendFail::Busy)` ya armado a `queue_notice`, y uno es el `self_test` del mock. Nadie llena el `mpsc`. Nadie inyecta `RecvError::Lagged`. El `--self-test` de GPUI llama a `ih_core::self_test` y no a `gpui`. El de Slint imprime y vuelve antes de `MainWindow::new`. Slint tiene cero tests y no habla con el motor.

Antes de que un PR de `ih-ui` copie §3, hace falta un tipo sin GPUI ni Slint (banner, compuerta, snapshot en vuelo, fader pendiente, salidas) contra un `EngineHandle` falso. Pasa / no pasa:

| Test | Pasa |
| --- | --- |
| `view_model_snapshot_then_events` | antes del snapshot se acumulan; `version <= V` se tira; después se aplican en orden |
| `lagged_requests_one_snapshot` | `Lagged(n)` loguea `n`, tira el estado, un solo `RequestSnapshot` en vuelo; un segundo `Lagged` no abre otro oneshot |
| `pre_snapshot_buffer_is_bounded` | tope del buffer; si se llena, se trata como `Lagged` |
| `try_send_full_does_not_block` | el de §3.1, menos de 100 ms, sin reintento del corte |
| `try_send_closed_is_not_busy` | `Closed` no se reporta como `Busy` |
| `fader_coalesce_keeps_last` | dos ganancias con la cola llena: queda la última, un comando, texto «sincronizando» hasta el evento |
| `retried_save_does_not_override_newer` | un `ShowSave` con `Busy` se reintenta con backoff y manda el estado más nuevo; una `version` vieja que entra después es `Superseded` y no se escribe |
| `save_errors_have_a_banner` | `Conflict` y `SharingViolation` tienen el texto de §3.5, distinto de «Guardando…» |
| `superseded_is_not_an_error` | `Superseded` muestra «Quedó un save más nuevo.» como estado, no como banner de error |
| `unknown_event_does_not_resync` | variante desconocida con `version == last + 1`: avanza `last` y no pide snapshot |
| `output_unplug_replug` | `displaced: true` deja de presentar y no salta al primario; `false` limpia; lista vacía, todo `displaced`, cero panic |
| `unicode_rtl_emoji_lines` | emoji, hebreo y árabe quedan en orden lógico, sin marcas de dirección agregadas. El bitmap es la corrida manual de §7 |
| `long_windows_path_is_labeled` | path de más de 260 caracteres con `ñ`: la tarjeta lo muestra sin prefijo `\\?\`, sin panic |

Esos tests no están en el spike. El contrato sí.

## 4. Mapa de pantallas

| Hoy | En la consola | Qué se simplifica o se deja |
| --- | --- | --- |
| `show` + proyectos + slides | grilla de tarjetas y los dos monitores | el toque carga la previa. «Al aire» y «Fundido» pasan al programa |
| `Preview.svelte` | monitor PROGRAMA | deja de ser el único lugar donde se ve la salida |
| no hay bus de previa | monitor PREVIEW | pedido al motor, §5 |
| cajón `shows`, `media`, `scripture` | tarjetas canto, escritura, imagen, video | sin navegador de carpeta en esta pantalla |
| cajón `audio` | faders laterales | sin ruteo fino ni patches |
| negro y logo, hoy perdidos entre acciones | dos tarjetas | los comandos todavía no tienen nombre en ARCHITECTURE |
| `edit` / `Editor.svelte` | fuera | el editor de slides, grupos, acordes y estilos queda para una etapa posterior |
| `stage` | el snapshot puede traer el nombre | editar el layout de escenario queda afuera. El operador ve si la salida de escenario está `displaced` |
| `draw` | fuera | anotación sobre la salida, después |
| settings (diez pestañas) | fuera, salvo el estado de salidas en la barra | pantallas, perfiles, nube, IA, archivos |
| ventanas `output`, `media`, `pdf` | las ventanas de salida las posee `ih-output` | la consola no es el proyector. Muestra el slot y el estado |
| NDI, DeckLink, OMT, RTMP, remote, stage web, cam, MIDI, OSC, nube, IA | fuera de esta pantalla | siguen el plan de `ih-output`, `ih-net` e `ih-cloud` |

`ShowType` que la grilla de la primera consola entiende: canción (`show`), escritura, imagen, video, negro y logo. El resto (`pdf`, `ppt`, `screen`, `ndi`, `camera`, `player`, `overlay`, `effect`, `audio`, `folder`, `section`, `DIVIDER`, `show_placeholder`) no tiene tarjeta propia acá. Un proyecto que los traiga se puede rotular desde el snapshot el día que el motor los conozca; la consola no los edita.

## 5. Pedidos al motor

Lo que la consola necesita y ARCHITECTURE `11727d3` todavía no nombra, o nombra de dos formas. Ninguno de estos ítems se inventa como si ya fuera API.

1. **Un solo nombre para abrir.** La tabla §5 dice `ShowOpen`. La firma de §1.4 y la de §8 dicen `OpenShow { id, reply }`. Es el mismo comando. El enum tiene que quedar con uno. Este documento usa `OpenShow` cuando habla del oneshot, porque esa es la firma escrita.
2. **`EngineError::Busy` es la cola llena. `StoreError::SharingViolation` es el archivo bloqueado.** Son dos errores distintos. `try_send` mapea `TrySendError::Full` a `EngineError::Busy`. En un comando discreto el banner es «Motor ocupado. No se aplicó. Tocá de nuevo.». En `ShowSave`, `Busy` agenda un reintento con backoff del estado más nuevo (§3.5) y ese reintento no manda una `version` vieja. `SharingViolation` es «El archivo está en uso.» y no se reintenta como si la cola estuviera llena. El id desconocido y el delta inválido son `ProjectError`, no una variante más de `EngineError`. [BUGS.md](./BUGS.md) M4.
3. **`ProjectAdvance { delta: i32 }`.** La Etapa 2 avanza y retrocede. La tabla solo dice `ProjectAdvance`. Hace falta el signo: `1` siguiente, `-1` anterior. `ProjectSelectItem` elige la tarjeta y, en este diseño, la carga en la previa.
4. **Dos buses.** `Take` (corte) y `Fade { duration_ms }` copian la previa al programa. No están en la tabla §5. Sin ellos, la consola vuelve al comportamiento de hoy: el toque ya está al aire. Negro, logo y clear tampoco tienen comando. Hacen falta tres nombres, aunque sea `OutputClear { kind }`.
5. **Fader.** TESTING fija el test `coalesce_fader` sobre `SetFader`. El spike lo llamó `AudioGain` y `AudioMute` para poder pintar. El nombre de producto tiene que ser el del test, o el test tiene que renombrarse en el mismo PR. El nivel del medidor no viaja en ese comando: va por el `ArcSwap`. El evento versionado existe solo cuando el actor acepta la ganancia o el mute.
6. **`MediaThumb` sin PNG.** El comando ya está. La respuesta del oneshot tiene que ser un id de slot y una `generation`, y la UI lee los bytes del slot. Un `Vec<u8>` en el `Event` rompe el invariante de los frames.
7. **`ShowSave` y `ShowRename`.** El comando es `ShowSave { version, reply }` y el oneshot se completa en `ShowSaveFinished` (§9). `version` es la del documento. Por ruta, una `version` igual o más vieja responde `Superseded` y no se escribe (§12). `ShowRename` usa la misma cola FIFO. La UI trata `Superseded` como estado normal. `EngineError::Busy` reintenta con backoff el save más nuevo (§3.5).
8. **El `watch` no es un evento.** La UI de la consola se entera del slide por `SlideChanged`. El programa en vivo lo lee el render desde el `watch`. Un avance que solo pisa el `watch` y también emite evento contaría dos veces y la compuerta pediría snapshot en cada slide.

## 6. Licencias

El programa es GPL-3.0-only. La allowlist de `cargo deny` (ARCHITECTURE §1.2 y TESTING §11) ya acepta `Apache-2.0`, `GPL-3.0-only` y `GPL-3.0-or-later`, entre otras. No acepta una licencia propietaria.

ARCHITECTURE §14 dice que la expectativa es que GPUI y Slint caigan en GPL-3.0, y que si el commit elegido trae otra licencia se frena y lo ve el juez. Esta sección es ese aviso.

### GPUI es Apache-2.0

Verificado en el tag `gpui-v0.2.2`, commit `69e2130295c2649963eb639fc70b4f2ee8ea1624`:

- `crates/gpui/Cargo.toml` declara `license = "Apache-2.0"`.
- El texto está en `LICENSE-APACHE` de ese árbol (Copyright 2022–2025 Zed Industries, Inc.).

Enlaces en ese commit: [Cargo.toml](https://github.com/zed-industries/zed/blob/69e2130295c2649963eb639fc70b4f2ee8ea1624/crates/gpui/Cargo.toml) y [LICENSE-APACHE](https://github.com/zed-industries/zed/blob/69e2130295c2649963eb639fc70b4f2ee8ea1624/LICENSE-APACHE).

No es GPL-3.0. Apache-2.0 ya está en la allowlist. Es compatible para entrar a un programa GPL-3.0-only: el conjunto se distribuye bajo la GPL del programa y se conservan los avisos de Apache. No se relicencia GPUI. El juez lo tiene que ver porque §14 esperaba GPL en el toolkit, y este commit no lo es.

El crate `gpui` no alcanza para dar por verde el `cargo deny`. En el `Cargo.lock` del spike, `gpui` depende de `stacksafe` 0.1.4, que depende de `stacker` 0.1.25, que depende de `psm` 0.1.32, que depende de `ar_archive_writer` 0.5.5. El `Cargo.toml` de esa caja declara `license = "Apache-2.0 WITH LLVM-exception"`. Esa expresión no es el `Apache-2.0` de la allowlist. El día que GPUI entre a `/crates`, `cargo deny check` falla aunque `gpui` sea Apache-2.0. En ese PR, o se suma `Apache-2.0 WITH LLVM-exception` a la allowlist nombrando `ar_archive_writer` y el motivo, o se deja de arrastrar `psm`. No se corrió `cargo deny`: el `deny.toml` nace en `rust/1-workspace-ci`. El lock de Slint no trae `ar_archive_writer`.

### Slint se puede usar bajo GPL-3.0

Verificado en el tag `v1.19.1` (crate publicado, checksum `1c513481458768be8e3521948c1d00d3b90b6a56df93790a77773c69cbda1a60`):

- El `Cargo.toml` del crate declara `license = "GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0"`.
- El README de esa versión dice que hay tres licencias y se elige una. Para una aplicación de código abierto, la opción que nombra es la GNU GPLv3. El texto está en `LICENSES/GPL-3.0-only.txt` del mismo paquete.
- La Royalty-free es para aplicación cerrada de escritorio, móvil o web, con atribución. La Software-3.0 (`LicenseRef-Slint-Software-3.0.md`, versión 3.0.5 en ese tag) otorga el uso como parte de una aplicación de escritorio, móvil o web, o de un sistema embebido, con un plan pago. El embebido que se distribuye además paga regalías por unidad. No es «solo embebido».

Enlaces en el tag: [README, sección License](https://github.com/slint-ui/slint/blob/v1.19.1/README.md#license), [GPL-3.0-only.txt](https://github.com/slint-ui/slint/blob/v1.19.1/LICENSES/GPL-3.0-only.txt), [Royalty-free](https://github.com/slint-ui/slint/blob/v1.19.1/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md), [comercial](https://github.com/slint-ui/slint/blob/v1.19.1/LICENSES/LicenseRef-Slint-Software-3.0.md).

Este proyecto elige **GPL-3.0-only**. La Royalty-free y la comercial no se usan y no están en la allowlist. `cargo deny` acepta un `OR` cuando una de las ramas está permitida, así que el crate pasa por la rama GPL aunque las otras dos existan. El PR que agregue Slint a `/crates` tiene que decir esa elección en el `Cargo.toml` del binario y confirmarlo con `cargo deny`. No alcanza con «el deny quedó verde».

## 7. GPUI y Slint

Ninguno de los dos entra en `/crates` con este PR. Los dos spikes están en `rust/0-ui-spike-gpui`.

### Qué se fijó

| | GPUI | Slint |
| --- | --- | --- |
| Pin | git `rev = 69e2130295c2649963eb639fc70b4f2ee8ea1624` (tag liviano `gpui-v0.2.2`) | crates.io `1.19.1`, checksum de arriba |
| Dónde | `spikes/ui-gpui` | `spikes/ui-slint` |
| Features | Linux/FreeBSD: `font-kit`, `wayland`, `x11`. Windows: `font-kit`, `windows-manifest`. Sin `wayland` ni `x11` en Windows, porque arrastran crates de Unix | dos builds: `renderer-software` y `renderer-femtovg` (GPU). Los dos llevan `compat-1-2`, `std`, `backend-winit`. No se prenden juntos |
| Superficie | consola contra un actor en memoria: previa, programa, tarjetas, faders, compuerta de versión. La ventana muestra toolkit, renderer, escala, DPI y px lógicos y físicos | la misma lectura de toolkit, renderer, escala, DPI y tamaños. No habla con el motor |
| `unsafe` en nuestro código | `forbid(unsafe_code)` en `ih-model`, `ih-core` e `ih-ui`. `ih-app` usa `deny(unsafe_code)` y un solo `unsafe`: `MessageBoxW`, para avisar si la GPU no abre y salir con código 1 | el macro `slint!` de 1.19.1 emite `allow(unsafe_code)` alrededor de `ItemTreeVTable_static`. El crate usa `deny(unsafe_code)`. El `main` agrega el mismo `MessageBoxW` |
| Toolchain | rustc 1.100.1 y edition 2024 (`rust-toolchain.toml` y `Cargo.toml`, commit `39ceccd6`). GPUI de ese pin pide rustc ≥ 1.90 y edition 2024. Cargo no cambia de toolchain por una dependencia git | Igual: rustc 1.100.1 y edition 2024. Slint declara `rust-version = "1.95"`. `#[edition = "1.19"]` es la versión del markup de Slint, no la edition de Rust |
| Lock | Política, no un accidente: `libc` 0.2.189 y `mio` 1.2.4. `libc` 0.2.190 sacó `ENOATTR` en Linux y `xattr` 0.2.3 / `nix` de ese commit todavía lo nombran. `mio` 1.2.5 pide `libc ^0.2.190`. `Cargo.lock` no guarda comentarios: el workflow corre `cargo update --precise` de esas dos cajas y falla si el lock se mueve | el lock de crates.io, sin pin extra |

No se usó `main` de Zed. Ese árbol parte `gpui` y `gpui_platform`, y un spike que tiene que compilar en Windows y en Linux se cae si el pin flota.

El render de ese commit de GPUI en Windows es Direct3D 11 (`crates/gpui/src/platform/windows/direct_write.rs`, `ID3D11Device`). En Linux, con las features de arriba, es blade por Vulkan (Wayland y X11).

### Toolchain fijo

El proyecto usa rustc 1.100.1 y edition 2024. Es el pin de ARCHITECTURE §1.1 y §17 en `11727d3` (el squash incluye `48c702d`). Este PR no edita ese archivo. Los dos spikes lo escriben en `rust-toolchain.toml` (`channel = "1.100.1"`) y en el `toolchain:` del workflow (commit `17a969c8`). El workflow nombra ese número y corta si `rustc --version` no empieza con `rustc 1.100.1`.

En esta máquina, con rustc 1.100.1, serde 1.0.229 y serde_json 1.0.154, se releyeron los casos que distinguen la feature. Con `arbitrary_precision`, un `#[serde(flatten)] HashMap<String, f64>` sobre `{"key":1.0}` falla con `invalid type: map, expected f64`. El mismo JSON con `float_roundtrip` deserializa. El `u32` aplanado (`{"out":1,"inner":2}`) y los hermanos `u64`/`f64` deserializan con las dos features. El token `9007199254740993` queda en `u64` y `as_f64()` da `9007199254740992.0`. Un `1.5` o un `-1` en un campo `u64` es error de todo el valor. La fila del enum `untagged` de §1.3 no se reprodujo con la forma que se probó acá (un campo enum `untagged` más un `flatten` a `Map` deserializó con las dos features), así que esa fila sigue pendiente de la repetición en el PR de arquitectura. La documentación de `OpenOptionsExt::share_mode` en el tag `1.100.1` de Rust sigue diciendo que el default es `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE`. No se llamó a `CreateFile` desde esta máquina.

Antes de `rust/3-*` hay que decidir quién es dueño del event loop de las ventanas de salida. GPUI se queda con el loop de la plataforma en el hilo principal. Un segundo loop de winit en ese mismo hilo se cuelga en Windows. Las salidas pueden ser ventanas de GPUI, o `ih-output` puede abrir las suyas en otro hilo (`EventLoopBuilderExtWindows::with_any_thread`). La elección no está hecha ([BUGS.md](./BUGS.md) M2).

### Qué se midió en Linux, en esta máquina

rustc 1.100.1 y edition 2024 en nuestros crates.

- GPUI: `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (8 tests del actor, la compuerta y la cola) y `cargo run -p ih-app -- --self-test` imprimen éxito. `--self-test` no abre ventana.
- Slint: `cargo clippy --all-targets -- -D warnings`, `cargo test` (el binario no tiene tests de más) y `--self-test` imprimen `slint-self-test ok`. Tampoco abre ventana.

Eso no mide el arranque de la ventana ni un monitor. El linkeo de GPUI en esta imagen pidió `libstdc++`; `windows-latest` usa el toolchain de MSVC y no ese paquete.

### Evidencia en windows-latest

Los dos workflows están en la rama del spike y corren solo ahí (`on.push.branches: rust/0-ui-spike-gpui`). Cada uno hace `fmt`, `clippy -D warnings`, `test`, `build --release` y `--self-test`. El self-test no crea ventana: un runner de GitHub no tiene un escritorio confiable.

La ventana y el aviso de GPU están en `39ceccd6`. Los tres zip (GPUI, Slint software, Slint femtovg) salen de `17a969c8`: mismo código, y el workflow ya no toma el exit 1 del aviso como fallo del paso. rustc 1.100.1 y edition 2024. Los links están en [WINDOWS-CHECKLIST.md](./WINDOWS-CHECKLIST.md). El pin anterior, `2ce35400`, también corrió con `rustc 1.100.1 (20ddd0171 2026-11-25)`.

| Spike | Job | Run | `--self-test` | exe de release |
| --- | --- | --- | --- | --- |
| GPUI | `windows` en 11 min 11 s, conclusión `success`. El step `lock pins` pasó | [46192452186](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46192452186) | `self-test ok` en 41 ms | 11 525 632 bytes |
| Slint | `windows` en 4 min 54 s, conclusión `success` | [46192452210](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46192452210) | `slint-self-test ok` en 35 ms | 10 169 856 bytes |

Una corrida anterior, commit `392ce7fe`, con el mismo `rustc 1.100.1`, queda en [46189511503](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46189511503) (GPUI, 8 min 58 s, 37 ms, mismo tamaño de exe) y [46189511525](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46189511525) (Slint, 8 min 23 s, 39 ms, mismo tamaño).

Esos milisegundos son el arranque del proceso hasta salir de `--self-test`. No abren ventana, no crean un `HWND` y no llaman al toolkit: GPUI corre `ih_core::self_test` y Slint vuelve antes de `MainWindow::new`. No son el tiempo de mostrar la consola y no se comparan entre sí. El tamaño es el del `.exe` de release en el runner, sin instalador.

QA midió en esta misma VM, sobre el commit `392ce7fe`, release, con la página de caché fría. El RSS es `ru_maxrss`. El self-test en caliente (mediana de 5) dio 2,5 ms en GPUI y 2,2 ms en Slint; en frío, 13,8 ms y 9,0 ms. El RSS pico del self-test fue 7,5 MiB y 7,6 MiB. La ventana de Slint (`renderer-software`, 950×634) quedó en 18,0 MiB de RSS y 11,9 MiB de PSS. En ese commit, GPUI sin un ICD de Vulkan usable se caía con `NoSupportedDeviceFound` (`blade-graphics`). Desde `39ceccd6` ese caso muestra el aviso y sale con código 1 ([BUGS.md](./BUGS.md) M5). Con lavapipe, que es Vulkan por software y no D3D11, la consola de 1280×800 quedó en 130,6 MiB de RSS y 99,4 MiB de PSS. Esos números no se comparan entre sí ni contra los 300 MB: Slint no habla con el motor, y GPUI pide un cuadro por frame. No son uso de un culto, ni Windows, ni Iris Xe, ni el arranque de 1,5 s. La medición de la Parte C del checklist sigue sin hacerse.

### Corrida en la PC

La pasada de Antony está en [WINDOWS-CHECKLIST.md](./WINDOWS-CHECKLIST.md). No compila: baja los tres zip y anota pasa o no pasa. Hasta que esa planilla no esté llena, GPUI es una hipótesis de layout, no un pasa de QA.

Pendientes antes de la Etapa 5:

1. Slint con renderer GPU. El zip `iglesia-hub-slint-gpu` (femtovg) ya sale del workflow. Falta la corrida de ese exe en la checklist.
2. La corrida en Windows real con DPI mixto, que es la Parte B. Hace falta un monitor externo, o la escala de Windows distinta en el segundo monitor.

Si GPUI no pasa la checklist, la consola va con Slint.

### Recomendación

Hipótesis de layout, no un pasa de QA: la consola se dibuja con **GPUI**. La pantalla es un layout a medida y el spike ya habla el canal del actor. El pin es un commit, como pide ARCHITECTURE §1.5. Slint, con el exe de femtovg, es la otra columna de la checklist.

Si GPUI no pasa, se va con Slint. El verde de `windows-latest` no elige. La decisión la cierra la planilla, con la Parte B dejada en abierto si no hay segundo monitor.
