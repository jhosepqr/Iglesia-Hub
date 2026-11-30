# Arquitectura de la migración a Rust (Etapa 0)

Análisis del motor actual de Iglesia Hub (copia independiente de [FreeShow](https://github.com/ChurchApps/FreeShow), Electron + Svelte + TypeScript, GPL-3.0) y plan de reemplazo por un workspace Rust. Este documento no cambia el build de Electron. El plan de trabajo vigente está copiado tal cual en [PLAN.md](./PLAN.md). Donde este archivo precisa una frase del plan, manda esta precisión: está escrita para que QA pueda testearla sin interpretarla.

Snapshot analizado: FreeShow `1.6.8-beta.4` (`package.json`), commit `c8ec93ae` en `main`. Créditos: FreeShow / ChurchApps. La licencia del programa sigue siendo GPL-3.0 (`LICENSE` en la raíz). Los crates nuevos declaran `license = "GPL-3.0-only"`.

## 1. Decisiones cerradas

Estas decisiones quedan tomadas para las etapas siguientes. No se reabren en un PR de implementación salvo un hallazgo que las haga imposibles.

### 1.1 Workspace, toolchain y CI

- Toolchain fijado. `rust-toolchain.toml` lleva `channel = "1.100.1"` y los components `rustfmt` y `clippy`. MSRV = 1.100.1. Edition 2024: GPUI pide rustc >= 1.90 y edition 2024. Workspace en `/crates` (raíz del repo). No va en `engine/` ni en la raíz: el repo sigue siendo una app Electron, y `cargo` no debe mezclarse con `npm test`. Electron, Vite y `tsc` no leen `/crates`.
- `Cargo.lock` se commitea. Subir rustc es un PR propio, `rust/x-toolchain-bump`, con `clippy -D warnings` verde. No se sube de paso en otro PR.
- `libc` y `mio` van con pin exacto en el `Cargo.toml` del workspace, y el comentario de al lado dice el motivo: son los que exige el `rev` fijado de GPUI. El spike ya usa GPUI `69e2130`, `libc` 0.2.189 y `mio` 1.2.4. Esos dos pins solo se mueven en el mismo cambio que mueve el pin de GPUI.
- Este PR (Etapa 0) es solo documentación. **El primer PR de la Etapa 1, `rust/1-workspace-ci`, trae el workflow de CI.** Hasta entonces no hay `Cargo.toml` ni `.github/workflows` nuevos.
- CI en GitHub Actions, matrices `windows-latest` y `ubuntu-latest`, en cada PR contra `rust-migration`:
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `cargo deny check`
- Cero `unsafe` en crates de producto. El único `unsafe` permitido es FFI documentado dentro de crates `*-sys`, aislados y apagados por defecto detrás de features. El crate seguro que los consume no reexporta punteros.

### 1.2 Licencias (`cargo deny`)

El programa es GPL-3.0-only. La allowlist de `cargo-deny` (archivo `deny.toml` que crea `rust/1-workspace-ci`, no este PR) acepta solo licencias compatibles con esa GPL:

| SPDX que entra en la allowlist | Notas |
| --- | --- |
| `MIT` | |
| `Apache-2.0` | |
| `BSD-2-Clause`, `BSD-3-Clause` | la familia BSD de 2 y 3 cláusulas |
| `MPL-2.0` | copyleft de archivo; compatible con GPL-3.0 |
| `LGPL-2.0-only`, `LGPL-2.1-only`, `LGPL-2.1-or-later`, `LGPL-3.0-only`, `LGPL-3.0-or-later` | |
| `GPL-3.0-only`, `GPL-3.0-or-later` | la del propio proyecto |
| `Unicode-3.0` | `unicode-ident` y el resto de crates `unicode-*` |
| `ISC` | `ring` |
| `Zlib` | `libz-sys` y la pila de compresión (`flate2` y similares) |
| `BSL-1.0` | Boost Software License 1.0, usada por crates del ecosistema |
| `CC0-1.0` | dedicación al dominio público, usada por crates del ecosistema |

Esas cinco últimas van en la allowlist desde el primer `deny.toml`. Sin ellas, `cargo deny` de la Etapa 1 falla en cuanto el workspace depende de `unicode-ident`, `ring`, `libz-sys` u otros crates que las declaran. `cargo deny` sigue fallando si aparece cualquier otra licencia. `Unicode-DFS-2016` no entra en esta lista: si un crate la exige, se agrega en ese PR con el nombre del crate y el motivo. No se aceptan licencias propietarias, `GPL-2.0-only` (incompatible con GPL-3.0) ni `AGPL` sin una decisión del juez.

**NDI y DeckLink son SDK propietarios.** No se redistribuyen, no se commitean headers ni DLL, y no entran en la allowlist.

- Integración por carga dinámica en runtime con `libloading`.
- El usuario instala el runtime (NDI Runtime, Desktop Video de Blackmagic). Si la DLL no está, la feature queda inactiva y el resto de la app arranca.
- Crates `ih-output-ndi-sys` e `ih-output-decklink-sys`: ahí vive el `unsafe`, detrás de features `ndi` y `decklink` que **no** son default. `ih-output` expone una API segura y compila en CI sin los SDK.
- OMT (`openmediatransport`) se trata igual hasta confirmar su licencia: feature `omt`, crate `ih-output-omt-sys`, sin vender el binario del SDK. Si la licencia resulta ser una de la allowlist, se puede enlazar de forma normal; hasta esa confirmación, carga dinámica.

FFmpeg, si se enlaza, tiene que ser un build LGPL o GPL (entra en la allowlist). Un build con `--enable-nonfree` o codecs patentados no se redistribuye. El binario `ffmpeg.exe` que FreeShow ya descarga en runtime (`src/electron/streaming/ffmpegManager.ts`) es otra opción y no mete `unsafe` en nuestro código; ver §13.

### 1.3 Serde y criterio de compatibilidad para QA

`ih-model` e `ih-store` usan `serde` + `serde_json` con las features **`preserve_order`** y **`float_roundtrip`**. **`arbitrary_precision` queda apagada.** Prenderla otra vez rompe el parseo de números en los tipos que usan `#[serde(flatten)]` o un enum `untagged` (abajo).

Reglas de los tipos que se escriben de vuelta a disco:

- Campos que FreeShow puede omitir: `#[serde(default)]`. En la práctica son `Option<T>` o el tipo cuyo `Default` es el valor ausente.
- **No** se usa `#[serde(deny_unknown_fields)]` en esos tipos. `deny_unknown_fields` rechaza la clave antes de que `flatten` pueda guardarla, y el round-trip pierde datos. Un test de CI falla si alguien lo agrega a un tipo de archivo.
- Campos desconocidos: `#[serde(flatten)] extra: serde_json::Map<String, serde_json::Value>` en cada nivel que hoy es un objeto abierto (`Show`, `Slide`, `Item`, `Layout`, `SlideData`, `Media`, `Project`, `Bible`, y los JSON de stores). Al serializar, `flatten` los escribe de nuevo. Con `preserve_order`, ese `Map` es un `IndexMap`: `Map::remove` hace `swap_remove` y mueve la última clave al hueco, así que reordena `extra` al reescribir. Sacar una clave de `extra` es `shift_remove`. La feature se unifica en todo el workspace: cualquier crate que use `serde_json::Map` hereda esto.
- No se usa `skip_serializing_if` para “limpiar” el archivo. Un `false`, un `0` o un `{}` que estaban en el JSON tienen que seguir estando. `skip_serializing_if = "Option::is_none"` solo en `Option` que representa ausencia real (FreeShow no escribe la clave). Un `Option` que se deserializó por `default` porque la clave faltaba se serializa como ausencia, no como `null`, salvo que el archivo original tuviera `null` (en ese caso el tipo es `Option<Option<T>>` o se conserva el `Value`).
- `#[serde(default)]` sobre un `String` o un `bool` no se usa: inyectaría `""` o `false` al reescribir y cambiaría el archivo. El default vive en el accessor (`show.origin()`), no en el JSON.

**Criterio de QA (no es igualdad de bytes).** El plan dice “byte-equivalente semántico”. La definición operativa, que pisa esa frase, es:

> Dos documentos son compatibles si su JSON normalizado es semánticamente equivalente. No se compara el archivo byte a byte.

`semantic_eq(a, b)`:

- Objetos: mismas claves, comparación recursiva, **el orden de las claves no importa**.
- Arrays: mismo largo, mismo orden, comparación recursiva.
- Números: se comparan por valor, no por la grafía (`1.50` y `1.5` no deciden el pasa/no pasa). `1` y `1.0` son el mismo valor. Entre un `u64`/`i64` y un `f64`, `semantic_eq` convierte los dos a `f64` y compara esos bits. El detalle del entero exacto está más abajo.
- Strings: igualdad exacta de code points. No se normaliza Unicode (ni NFC ni NFD) para decidir igualdad.
- `null` y clave ausente **no** son iguales.
- El round-trip de un archivo no editado es `semantic_eq(parse(original), parse(serialize(parse(original))))`.
- Un campo desconocido presente en el original tiene que seguir presente y con el mismo valor.

`preserve_order` existe para que un camino que reescribe el `serde_json::Value` original (archivo abierto y guardado sin edición de modelo) mantenga el orden de inserción y los diffs de git sean chicos. No es parte del criterio de aceptación. Los structs serializan sus campos en el orden de la declaración y después el `extra`; eso puede reordenar claves y sigue siendo un round-trip válido.

**Por qué `float_roundtrip` y no `arbitrary_precision`.** FreeShow escribe JSON con `JSON.stringify`. Cada número del archivo es un `f64` de JavaScript. Un entero por encima de 2^53 ya llegó redondeado; `Date.now()` entra en 2^53. `float_roundtrip` hace que el **parseo** de un `f64` reproduzca el bit pattern (el `0.1` que escribió JS). Sin la feature el parseo puede quedar a 1 ULP. La escritura de un `f64` ya usa ryu y emite la grafía más corta que reproduce el valor; la feature no se saca “porque igual escribe bien”. `arbitrary_precision` no recupera dígitos que JS nunca tuvo.

Con `arbitrary_precision`, un número que el parser no entrega como `u64`/`i64`/`f64` exacto se pasa a `deserialize_any` como un mapa de un solo campo, clave `$serde_json::private::Number` (`ParserNumber::String` → `visit_map` en `de.rs` de serde_json; `Number::deserialize_any` cae al mismo mapa). El buffer interno de serde —el que usan `#[serde(flatten)]` hacia un mapa de números y los enums `untagged`— le muestra ese mapa al deserializador tipado, y el campo falla con `invalid type: map, expected …`.

Verificado el 2026-11-28 con serde 1.0.229 y serde_json 1.0.154 (prueba local, no está en el repo). El toolchain del proyecto es 1.100.1:

| Entrada | `arbitrary_precision` | `float_roundtrip` |
| --- | --- | --- |
| `#[serde(flatten)] HashMap<String, f64>` sobre `{"key":1.0}` (serde-rs/json#1157, sigue abierto) | `invalid type: map, expected f64` | deserializa |
| struct con un campo `#[serde(untagged)]` y otro `#[serde(flatten)] extra: Map` | no matchea ninguna variante | deserializa |
| flatten de un struct con un `u32` (`{"out":1,"inner":2}`, serde-rs/json#721) | deserializa en esta versión | deserializa |
| `u64` / `f64` hermanos de un `flatten` a `Map<String, Value>` (`timestamps.created`, `chords[].pos`, `volume: 0.5`) | deserializa en esta versión | deserializa |

El fallo ya no está en “cualquier número al lado de flatten”: en esta pareja de crates el `u32` aplanado y los hermanos tipados pasan. Sigue estando en el camino que bufferiza el número (`flatten` de un mapa de `f64`, enum `untagged`). El modelo de `.show` usa las dos cosas: `extra` aplanado y enums abiertos (`Media`, tipos de ítem). Por eso la feature queda apagada, no “prendida con cuidado”.

**Enteros con todos los dígitos, y `JSON.stringify` en los `f64`.** Un entero que serde_json guarda como `u64` o `i64` se reescribe con `to_string()`, en un campo tipado (`timestamps.created`, `chords[].pos`) y también en `extra` y en un `Value`. No se mira si entra exacto en `f64`: `9007199254740993` sigue `9007199254740993` y `u64::MAX` sigue `18446744073709551615`. Un `f64` (`volume`, `speed`, un `1e3`, un `-0`, un `18446744073709552000` que no entra en `u64`) sale como `JSON.stringify` (`ryu-js`): `1e3` sale `1000`, `-0` sale `0`, `1e21` sale `1e+21`. Un campo `f64` se compara como `f64` y se escribe igual: `1` sigue `1`, no `1.0`.

`semantic_eq` entre un `u64`/`i64` y un `f64` convierte los dos a `f64` y compara esos bits. Así un `u64` exacto `9007199254740993` y el `f64` que JavaScript habría producido de ese literal se consideran el mismo número en el cruce de tipos. Verificado con serde_json 1.0.154: el token `9007199254740993` queda en `u64` y `as_f64()` da `9007199254740992.0`. `JSON.stringify` de ese literal en Node ya emite `9007199254740992`, porque en JS nunca hubo otro valor. Al guardar, el entero que entró en `u64`/`i64` se reescribe con todos los dígitos. `-1` en un campo `i64` es válido.

En `ih-model` (`rust/1-model-show`) un escalar, un mapa, una lista o un struct anidado es `Lenient<T>`. El objeto show de la tupla no: `["id",null]`, `["id",[1,2]]` y `["id","x"]` siguen siendo `Shape`. Si el token es `T`, queda `Valid`. Si es otro tipo JSON, queda `Raw` con el texto original y al serializar sale byte a byte: `meta.CCLI` numérico, `notes: 5`, `private: "true"`, `name: 12`, `timestamps.created: "1700"`, `slides` como array, `items` como objeto, `tags` como string. Eso no es `ParseError` del documento. El motivo (`TypeMismatch` o `RawFallback`) vive en la variante. Se lee con `as_valid()` y `as_raw()`, que devuelven `Option`: un `Raw` no entra en pánico. `U64Field` es `Lenient<u64>`: `Valid` si el token es un entero sin signo canónico (también por encima de 2^53, y se reescribe sin `.0`) y `Raw` en cualquier otro caso (`1.5`, `1.50`, `-1`, `1e2`, un string, un bool). No se trunca a `1` ni pasa a `0`. `parse_show_parsed` devuelve `Parsed { value, diagnostics }`. Los avisos se arman recorriendo el árbol (`slides.s.items[0]`), sin estado global en el `Deserialize`. Una clave conocida duplicada sigue fallando en `parse_show`. El rescate es solo de ese objeto: last-wins con los tokens crudos (un `1.50` del costado no pasa por `Value`) y un `DuplicateKey`. `parse_show_compat` avisa `DuplicateKeys`. El parser no escribe el archivo.

`rust/1-model-show` afirma lo mismo que el plan de pruebas: `f64_roundtrip_timestamps_and_pos`, `u64_rejects_fraction_and_negative`, `f64_roundtrip_float_bits` y `u64_above_mantissa_stays_exact` (`big = 9007199254740993`, 2^53+1: el campo `u64` y `extra` se reescriben `9007199254740993`). El caso que distingue las features (enum `untagged` o `flatten` de un mapa de `f64`, mensaje `invalid type: map`) vive en `crates/ih-serde-regression`. Ese paquete no es miembro del workspace: si lo fuera, Cargo unificaría `arbitrary_precision` en `ih-model`. Tiene su `Cargo.lock` y el CI lo testea aparte. `cargo tree -e features -i serde_json` del workspace y de `-p ih-model` no puede listar esa feature.

### 1.4 Actor, eventos y frames

El estado del motor vive en **un solo actor**. No hay `Arc<Mutex<_>>` ni `Arc<RwLock<_>>` del documento compartido con la UI, con el hilo de render ni con el de decodificación.

- La UI y el resto de los crates mandan `Command` por `tokio::sync::mpsc` acotado.
- El actor emite hechos chicos del documento por `tokio::sync::broadcast`. Cada `Event` lleva `version: u64`.
- El snapshot y cualquier respuesta puntual van **dentro del comando**, por `tokio::sync::oneshot`. No viajan por el broadcast. Un remote lento que se atrasa pediría el snapshot, lo recibiría tarde por el mismo canal y volvería a disparar `Lagged`.
- La UI no lee structs internos. Aplica eventos, o pide un `Snapshot` por oneshot.

**Invariante: un incremento de versión es un evento de broadcast.** Si `version` pasa de `n` a `n+1`, el actor emite exactamente un `Event` con esa versión. Un hueco (`version != last + 1`) significa que ese receptor perdió un hecho, y entonces pide snapshot. El hueco es la red de seguridad, no el camino normal del slide.

Lo que solo circula por el `watch` del slide en vivo (el frame lógico que leen `ih-render` e `ih-output`) **no incrementa** la versión del documento. Si un cambio de reproducción tiene que ser observable como hecho (el ítem activo del proyecto, el slide que la UI de edición muestra), ese cambio es el único evento de ese incremento. No hay un segundo canal que también suba la versión.

`RecvError::Lagged` no se ignora y no se “sigue desde el último”. El receptor hace esto:

1. Loguea `tracing::warn` con la cantidad de eventos perdidos.
2. Descarta su estado local derivado de eventos.
3. Manda `Command::RequestSnapshot { reply }` y espera el `Snapshot` en ese `oneshot`.
4. Aplica el snapshot y, a partir de ahí, descarta eventos con `version <= snapshot.version`. Si un evento posterior no es `last + 1`, pide snapshot de nuevo.

Orden de enganche, en §8: primero `subscribe()`, después el snapshot. Al revés se pierden los eventos que ocurrieron entre el snapshot y la suscripción.

API mínima (firmas de referencia, no código de este PR):

```rust
pub enum Command {
    RequestSnapshot { reply: oneshot::Sender<Snapshot> },
    ShowSave { version: u64, reply: oneshot::Sender<Result<(), StoreError>> },
    ShowRename { id: ShowId, new_name: String, reply: oneshot::Sender<Result<(), StoreError>> },
    OpenShow { id: ShowId, reply: oneshot::Sender<Result<ShowFile, EngineError>> },
    // el resto de las respuestas puntuales llevan su oneshot; ver §5 y §15
}

pub enum Event {
    // hechos chicos. No hay variante Snapshot ni Reply.
    ShowSaved { version: u64, id: ShowId },
    OutputDisplaced { version: u64, id: OutputId },
}

pub struct EngineHandle {
    commands: mpsc::Sender<Command>,
}

impl EngineHandle {
    /// Receptor nuevo. Se llama antes de pedir el snapshot.
    pub fn subscribe(&self) -> broadcast::Receiver<Event>;
}
```

`Snapshot` es un DTO de solo lectura (shows recortados, proyecto activo, salidas lógicas) y viaja solo por el oneshot. No contiene `Sender`, ventanas ni frames. La UI, que no corre dentro de tokio, no hace `.await` de ese oneshot: en un frame posterior mira `try_recv` (§9).

**Los frames de video y de render no entran al actor ni al broadcast de eventos.** Un frame 1080p a 60 Hz saturaría el canal, dispararía `Lagged` en la UI y metería el documento detrás del pixel. El camino de frames es otro:

- `ih-render` e `ih-output` comparten una textura `wgpu` (o un slot “último frame”) por salida. El productor pisa el frame anterior. No hay cola de frames hacia la UI.
- El slot es `arc_swap::ArcSwap<Frame>` (o una textura GPU con un generation counter). No es un mutex del estado del motor y la UI no lo usa para leer el show.
- El actor solo recibe metadatos cuando hace falta: `Command::OutputPresented { output_id, generation }` o un evento `OutputStatus` a pocos Hz. Esos mensajes no llevan píxeles.
- El preview de la UI muestra la textura o un thumbnail generado en el hilo de media, no un `Event` con un PNG embebido.

### 1.5 La UI no es dependencia del motor

`ih-model`, `ih-store`, `ih-core`, `ih-bible`, `ih-import`, `ih-render`, `ih-media`, `ih-output`, `ih-audio`, `ih-net` y `ih-cloud` **no** dependen de GPUI, Slint ni de `ih-ui`. `ih-core` es la API que Frontend consume. `ih-app` es el binario que, en la Etapa 5, arranca la UI.

GPUI, si se elige, se declara en `ih-ui` como dependencia **git con `rev` fijado a un commit** (no a una rama). El SHA lo elige el prototipo de Frontend y queda en el `Cargo.toml` de `ih-ui`. Este documento no inventa ese SHA.

La decisión GPUI vs Slint **no se cierra acá**. Depende del prototipo de Frontend en Windows: varias pantallas y DPI mixto (un monitor al 100 % y otro al 150 % o 175 %). El motor no se entera del resultado. Ver §14.

### 1.6 Ajustes justificados al listado de crates del plan

El listado de [PLAN.md](./PLAN.md) se mantiene. Estos agregados son el mínimo para cumplir las reglas de arriba:

| Crate | Por qué no está en la lista base y por qué existe |
| --- | --- |
| `ih-ui` | Librería de UI, separada de `ih-app`. Frontend la posee. El bin no arrastra el toolkit hasta la Etapa 5. |
| `ih-cli` | El plan lo pide en la Etapa 2 (“CLI de prueba”). Binario sin UI para cargar un proyecto y avanzar slides. |
| `ih-output-ndi-sys`, `ih-output-decklink-sys`, `ih-output-omt-sys` | Único lugar del `unsafe` FFI. Features off por defecto. |
| `ih-media-sys` | Solo si el prototipo elige `ffmpeg-next` y hay que envolver FFI. Si se usa el `ffmpeg.exe` externo, este crate no se crea. |

SQLite (`rusqlite`) dentro de `ih-store` es un **índice local nuevo** (caché de textos, ledger de sync, catálogo de backups), con migraciones. FreeShow no guarda el show en SQLite. `better-sqlite3` hoy solo lee bases ajenas al importar (OpenLP, EasyWorship, SoftProjector). Esas bases las lee `ih-import`, en solo lectura, no `ih-store`.

Para la búsqueda, `ih_store::SearchIndex::open(data_path, database_path)` abre un archivo de caché local por biblioteca y reconstruye en una transacción el índice FTS5 de id, nombre y letra desde los `.show`. Si se borra la caché, la próxima apertura la recrea. Los shows que no se pueden cargar quedan fuera y se cuentan en `skipped_shows()`. La biblioteca GPUI filtra las tarjetas por id con un índice SQLite temporal que se construye en segundo plano en la primera búsqueda de cada ventana.

## 2. Inventario del motor actual

El proceso de Electron es el “main”. La ventana principal y cada ventana de salida son renderers Chromium con stores de Svelte. No hay un motor separado del proceso de UI: la lógica de shows, proyectos y la salida en vivo está partida entre `src/electron`, `src/frontend` y `src/types`.

### 2.1 `src/electron` — proceso main

| Ruta | Responsabilidad |
| --- | --- |
| `src/electron/index.ts` | Arranque, ventanas main/loading, registro de canales IPC, GPU, `powerSaveBlocker`, protocolo `freeshow-protected`. |
| `src/electron/preload.ts`, `webrtcPreload.ts` | Puente del renderer. El preload de salida mapea el anillo de frames (`osr-capture`). |
| `src/electron/IPC/main.ts` | Canal `MAIN`: request/reply con `listenerId` y push `webContents.send`. |
| `src/electron/IPC/responsesMain.ts` | Tabla de handlers de `Main.*` (shows, biblias, pantallas, MIDI, sync, archivos). |
| `src/electron/data/store.ts` | `electron-store`. Qué JSON existe y si es portable. |
| `src/electron/data/save.ts` | Escritura de stores, `.show` y `.fsb`. Un flag `isSaving` **descarta** un save concurrente. |
| `src/electron/data/defaults.ts` | Defaults de settings, grupos de canción (verse, chorus, …), biblias API. |
| `src/electron/data/backup.ts`, `zip.ts` | Zip de backup (`yazl`/`yauzl`). Shows en `SHOWS/<nombre>.show`. Formato viejo `SHOWS_CONTENT`. |
| `src/electron/data/import.ts` | Lectura de PPT, Word, SQLite, MDB, zip, protobuf de ProPresenter 7. |
| `src/electron/data/bibleDetecter.ts` | Heurística de tipo de biblia por substrings del contenido. |
| `src/electron/utils/files.ts` | Carpetas de datos, lectura/escritura, `parseShow` / `loadShows`, búsqueda de media perdida. |
| `src/electron/utils/shows.ts` | `trimShow`, rename, delete (comprueba que el id del archivo coincida). |
| `src/electron/output/` | Ventanas de salida, bounds, visibilidad, captura, NDI/OMT/Blackmagic/RTMP enganchados al ciclo de vida. |
| `src/electron/output/ppt/` | PowerPoint vía el paquete `slideshow` y conversión a show. |
| `src/electron/capture/` | Captura de la ventana de salida. `senderWorker.ts` corre en `worker_threads`. `StreamReceiverHost` en `utilityProcess`. |
| `src/electron/ndi/`, `omt/`, `blackmagic/` | Send/receive NDI (`grandiose`), OMT, DeckLink (`macadam`). |
| `src/electron/streaming/` | RTMP (`ffmpeg` externo), WebRTC/WHIP, grabación de salida. |
| `src/electron/audio/` | Metadatos, now playing, Opus (`@discordjs/opus`), Icecast. |
| `src/electron/timecode/` | LTC (`libltc-wrapper`) y MTC (MIDI vía `jzz`). |
| `src/electron/utils/midi.ts` | Entradas/salidas MIDI con `jzz`. |
| `src/electron/utils/api.ts`, `oscPatch.ts` | OSC con `osc-js`. |
| `src/electron/servers.ts` | Express + socket.io para remote, stage, controller y output stream. |
| `src/electron/data/bonjour.ts` | mDNS del servicio `_freeshow._udp`. En macOS usa `dns-sd` nativo. |
| `src/electron/cloud/` | Sync con ChurchApps (zip + `SyncLedger`) y Google Drive. |
| `src/electron/contentProviders/` | Planning Center, ChurchApps, OnStage, Canva, Amazing Life. OAuth y construcción de shows. Queda fuera del motor Rust hasta la Etapa 6 como integración, no como formato de disco. |
| `src/electron/ai/` | STT local (sherpa/nemotron en `utilityProcess`) y LLM por HTTP. No es parte de las etapas 1–4. |
| `src/electron/utils/updater.ts` | `electron-updater`. Etapa 7. |

### 2.2 Lógica compartida que también es motor

Hoy vive en el renderer porque los stores de Svelte son el estado en memoria. Al migrar, esa lógica se muda al actor; la UI solo manda comandos.

| Ruta | Responsabilidad |
| --- | --- |
| `src/types/` | Contratos: `Show.ts`, `Bible.ts`, `Scripture.ts`, `Projects.ts`, `Output.ts`, `Stage.ts`, `Settings.ts`, `Save.ts`, `Main.ts`, `History.ts`, `Audio.ts`, `IPC/`. |
| `src/frontend/stores.ts` | Estado en memoria de toda la app. |
| `src/frontend/utils/save.ts` | Arma el `SaveData` que el main escribe a disco. |
| `src/frontend/classes/Show.ts` | `ShowObj`, show nuevo (layout vacío, `meta`/`slides`/`media` vacíos). |
| `src/frontend/utils/createData.ts` | `createDefaultShow` y templates de fábrica (incluye el show “welcome” y templates de escritura). |
| `src/frontend/components/helpers/show.ts`, `setShow.ts`, `shows.ts`, `showActions.ts` | Abrir, recortar, editar, variables dinámicas. |
| `src/frontend/show/slides.ts` | Manipulación de layouts, padres/hijos, reorder. |
| `src/frontend/components/helpers/output.ts` | Estado de lo que está “en salida” (slide, background, overlays). Es lógica de sesión, no de archivo. |
| `src/frontend/converters/` | Importadores. Pasan a `ih-import`. |
| `src/frontend/utils/search.ts` | Búsqueda: minúsculas, NFD, strip de diacríticos. Es índice, no formato de disco. |
| `src/frontend/IPC/main.ts`, `responsesMain.ts` | El otro lado del canal `MAIN`. |

`src/server` no es el motor: son clientes web. Ver §4.

### 2.3 Hilos hoy (de dónde sale el modelo de concurrencia)

| Dónde corre | Qué hace |
| --- | --- |
| Event loop del main (libuv) | IPC, stores, ventanas, la mayor parte de `src/electron`. Un solo hilo JS. |
| `worker_threads` (`src/electron/capture/senderWorker.ts`) | Encode/envío NDI-OMT-RTMP, `sharp` para escalar, `osr-capture`. |
| `utilityProcess` | Recepción NDI/OMT (`streamReceiverProcess.ts`); STT nemotron. |
| Proceso GPU / renderer de Chromium | Una `BrowserWindow` por salida, más una superficie offscreen de captura si la salida se comparte. |
| Proceso hijo | `ffmpeg.exe` para RTMP; `dns-sd` en macOS. |
| Renderer de la UI | Stores de Svelte. Se habla con el main por IPC, no por memoria compartida, salvo el anillo de frames de `osr-capture`. |

`UV_THREADPOOL_SIZE` se sube a 32 al arrancar (`index.ts`) porque la captura y el envío NDI se pisan con el pool por defecto de 4.

Ese reparto se conserva en Rust: el actor es el equivalente del documento que hoy está en los stores; los hilos de captura y decode son el equivalente del worker. No se unifica todo en el runtime de tokio. El decode y el present van en hilos propios (`std::thread`), y solo el control (abrir, cerrar, cambiar de slide) entra por el `mpsc`.

## 3. Formatos en disco y en memoria

### 3.1 Dónde están los archivos

`productName` es `FreeShow` (`config/building/electron-builder.yaml`). `electron-store` sin `cwd` usa `app.getPath("userData")` (en Windows, `%APPDATA%\FreeShow`).

La raíz de datos de usuario es `config.dataPath`. Si no está, `getDefaultDataFolderRoot()` usa `Documents/FreeShow` y, si no se puede escribir, cae a userData (`src/electron/utils/files.ts`, `dataFolderNames`).

```
%APPDATA%\FreeShow\                 no portable
  config.json                       dataPath, bounds de la ventana, GPU, flags
  settings.json                     salidas, idioma, carpetas de media, puertos
  shows.json                        caché recortada (minificada)
  history.json                      undo/redo (se borra si pasa de 30 MB)
  media.json                        estilos por archivo de media (minificada)
  cache.json                        texto de búsqueda
  cache_sync.json
  usage.json
  error_log.json
  DRIVE_API_KEY.json
  ACCESS.json                       secretos de providers

<Documents>\FreeShow\               dataPath
  Shows\*.show
  Bibles\*.fsb
  Config\
    settings_synced.json            categorías, grupos, timers, variables, scriptures, …
    themes.json
    projects.json                   projects, folders, projectTemplates
    stage.json
    overlays.json
    templates.json
    events.json
  Backups\*.zip
  Media\  Online\  Exports\  Imports\  Lessons\
  Planning Center\  Recordings\  Audio\  Cloud\
```

Portable vs no portable está en `storeFilesData` (`src/electron/data/store.ts`). Los portables se copian en el zip de sync. `SETTINGS` y `SHOWS` (la caché) no. Al restaurar un backup se **borran** `dataPath` y `showsPath` de settings para no pisar la máquina (`backup.ts`).

`electron-store` usa notación por puntos en todas las stores excepto `MEDIA` (`accessPropertiesByDotNotation: false`). Una clave con un punto en `SETTINGS` se parte en objetos anidados. En `MEDIA` el punto es parte del path. `ih-store` no puede usar una librería que parta claves por `.` en el índice de media.

Varios JSON van minificados (`JSON.stringify` sin espacios): `shows`, `history`, `media`, `cache`, `usage`. El resto usa el pretty-print de electron-store (2 espacios). Los `.show` y `.fsb` son compactos: `JSON.stringify([id, value])` en `save.ts`.

### 3.2 Show (`.show`) — formato real

No es un objeto suelto. Es un **array JSON de dos elementos**: `[id, show]`. El `id` es el de la librería. `Show.id` en el tipo TypeScript está documentado como “no se debería persistir”, pero a veces aparece. El nombre del archivo es `(show.name || id) + ".show"`, no el id (`save.ts`). Renombrar el show renombra el archivo (`renameShows`).

Ejemplo mínimo, el que construye `ShowObj` (`src/frontend/classes/Show.ts`):

```json
["uid-del-show", {
  "name": "",
  "private": false,
  "category": null,
  "settings": { "activeLayout": "uid-layout", "template": "default" },
  "timestamps": { "created": 1700000000000, "modified": null, "used": null },
  "quickAccess": {},
  "meta": {},
  "slides": {},
  "layouts": {
    "uid-layout": { "name": "Default", "notes": "", "slides": [] }
  },
  "media": {}
}]
```

Un show de canción real agrega, dentro de `slides[<id>]`:

- `group` (`"verse"`, `"chorus"`, … o `null`), `color`, `globalGroup`, `notes`, `items`.
- Cada `item` de texto tiene `style` (CSS en string: `top:…;left:…;width:…`), `align`, `lines[]`.
- Cada `line` tiene `align` y `text[]` de `{ "value", "style" }`, y a veces `chords[]` de `{ "id", "pos", "key" }`.
- `pos` es un índice de **unidades de código UTF-16** (índice de string de JavaScript), no un índice de scalar de Rust ni un grapheme. Ver §11.
- `layouts[<id>].slides[]` es la secuencia: `{ "id": "<slideId>", "disabled"?, "children"?, "nextTimer"?, "transition"?, "overlays"?, "audio"?, "actions"?, "background"? }`. `background` apunta a una clave de `show.media`.
- `show.media[<id>]` guarda `path` o `id` con el path absoluto del archivo, `type`, `loop`, `muted`, a veces `base64` o `cloud`.

El tipo completo está en `src/types/Show.ts` (`Show`, `Slide`, `Item`, `Line`, `Layout`, `SlideData`, `Media`, `Transition`, `Timeline`, `Action`). Hay campos marcados deprecated (`timerId` pre 1.5.0, `Recording`, `animate` en actions, `outputStyle`). Hay que aceptarlos al leer. No hace falta escribirlos en shows nuevos, pero un round-trip de un archivo viejo los conserva vía `extra` o vía el campo si todavía está en el struct.

`loadShows` (`files.ts`) no valida el schema. Si `parseShow` devuelve algo cuyo `[1]` es truthy, entra a la librería. Si el id está duplicado entre archivos, **reescribe el archivo** con un id nuevo. Eso es una mutación al leer: `ih-store` en la Etapa 1 no la replica (la lectura de la carpeta real es de solo lectura). La política de ids duplicados se decide en la Etapa 2, cuando el actor ya puede avisar a la UI.

Caché en memoria: `shows.json` guarda `TrimmedShow` (`name`, `category`, `timestamps`, `quickAccess`, y si aplican `origin` / `private` / `locked`). El show completo se lee del `.show` al abrirlo. `cache.json.text` es el texto de las líneas en minúsculas, para buscar (`getTextCacheString`).

### 3.3 Canciones y letras

No hay un archivo “canción” distinto del `.show`. Una canción es un show con `category` (por defecto la categoría `song` de `settings_synced.json`), `meta` (`title`, `artist`, `author`, `composer`, `publisher`, `copyright`, `CCLI`, `year`, `key`, `number`) y slides agrupados.

Los importadores producen ese mismo `Show` y después `save.ts` lo escribe como `.show`. No hay que persistir ChordPro ni ProPresenter como formato propio.

### 3.4 Biblias

Archivo: `Bibles/<nombre>.fsb`, mismo sobre que el show: `JSON.stringify([id, bible])` (`save.ts`, `saveScripture`). Al importar, `importFSB` acepta también un objeto suelto (`bible[1] || bible`) en `src/frontend/converters/bible.ts`. El show **no** acepta objeto suelto: `parseShow` usa `[1]` y un objeto se descarta.

`src/types/Bible.ts` describe el JSON local: `name`, `metadata`, `copyright`, `books[].chapters[].verses[]` con `number` y `text` (a veces `value`). El código de escritura tipa contra `json-bible/lib/Bible`, que es el mismo shape más campos de esa librería. Esos campos extra se preservan con `flatten`, no se recortan al tipo local.

En `settings_synced.json`, `scriptures` es el índice (id, nombre, copyright, a veces `api: true` para biblias que no están en disco). `scriptureSettings` guarda plantilla, versos por slide y el divisor de referencia. Las biblias marcadas `api` no tienen `.fsb`.

Detección de formatos ajenos: `src/electron/data/bibleDetecter.ts` (Zefania, OSIS, OpenSong, Beblia, SoftProjector, Wordproject, BibleQuote, iBible, SQLite, MDB). Los conversores están en `src/frontend/converters/`.

### 3.5 Proyectos, settings, media

`projects.json`:

```json
{
  "projects": {
    "id": {
      "name": "Domingo",
      "created": 1700000000000,
      "parent": "folder-id",
      "shows": [
        { "id": "show-id", "type": "show", "layout": "layout-id" },
        { "id": "C:\\Media\\loop.mp4", "type": "video", "name": "loop.mp4" }
      ]
    }
  },
  "folders": { "folder-id": { "name": "2026", "parent": "" } },
  "projectTemplates": {}
}
```

Para `type` `image` | `video` | `audio` | `pdf` | `ppt`, el `id` del ítem **es el path** (`Projects.ts`, `ShowType` en `Show.ts`). Esos paths son datos de usuario, con todas las formas de §12.

`settings.json` guarda `outputs` con `bounds` `{x,y,width,height}` en coordenadas de escritorio virtual (pueden ser negativas), `screen` (id de display de Electron, string o `null`), `boundsLocked`, `style`. El default de fábrica es 1920×1080 en `0,0` (`defaults.ts`). Esas coordenadas no son portables entre máquinas: al abrir la carpeta en otra PC hay que reubicar, no reescribir el archivo solo por haberlo leído.

`media.json` mapea path → estilo (fit, loop, volume, crop, tags, codec cache). Las claves son paths. No partir por `.`.

Overlays, templates, themes, stage y events son mapas `id → documento` en su JSON. `StageLayout` está en `src/types/Stage.ts`. `History` (`src/types/History.ts`) mezcla un formato viejo (`History`) y uno nuevo (`HistoryNew` con `version`). `ih-core` implementa undo en memoria; el archivo `history.json` se lee si está bien formado y se puede regenerar. No es un golden de round-trip de la Etapa 1.

### 3.6 Riesgos de compatibilidad que ya están en el código

- `parseJSON` (`files.ts`) ante un JSON inválido corta en el primer `}}]` y suma 3 caracteres, y reintenta. Puede aceptar un archivo truncado y tirar el resto, o fallar y dejar el show fuera de la librería **sin borrar el archivo**. Settings inválidos sí se borran (`store.ts`, `checkStores`).
- El save concurrente se pierde (`isSaving` en `save.ts`). Acá el último comando de esa ruta se escribe; uno más viejo, todavía en la cola, se descarta antes de escribir (§12).
- Windows: `safeStoreSet` reintenta `EPERM` (archivo bloqueado o de solo lectura). El reemplazo atómico reintenta con tope y, si un lector externo no comparte el delete, termina en `StoreError::SharingViolation` (§12).
- Nombres de archivo: `sanitizeFileName` quita `<>:"/\|?*` y controles ASCII, y los puntos o espacios finales. `saveShow` **no** pasa el nombre por esa función: un show llamado `CON` o `Canción.` depende de lo que haga Win32. Ver §12.
- El filesystem de Windows no distingue mayúsculas. El `Map` de `loadShows` sí. `A.show` y `a.show`, y `Canción.show` en NFC y en NFD, son `StoreError::NameCollision` (§12): dos paths en el error, sin reescritura y sin fundirlos en un id. En NTFS la mayúscula es el mismo archivo; NFC y NFD son dos archivos y pueden ser dos shows.
- Números de JSON mayores que 2^53 no son exactos en JS (`JSON.stringify(9007199254740993)` ya sale `9007199254740992`). Si el texto trae el entero, serde_json lo guarda en `u64` exacto, también por encima de 2^53, y al guardar se reescriben esos dígitos (§1.3). Los timestamps de `Date.now()` entran en el rango seguro y se tipan `u64`, no `f64`.

## 4. `src/server`

Apps Svelte servidas por Express como estáticos y habladas por socket.io. Las crea `createServers()` en `src/electron/servers.ts`. Comparten componentes en `src/server/common` (iconos, helpers, transpose de acordes, audio del stream).

| App | Ruta | Puerto | Qué hace hoy | Destino |
| --- | --- | --- | --- | --- |
| Remote | `src/server/remote` | 5510 (`REMOTE`) | Control remoto: shows, letras, escritura, proyectos, media, auth por contraseña. Cliente en `util/socket.ts`. | `ih-net` sirve el build actual en la primera vuelta de la Etapa 6. No se reescribe a GPUI. |
| Stage | `src/server/stage` | 5511 (`STAGE`) | Pantalla de escenario: layouts, ítems (reloj, notas, próximo slide, metrónomo), contraseña por layout, TTS del browser. | Igual: servir el frontend existente. El contenido de stage sale del snapshot del actor. |
| Controller | `src/server/controller` | 5512 (`CONTROLLER`) | Superficie chica: pide `OUTPUT_FRAME` (thumbnail) y manda `ACTION`. | `ih-net`. El thumbnail sale del slot de frames, no del broadcast del actor. |
| Output stream | `src/server/output_stream` | 5513 (`OUTPUT_STREAM`) | Recibe `STREAM` (frames) y audio opcional (`common/util/audioStream.ts`). | `ih-net` + el slot de frames. |
| Cam | `src/server/cam` | **no está levantado** | Manda `CAM` / `STREAM` con `canvas.toDataURL`. En `servers.ts` la línea `CAM: 5513` está comentada y el puerto 5513 es el output stream. | No se migra como protocolo vivo. Si se revive, es un puerto nuevo, no 5513. |

`ipcMain.on(REMOTE|STAGE|CONTROLLER|OUTPUT_STREAM)` reenvía el mensaje al socket.io de ese nombre. El renderer de Electron es quien traduce el estado de la app a esos mensajes. En Rust, `ih-net` se suscribe a eventos del actor (y al slot de frames para los dos streams) y habla WebSocket. No hace falta imitar socket.io si los frontends de `src/server` se adaptan a un WS con el mismo `channel` / `data`. Esa adaptación es de la Etapa 6; hasta entonces esos frontends siguen corriendo sobre Electron.

## 5. IPC actual y cómo se agrupa en la API Rust

Canales de `src/types/Channels.ts`, registrados en `index.ts` y `servers.ts`:

| Canal | Transporte | Uso |
| --- | --- | --- |
| `MAIN` | `ipcMain` ↔ ventana principal | Casi toda la API. Enum `Main` en `src/types/IPC/Main.ts` (push y request) y `ToMain` en `src/types/IPC/ToMain.ts` (main → UI). |
| `OUTPUT` | `ipcMain` ↔ ventanas de salida | Crear/mover/mostrar salidas y reenviar el estado de slide a la ventana. `OutputHelper.receiveOutput`. |
| `EXPORT` | `ipcMain` | Exportar shows. |
| `CLOUD` | `ipcMain` | Drive y sync. |
| `NDI`, `OMT`, `BLACKMAGIC`, `AUDIO` | `ipcMain` | Dispositivos. |
| `REMOTE`, `STAGE`, `CONTROLLER`, `OUTPUT_STREAM` | `ipcMain` → socket.io | §4. |
| `LOADED`, `WEBRTC_*`, `WHIP_*` | canales sueltos | Arranque y streaming. |

`toApp()` (`index.ts`) es un push viejo. El camino actual es `sendMain` / `sendToMain`.

Agrupación en comandos del actor (el nombre del comando, no el string IPC):

| Grupo | Hoy | Comandos / eventos |
| --- | --- | --- |
| Librería | `SHOWS`, `SHOW`, `SAVE`, `REFRESH_SHOWS`, `DELETE_SHOWS`, `FULL_SHOWS_LIST` | `LibraryList`, `ShowOpen`, `ShowSave`, `ShowRename`, `ShowDelete` |
| Proyecto | stores `PROJECTS`, salida en vivo en el renderer | `ProjectOpen`, `ProjectSelectItem`, `ProjectAdvance` |
| Escritura | `BIBLE`, `READ_BIBLES_FOLDER` | `BibleOpen`, `BibleQuery` (lo resuelve `ih-bible` y el actor publica el resultado) |
| Settings | `SETTINGS`, `SYNCED_SETTINGS`, `GET_STORE_VALUE` | `SettingsGet`, `SettingsSet` |
| Salidas (control, no frames) | `OUTPUT` `CREATE`, `TOGGLE_OUTPUTS`, `UPDATE_BOUNDS`, `GET_DISPLAYS` | `OutputsApply`, `DisplayLayoutChanged` |
| Media (control) | `DOES_MEDIA_EXIST`, `LOCATE_MEDIA_FILE`, `GET_THUMBNAIL` | `MediaLocate`, `MediaThumb` |
| Undo | `HISTORY` | `Undo`, `Redo` |
| Sync | `CLOUD_SYNC`, `CAN_SYNC` | etapa 6, crate `ih-cloud` |
| Red | servers | etapa 6, `ih-net` observa eventos; no es un comando de cada tecla |

La UI manda un comando con `try_send` y sigue (§9). El broadcast lleva el hecho (`ShowSaved { version, id }`, `OutputDisplaced`, `EngineError` cuando es un fallo que todos tienen que ver). El resultado puntual —el snapshot, el show que se acaba de abrir, el error de *ese* `OpenShow`— vuelve por el `oneshot::Sender` que viaja dentro del comando (`RequestSnapshot { reply }`, `OpenShow { id, reply }`). No hay un `Reply { request_id }` en el broadcast, y no hay un `invoke()` que bloquee el hilo de GPUI: el hilo de la UI guarda el `Receiver` y en un frame posterior llama `try_recv`. El timeout de 15 s de `requestToMain` pasa a ser “en este frame todavía no llegó”.

## 6. Tabla de formatos para QA

Ruta del parser/escritor que manda hoy, y crate que lo reemplaza. “Lee” incluye el detect si el archivo no es FreeShow.

| Formato | Lectura actual | Escritura actual | Crate |
| --- | --- | --- | --- |
| `.show` `[id, show]` | `src/electron/utils/files.ts` `parseShow`, `parseJSON`, `loadShows` | `src/electron/data/save.ts` `saveShow` | `ih-model` + `ih-store` |
| Caché `shows.json` | `src/electron/data/store.ts`; recorte en `src/electron/utils/shows.ts` `trimShow` | `store.ts` / `loadShows` | `ih-store` (se puede reconstruir; no es fuente de verdad) |
| Texto de búsqueda `cache.json` | `files.ts` `getTextCacheString` | `loadShows` | `ih-store` índice; la normalización de búsqueda copia `src/frontend/utils/search.ts` `formatSearch` |
| `.fsb` `[id, bible]` | `src/electron/IPC/responsesMain.ts` (abre el `.fsb`); `src/frontend/converters/bible.ts` `importFSB` | `save.ts` `saveScripture` | `ih-model` + `ih-store`; consultas en `ih-bible` |
| Biblias ajenas (Zefania, OSIS, Beblia, OpenSong, SoftProjector) | `src/electron/data/bibleDetecter.ts`; `src/frontend/converters/zefaniaBible.ts`, `osisBible.ts`, `bebliaBible.ts`, `opensong.ts` | se escriben como `.fsb` | `ih-import` → `ih-model` |
| `projects.json` | `store.ts` clave `PROJECTS` | `save.ts` vía `_store` | `ih-model` + `ih-store` |
| `settings.json` | `store.ts` `SETTINGS` (userData) | igual | `ih-store` |
| `settings_synced.json` | `store.ts` `SYNCED_SETTINGS` | igual | `ih-store` |
| `themes.json`, `overlays.json`, `templates.json`, `stage.json`, `events.json` | `store.ts` | igual | `ih-model` + `ih-store` |
| `media.json` | `store.ts` `MEDIA` (sin dot-notation) | igual | `ih-store`; el decode lo hace `ih-media` |
| `config.json` | `store.ts` `config` | igual | `ih-store` (solo `dataPath` y flags de arranque que sigan teniendo sentido) |
| `history.json` | `store.ts` `HISTORY` | igual | `ih-core` (modelo de undo nuevo; lectura best-effort) |
| Backup `.zip` | `src/electron/data/backup.ts`, `zip.ts` (`yauzl`) | `backup.ts` (`yazl`) | `ih-store` |
| Backup legado `SHOWS_CONTENT` (mapa id → show, no tupla) | `backup.ts` `restoreShows` | ya no se escribe | `ih-store` solo lectura |
| ChordPro, txt, csv | `src/frontend/converters/chordpro.ts`, `txt.ts`, `csv.ts` | producen `.show` | `ih-import` |
| ProPresenter (protobuf) | `src/electron/data/import.ts` `decodeProto`; protos en `public/proto/*.proto`; `src/frontend/converters/propresenter.ts` | producen `.show` | `ih-import` |
| EasyWorship / OpenLP / SoftProjector (SQLite) | `import.ts` `specialImports.sqlite`; `easyworship.ts`, `openlp.ts`, `softprojector.ts` | producen `.show` | `ih-import` (`rusqlite` de solo lectura) |
| MediaShout (`.mdb`) | `import.ts` `specialImports.mdb`; `mediashout.ts` | producen `.show` | `ih-import` |
| Word (`.doc`/`.docx`) | `import.ts` `specialImports.word` | el texto cae en `convertTexts` | `ih-import` |
| PowerPoint | `src/electron/output/ppt/pptToShow.ts`; `src/frontend/converters/powerpoint/` | producen `.show` o ítem de proyecto | `ih-import` (etapa posterior a txt/ChordPro; el paquete `slideshow` es nativo y frágil) |
| SongBeamer, EasySlides, Quelea, VerseVIEW, VideoPsalm, OpenSong songs | `src/frontend/converters/songbeamer.ts`, `easyslides.ts`, `quelea.ts`, `verseview.ts`, `videopsalm.ts`, `opensong.ts` | producen `.show` | `ih-import`, después de los cinco prioritarios del plan |
| Proyecto/template/overlay FreeShow exportados | `src/frontend/converters/project.ts`, `importHelpers.ts` | reescriben el JSON de la store | `ih-store` |
| PDF | `import.ts` deja el path; el renderer pide `PDF_TO_IMAGE` | imágenes | `ih-media` (etapa 4), no `ih-import` de texto |
| Audio tags | `src/electron/audio/audio.ts`, `nowPlaying.ts` (`music-metadata`) | `media.json` | `ih-media` |
| MP4 codecs / subtítulos | `files.ts` `getMediaCodec`, `getMediaTracks` (`mp4box`) | caché en `media.json` | `ih-media` |

## 7. Dependencias nativas → Rust

Riesgo: bajo (reemplazo maduro), medio (hay que envolver o el comportamiento cambia), alto (SDK propietario, binario frágil o no hay equivalente claro).

| Dependencia actual | Dónde | Reemplazo | Riesgo |
| --- | --- | --- | --- |
| `better-sqlite3` | `import.ts`, solo lectura de bases ajenas | `rusqlite` en `ih-import` (lectura) y, aparte, en `ih-store` como índice nuevo | Bajo para leer. No hay schema FreeShow que migrar. |
| `electron-store` | `data/store.ts` | JSON + `serde` en `ih-store`. Escritura atómica (§12) también para `.show`, `projects.json` y `media.json`, no solo para estas stores. Reintento ante `EPERM`/`EACCES` | Medio. Hay que respetar portable/no portable, minify vs pretty, y no partir claves de `media.json` por `.` |
| `grandiose` (NDI) | `capture/streamReceiverProcess.ts`, `ndi/` | `libloading` en `ih-output-ndi-sys`, feature off | Alto. SDK propietario, no se redistribuye. Sin la DLL del usuario, NDI no existe y la app igual arranca. |
| `macadam` (DeckLink) | `blackmagic/` | `libloading` en `ih-output-decklink-sys`, feature off | Alto. Igual que NDI. El SDK es distinto por versión de Desktop Video; se carga en runtime y se prueba contra la DLL instalada, no en CI. |
| `openmediatransport` | `omt/` | `ih-output-omt-sys` con el mismo patrón hasta ver la licencia | Alto hasta confirmar licencia y estabilidad del protocolo. |
| `sharp` | `capture/senderWorker.ts` (escala frames y thumbnails) | crate `image` para thumbnails; el escalado de frames en vivo va en GPU (`wgpu`) | Medio. `sharp` es libvips nativo; en Windows el binario precompilado duele. No se porta. |
| `libltc-wrapper` | `timecode/LTC.ts` | crate `ltc` o un `ih-timecode-sys` mínimo si no hay binding mantenido. Vive detrás de `ih-net` | Medio. FFI de audio en tiempo real; no pasa por el actor. |
| `jzz` | `utils/midi.ts`, `timecode/MTC.ts` | `midir` en `ih-net` | Medio en Windows (WinMM vs WASAPI, nombres de puerto). Se prueba con un loop virtual, no en CI headless si no hay dispositivo. |
| `osc-js` | `utils/api.ts`, `oscPatch.ts` | `rosc` en `ih-net` | Bajo. |
| `mdb-reader` | `import.ts` (MediaShout) | lector Jet/MDB en Rust, o un parser acotado a las tablas que `mediashout.ts` usa. No ACE/ODBC como dependencia de instalación | Alto. El formato Access es el punto frágil del import. Golden chico y sintético, no una base de un usuario. |
| `word-extractor` | `import.ts` | `docx`/ZIP+XML para `.docx`. `.doc` OLE es best-effort y puede quedar “no soportado” con error tipado | Medio en docx, alto en doc binario. |
| `yauzl` / `yazl` | `data/zip.ts` | `zip` (crate) en `ih-store` | Bajo. Cuidado con zip-slip (paths `..`) al restaurar backups. |
| `mp4box` | `files.ts` | el demux del backend de media elegido en §13 | Medio. Hoy solo mira codecs y pistas de subtítulos, no decodifica el video entero. |
| `music-metadata` | `audio/audio.ts`, `nowPlaying.ts` | `lofty` o `symphonia` para tags | Bajo. |
| `socket.io` + `ws` + `express` | `servers.ts` | `axum` + WebSocket en `ih-net`. Los frontends de `src/server` se sirven como estáticos | Medio. El protocolo de mensajes (`channel`/`data`) se puede conservar sin socket.io. |
| `bonjour-service` | `data/bonjour.ts` | `mdns-sd` en `ih-net` | Medio en Windows (firewall, varias interfaces). El caso macOS de no pelear con `mDNSResponder` no bloquea la Etapa 1. |
| `electron-updater` | `utils/updater.ts` | instalador + updater en `ih-app`, Etapa 7. No entra en el workspace de la Etapa 1 | Alto como producto, fuera de alcance ahora. |
| `exif` | `files.ts` `readExifData` | `kamadak-exif` cuando `ih-media` lea fotos | Bajo. |
| `protobufjs` | `import.ts` `decodeProto`, `public/proto/` | `prost` generado desde esos `.proto` en `ih-import` | Medio. Los `.proto` del repo son la fuente. |
| `@discordjs/opus` | `audio/processAudio.ts` | `audiopus` o el encoder del backend de media, solo si el stream de etapa lo sigue necesitando | Medio. |
| `osr-capture` | captura de la ventana Chromium | desaparece con la ventana Electron. El frame nace en `wgpu` | n/a (no se porta). |
| `ffmpeg` externo | `streaming/ffmpegManager.ts` | ver §13 | Medio. Ya es un binario que el usuario o la app descarga. |

Otras dependencias de `package.json` que no son el motor de archivos (`firebase`, `axios`, `@googleapis/drive`, `sherpa-onnx-node`, `libspotifyctl`, `pusher-js`) quedan en `ih-cloud` o fuera de las etapas 1–4.

## 8. Workspace `/crates`

```
crates/
  Cargo.toml                 workspace, members, resolver 2
  deny.toml                  lo crea rust/1-workspace-ci
  rust-toolchain.toml        channel = "1.100.1", rustfmt, clippy
  ih-model/
  ih-store/
  ih-core/
  ih-import/
  ih-bible/
  ih-render/
  ih-media/
  ih-output/
  ih-output-ndi-sys/         feature, no default
  ih-output-decklink-sys/
  ih-output-omt-sys/
  ih-audio/
  ih-net/
  ih-cloud/                  opcional, no requerido para arrancar
  ih-cli/                    bin
  ih-ui/                     sin dependencia desde el motor
  ih-app/                    bin
```

Errores: `thiserror` en librerías, `anyhow` solo en `ih-cli` e `ih-app`. Logs: `tracing`. Async de control: `tokio`. Rutas de API pública: `camino::Utf8PathBuf`. En el borde Win32: `dunce` (ver §12).

Dependencias entre crates, de abajo hacia arriba:

```
ih-model
  ← ih-store, ih-import, ih-bible, ih-render, ih-media
ih-store + ih-model
  ← ih-core
ih-core
  ← ih-output, ih-audio, ih-net, ih-cloud, ih-cli, ih-app
ih-render, ih-media
  ← ih-output          (frames por textura, no por ih-core)
ih-ui
  ← ih-app             (ih-ui habla con EngineHandle; no al revés)
```

`ih-output` depende de `ih-core` solo para el handle de comandos y para suscribirse a eventos de estado. Los píxeles no cruzan esa arista.

### API pública de cada crate (firmas de referencia)

`ih-model` — tipos y parseo puro, sin I/O:

```rust
pub fn parse_show(bytes: &[u8]) -> Result<ShowFile, ParseError>;
pub fn write_show(file: &ShowFile) -> Result<Vec<u8>, ParseError>;
pub fn semantic_eq(a: &serde_json::Value, b: &serde_json::Value) -> bool;
```

`ih-store` — carpeta FreeShow, sin actor:

```rust
pub fn open_root(path: &Utf8Path) -> Result<DataRoot, StoreError>;
impl DataRoot {
    pub fn list_shows(&self) -> Result<Vec<TrimmedShow>, StoreError>;
    /// Por id, no por nombre de archivo. El mapa id → path vive en ih-store.
    pub fn read_show(&self, id: &ShowId) -> Result<ShowFile, StoreError>;
    pub fn write_show(&self, file: &ShowFile) -> Result<(), StoreError>; // etapa posterior a la lectura
}
```

El archivo en disco se llama `(name || id) + ".show"` (`save.ts`). El nombre cambia cuando el usuario renombra el show. Quien llama a `read_show` pasa el `Show.id`. El mapa id → path vive dentro de `ih-store`. `A.show`/`a.show`, y `Canción.show` en NFC y en NFD, son `StoreError::NameCollision`: no se reescribe nada y no se funden en un id (§12). La comparación NFC + case fold de «¿es el mismo medio?» no elige el `.show`.

`ih-core`:

```rust
pub fn spawn(root: DataRoot) -> EngineHandle;
// EngineHandle::subscribe(&self) -> broadcast::Receiver<Event>
// EngineHandle::try_send(Command) -> Result<(), EngineError>
// TrySendError::Full del mpsc se ve en la UI como EngineError::Busy.
// StoreError::SharingViolation es el archivo bloqueado. No es Busy.
// Command::RequestSnapshot { reply: oneshot::Sender<Snapshot> }
// Command::OpenShow { id, reply: oneshot::Sender<Result<ShowFile, EngineError>> }
```

`spawn` devuelve solo el handle. Cada cliente llama `subscribe()` y recibe su propio `Receiver`. Devolver un único `Receiver` desde `spawn` deja a la UI, a `ih-net` y al test compartiendo un canal que solo uno puede recibir.

Orden, siempre: `subscribe()` y **después** `RequestSnapshot`. El cliente tira los eventos con `version <= snapshot.version`. Pedir el snapshot primero y suscribirse después pierde los hechos que el actor emitió en el medio.

`ih-bible`:

```rust
pub fn lookup(bible: &Bible, r: &Reference) -> Result<Passage, BibleError>;
pub fn search(bible: &Bible, query: &str) -> Vec<Hit>;
```

`ih-import`:

```rust
pub fn import_path(path: &Utf8Path) -> Result<ImportOutput, ImportError>;
// ImportOutput::Shows(Vec<ShowFile>) | ::Bible(BibleFile) | ::Unsupported { format }
```

`ih-render` e `ih-output` no se firman en detalle hasta la Etapa 3. El contrato que no cambia: ningún `Vec<u8>` de frame viaja dentro de `Event`.

`ih-cli`:

```text
ih-cli open <data-root> project <id>
ih-cli next
ih-cli snapshot
```

## 9. Concurrencia del motor

### Qué es el actor

Un task de tokio dueño de `EngineState` (librería cargada, proyecto abierto, undo, salidas lógicas). Nadie más tiene `&mut EngineState`. No se clona el estado para “irle a mirar un campo” desde la UI.

- Comandos: `mpsc` con capacidad acotada (p. ej. 256). Desde la UI siempre `try_send`. El hilo de GPUI (o Slint) no es un contexto de tokio: `send().await` no tiene runtime ahí y, si se lo empuja a uno, el frame espera la cola. `blocking_send` congela ese hilo y, llamado desde un runtime, puede panic. Cola llena: `try_send` devuelve `TrySendError::Full` y la UI lo ve como `EngineError::Busy` («motor ocupado»), o junta el gesto (un fader se queda con el último valor) y reintenta en un frame posterior. El frame no espera. `EngineError::Busy` no es `StoreError::SharingViolation`: ese nombre es solo el archivo bloqueado (§12).
- El último `ShowSave` de una ruta se escribe si su `version` es la más nueva. Eso corrige el `isSaving` de `save.ts`, que descartaba el save concurrente. Uno más viejo, todavía en la cola, se descarta antes de escribir (§12). Si `try_send` devolvió `TrySendError::Full`, el `ShowSave` no entró. La UI tiene a lo sumo un pendiente por show y el reintento manda el estado más nuevo, no el que falló. No se cambia la espera del `mpsc` por una espera del `oneshot`: la UI también mira `try_recv` en un frame posterior.
- Eventos: `broadcast` con capacidad acotada (p. ej. 64). Hechos chicos del documento, cada uno con la versión que ese hecho incrementó (§1.4). Ni pixels, ni snapshot, ni la respuesta de un comando.
- I/O de disco: el actor **no** hace `.await` de un `spawn_blocking` dentro del loop. Un save a `Z:\` no puede dejar `ProjectAdvance` esperando el disco. El loop sigue; el worker avisa con un mensaje (`ShowSaveFinished { id, result }`) cuando termina. El `oneshot` del comando se completa en ese mensaje. El actor no hace `std::fs` en el task async.
- `ShowSave`: **escrituras serializadas por ruta, gana el último comando.** Gana la versión más nueva; si dos traen la misma `version`, se queda la ya aceptada (la que llegó primero) y la otra es `Superseded`. Cada ruta es una cola FIFO con un solo writer. El pendiente de `version` mayor reemplaza a los encolados que todavía no empezaron; esos reciben `Superseded`. El que ya está escribiendo termina, y después arranca ese pendiente. Cada `ShowSave` lleva la `version` del documento y los bytes de ese momento. El hash y el mtime base se actualizan después de cada replace propio, así que tres saves seguidos no devuelven `Conflict` (§12, `consecutive_saves_no_self_conflict`). Un reintento no pisa uno más nuevo (`retried_save_does_not_override_newer`). `ShowRename` usa la misma cola (§12).
- Undo/redo: pila dentro del actor (`History` de hoy). Un comando `Undo` emite exactamente un evento, con la versión nueva.

### Qué no corre en el actor

| Trabajo | Dónde | Cómo se entera el actor |
| --- | --- | --- |
| Decode de video/audio | hilo de `ih-media` | comandos `MediaOpen` / `MediaStop`; ningún buffer vuelve |
| Composición de slides | hilo de `ih-render` (`wgpu`) | el actor le pasa un snapshot del slide por un canal **aparte** (`watch` del `SlideView` actual), no por el broadcast de la UI |
| Present en cada monitor | hilo de `ih-output` | textura compartida; status a pocos Hz |
| NDI / DeckLink / OMT | hilos del `*-sys`, arrancados por `ih-output` | igual, metadatos |
| MIDI, OSC, LTC, sockets | tasks de `ih-net` | traducen a `Command` (un note-on puede ser `TriggerAction`) |
| UI GPUI o Slint | hilo de la UI | `try_send` al `EngineHandle`, `subscribe()` para los hechos, `try_recv` del oneshot en un frame posterior |

El `watch` del slide actual es estado de reproducción, lo escribe solo el actor (o un task de playback que el actor posee) y lo leen render y output. Sigue siendo un dueño único. No es un mutex compartido con la UI. Un avance que solo pisa ese `watch` no incrementa la versión del documento y no emite evento. La UI de edición se entera por el evento del hecho que sí cambió el documento (`SlideChanged` con su versión), y el programa en vivo lee el `watch`.

### `Lagged` y resincronización

`broadcast` entrega el mismo evento a la UI, a `ih-net` y a quien se suscriba. Un cliente lento (remote por Wi-Fi, UI ocupada) recibe `RecvError::Lagged(n)`.

Contrato:

- El cliente tira lo que estaba aplicando.
- Manda `Command::RequestSnapshot { reply: oneshot::Sender<Snapshot> }`. El snapshot de ese cliente no entra al broadcast: otro suscriptor no lo recibe y un receptor lento no lo vuelve a perder.
- El actor responde por ese oneshot con la versión **actual**, no con la que el cliente perdió.
- El cliente ignora eventos con `version <= snapshot.version`.
- Si entre el pedido y el snapshot se cuela otro `Lagged`, repite el pedido. Un solo snapshot en vuelo por cliente (un oneshot abierto).

El snapshot no incluye frames ni el bitmap de la salida. Incluye ids, nombres, el ítem activo del proyecto, el slide lógico en salida y el estado de las salidas (bounds, display id, `displaced`). Quien necesite la imagen se engancha al slot de la salida.

Los eventos están versionados aunque el snapshot exista, porque un cliente que no perdió nada aplica el delta y no pide el documento entero en cada tecla.

### Por qué no un `Arc<Mutex>` con la UI

La UI de GPUI corre en su hilo y no puede quedarse bloqueada en un lock que el hilo de disco o el de NDI también toman. El código actual ya es de mensajes (IPC). El actor conserva eso dentro del proceso. Un mutex compartido reintroduce el orden de locks entre el present de un monitor y un save a un disco de red. El mutex, si aparece, es privado **dentro** de un hilo que ya es el dueño (por ejemplo el ring del decoder) y no cruza hacia `ih-ui`.

## 10. Salidas y video en Windows

### Cómo funciona hoy

Cada salida habilitada es una `BrowserWindow` sin marco, `alwaysOnTop`, `skipTaskbar`, transparente, `enableLargerThanScreen` (`src/electron/utils/windowOptions.ts`, `outputOptions`). Las coordenadas son las del escritorio virtual: un monitor a la izquierda del primario tiene `x` negativo. `Screens.svelte` y `OutputSelector.svelte` dibujan ese arreglo.

Hay dos modos (`OutputLifecycle.ts`):

- Salida visible: la ventana se pone en los bounds del monitor y se captura con `capturePage` en píxeles de dispositivo.
- Salida invisible / de captura (NDI, OMT, WebRTC, RTMP, Blackmagic): ventana offscreen. `OutputBounds.getRenderBounds` divide ancho y alto por el `scaleFactor` del display que intersecta esos bounds, porque `capturePage` devuelve píxeles físicos. Con un monitor al 150 %, una salida de 1920×1080 configurada se crea más chica para que la captura siga siendo 1920×1080. Si la ventana está visible, no se divide: tiene que tapar el monitor.

`setBounds` se llama tres veces (ya, +10 ms, +80 ms) porque en Windows la primera a menudo no aplica (`OutputBounds.updateBounds`).

DPI mixto: el factor sale de `screen.getDisplayMatching(bounds)`. Si los bounds quedan fuera de todo monitor, Electron devuelve el display “más cercano” (en la práctica, a menudo el primario). El tamaño de la captura puede cambiar solo porque el monitor de destino se fue.

Varias salidas: una ventana cada una, más una superficie de captura compartida si varias salidas pueden compartir el mismo render (`RenderGroups`, solo con textura compartida de GPU y sin Blackmagic).

### Qué pasa hoy si se desconecta un monitor

`OutputLifecycle.initListeners` registra:

| Evento Electron | Qué hace |
| --- | --- |
| `display-metrics-changed` | a los 500 ms, `restoreAllOutputBounds` |
| `display-added` | al segundo, `restoreAllOutputBounds` |
| `display-removed` | `restoreAllOutputBounds` inmediato |

`restoreAllOutputBounds` recorre las salidas. Si la ventana ya está destruida, **no la recrea**. Si no hay `intendedBounds`, no hace nada.

`OutputVisibility.resolveOutputBounds` decide el rect:

1. `boundsLocked`: se quedan las coordenadas guardadas, aunque ya no haya monitor ahí. La ventana puede quedar fuera de la vista.
2. Si el centro del rect cae dentro de algún display que sigue conectado, se conserva.
3. Si no, y `output.screen` coincide con el id de un display que sigue, se salta a los bounds de ese display (pantalla completa de ese monitor, no el rect anterior).
4. Si no, se conservan los bounds viejos. No hay salto automático al primario en un unplug. El salto al “segundo monitor” solo ocurre al **encender** la salida con `autoPosition`, con más de un display, y no en macOS (`getSecondDisplay` solo si hay exactamente dos).

Además, al encender: si hay un solo display y es el auto-arranque, la salida no se muestra (no tapar la ventana de edición). Si el rect cubriría más del 50 % de la ventana principal, no está locked y no es `force`, se oculta y se manda `error.display`.

`alignWithScreens` (comando explícito del usuario) salta cada salida no locked y no invisible al display más cercano del centro de la ventana.

Hueco actual: un unplug que destruye la `BrowserWindow` deja la salida muerta hasta que el usuario la vuelve a activar. No hay estado `displaced`. El id de `screen` de Electron no es estable entre reinicios ni, a veces, entre unplug y replug.

### Comportamiento que va a tener `ih-output`

La Etapa 3 lo testea con un `DisplaySource` falso, sin GPU, antes de hablar con el driver.

- El estado lógico de la salida (bounds, `bounds_locked`, `screen_id`, `displaced`) vive en el actor. El hilo de present solo ejecuta.
- Detección: el backend de ventana (el que elija el prototipo de Frontend, más `WM_DISPLAYCHANGE` si hace falta) manda `Command::DisplaysChanged { displays }`. No se consulta el driver desde el actor.
- Unplug del display asignado:
  1. No se borra la salida ni su contenido.
  2. Si `bounds_locked`, se marca `displaced` y se deja de presentar. No se inventa otro monitor.
  3. Si no: se busca el mismo `screen_id`; si no está, un display que contenga el centro; si no está, se marca `displaced` y se deja de presentar. No se salta al primario solo por quedar libre.
  4. Se emite `Event::OutputDisplaced { id, version }` para que la UI avise.
- Replug: si vuelve un display con el mismo id, o con los mismos bounds guardados al momento del unplug, se limpia `displaced` y se vuelve a presentar sin que el usuario rearme la salida.
- La ventana de edición no se tapa: la regla del 50 % se conserva al **mostrar**, no durante un unplug (ahí la salida ya se retiró).
- Video: el decoder sigue si la salida es de NDI/archivo; el present a un monitor que ya no está se pausa. El último frame queda en la textura por si el monitor vuelve. No se manda ese frame por el broadcast.
- Cero panics si la lista de displays llega vacía: todo queda `displaced`.

DPI mixto es criterio del prototipo de UI (§14), pero el motor guarda bounds en píxeles lógicos de escritorio, el mismo número que hoy está en `settings.json`, y el scale factor se aplica solo al crear el swapchain. No se reescribe `settings.json` porque cambió el DPI.

## 11. Parseo robusto

`ih-model` no usa `unwrap` ni `expect` en el camino de parseo. El error es `ParseError` (`thiserror`), con path opcional y posición si `serde_json` la da.

| Caso | Comportamiento |
| --- | --- |
| Archivo vacío o solo espacios | `ParseError::Empty`. No se borra el archivo (a diferencia de un `settings.json` ilegible, que hoy Electron borra). |
| JSON truncado o inválido | `ParseError::Syntax`. Default **estricto**: no se adopta el corte en `}}]` de `parseJSON`. |
| Recuperación compatible | `parse_show_compat`: si el parse estricto falla, aplica el mismo corte que `files.ts` (primer `}}]` + 3) y devuelve `Recovered { file, warning: Truncated }`. La UI puede ofrecer el rescate. Un save automático no pisa el original con el rescate sin un comando explícito. |
| Clave conocida duplicada | El estricto es `ParseError`. El rescate reescribe solo ese objeto (last-wins, tokens crudos) y avisa `DuplicateKeys`. No pasa el documento por `Value`. No pisa el archivo. |
| Contenedor con otro tipo | `Lenient<T>` deja ese subárbol en `Raw` y el show abre. `Parsed.diagnostics` trae la ruta (`slides.s.items[0]`). |
| Claves de más | quedan en `extra` y vuelven al escribir. Test de golden obligatorio. |
| Claves de menos | `#[serde(default)]` / `Option`. No se inventan en el JSON de salida. |
| Tupla de más de 2 elementos | se conservan los elementos extra y se reescriben. |
| `.fsb` que es un objeto y no una tupla | se acepta, como `importFSB`. Un `.show` que es un objeto se rechaza, como `parseShow`. |
| BOM UTF-8 (`EF BB BF`) | se quita al leer y no se escribe. No es un error. El criterio semántico ignora el BOM. |
| UTF-16 | `ParseError::Encoding`. FreeShow lee con `utf8`. No se adivina el encoding. SongBeamer (`converters/songbeamer.ts`) sí quita BOM; eso queda en `ih-import`, no en el parser de `.show`. |
| Surrogates sueltos (`\uD800` sin par) | `serde_json` no los mete en un `String`. Error tipado `ParseError::Encoding`, no un panic. Un emoji bien formado (par subrogado en JSON, scalar en Rust) es un string normal. |
| Unicode en letras | se guarda tal cual. No hay normalización NFC/NFD al leer ni al escribir. La búsqueda (NFD + quitar diacríticos, como `formatSearch`) es un índice aparte. |
| RTL | el archivo no guarda dirección. Hebreo y árabe son strings en orden lógico. La UI decide el bidi. No se insertan marcas de dirección al guardar. |
| Emoji y `chords[].pos` | `pos` se documenta y se testea como offset UTF-16. En Rust se cuenta con `encode_utf16().count()`, no con `.chars()` ni con graphemes. Un emoji en el medio desplaza `pos` dos unidades UTF-16. Un test de golden cubre un acorde después de un emoji y otro después de un carácter combinante. |
| Números | `float_roundtrip`. Un campo `u64`/`i64` canónico se reescribe exacto, también por encima de 2^53, sin `.0`. `extra`, un campo `Value` y un `f64` tipado salen como `JSON.stringify` (`ryu-js`): `1` sigue `1`, `1e3` sale `1000`, `-0` sale `0`, `1e21` sale `1e+21`. Un token que no entra en `f64` (`34000e0040000`) en `extra` o en un `Value` queda en crudo, avisa `NumberOutOfRange` y se reescribe byte a byte. FreeShow lo leería como Infinity y al guardar escribiría `null`. En un `u64` ese token queda en `Raw` (`RawFallback`). `1e400` en un `f64` sigue siendo `Syntax`. Un token que no es el tipo del campo (`1.5` en un `u64`, `CCLI` numérico, `private: "true"`) se reescribe byte a byte. `semantic_eq` entre entero y `f64` convierte los dos a `f64`. |
| `NaN` / `Infinity` | JSON estándar no los tiene. Si aparecen, error de sintaxis (JS los habría escrito como `null`). |

Tests de esta tabla entran en `rust/1-model-show`, no en este PR.

## 12. Rutas en Windows

FreeShow guarda paths absolutos como strings JSON: `show.media.*.path`, `item.src`, el `id` de un ítem de proyecto que es media, `media.json`, `settings.mediaFolders`, destinos de grabación RTMP. Hay mezcla de `path` de Node (backslash) y `upath` (el código a veces normaliza con slash). `locateMediaFile` (`files.ts`) acepta `file://`, hace `decodeURI` y compara nombres en NFC + minúsculas.

Reglas para `ih-store` / `ih-model`:

- Dentro del JSON se escribe el path **como estaba**, salvo una edición que cambie el archivo. No se reescribe a `\\?\`, ni a slash, ni a la forma canónica, en un round-trip sin cambios.
- En la API Rust el path es `camino::Utf8PathBuf` cuando es UTF-8 válido. Un path que Win32 devuelve y no es UTF-8 (surrogate suelto en el nombre) es `StoreError::PathNotUtf8`. No se usa `to_string_lossy` para guardarlo.
- En la llamada al OS, si hace falta por longitud, se usa el prefijo `\\?\` (y `\\?\UNC\server\share\...` para UNC) **solo en esa llamada**. `dunce::simplified` quita el prefijo al volver a un path que se muestra o se compara con el que está en el JSON.
- Largo: se soportan paths de más de 260 caracteres. El test de la Etapa 1 abre un archivo con un path largo bajo el directorio temporal. No se depende de `LongPathsEnabled` en el registro: el prefijo `\\?\` cubre el caso.
- Tildes y no-ASCII (`Canción`, `ñ`, `á`) son válidos. NTFS es UTF-16. El test usa un directorio con `ñ`.
- `~` no se expande. No es el home. Si el usuario guardó un path que contiene el carácter, se respeta.
- UNC (`\\servidor\recurso\...`) y unidades de red (`Z:\`) se conservan. Un rename entre volúmenes que devuelva el equivalente de `EXDEV` se hace copy + delete, como `moveFileAsync` en `files.ts`.
- Nombres reservados (`CON`, `PRN`, `AUX`, `NUL`, `COM1`, `LPT1`) y los que terminan en punto o espacio: `save` devuelve `StoreError::InvalidFileName` en vez de dejar que Win32 los recorte en silencio. Al **leer**, un archivo que ya existe se abre igual; no se renombra solo por escanear la carpeta.
- «¿Es el mismo medio?» (`show.media`, `locateMediaFile`): NFC + case fold, como `normalizeFileNameForMatch`. Las letras del show no pasan por esa función. El nombre del `.show` **no** usa ese pliegue para elegir un archivo. NFC y NFD en el nombre del show son colisión, como sigue.

### Colisión de nombres de `.show` (mayúsculas, NFC, NFD)

`read_show` sigue siendo por `Show.id`. La colisión se detecta al **listar** `Shows/`, antes de indexar.

1. Cada entrada del directorio es un candidato. En NTFS `A.show` y `a.show` son el mismo archivo; en el CI de Linux pueden ser dos. `Canción.show` en NFC y el mismo nombre en NFD son **dos archivos** en NTFS y pueden ser dos shows.
2. `ih-store` arma una clave de detección, `case_fold(nfc(file_name))`, y agrupa las entradas. Esa clave no es el id del show y no se escribe en el JSON.
3. Una sola entrada en la clave: se abre ese path, se lee el `id` de adentro y se guarda en el mapa id → path.
4. Dos o más entradas en la misma clave: `StoreError::NameCollision { paths }`. No se elige una, no se reescribe, no se borra, no se funden en un id. `open_root` / `list_shows` fallan con ese error y los dos paths van en el error para que la UI los muestre.
5. Resuelto el caso (el usuario renombra uno de los archivos, afuera del motor), un nuevo `open_root` indexa el que queda. El motor no renombra solo.

La misma clave detecta `A.show`/`a.show` y el par NFC/NFD. El resultado es el mismo error tipado. No es un merge.

### Escritura atómica y saves

Vale para `.show`, `projects.json`, `media.json`, `settings.json` y `settings_synced.json`. Hoy `writeFile` (`files.ts`) es `fs.writeFileSync` sobre el destino: un corte lo deja a medias. `safeStoreSet` solo reintenta `EPERM` tres veces sobre electron-store.

**Escrituras serializadas por ruta, gana el último comando.** Gana la versión más nueva. Empate de `version`: se queda la ya aceptada, la que llegó primero; la que llega después con la misma `version` es `Superseded`. Cada ruta es una cola FIFO con un solo writer. Otra ruta sigue en paralelo. `ShowSave` y `ShowRename` del mismo show entran en esa cola.

- Al aceptar el `ShowSave`, el comando ya trae la `version` del documento y los bytes de ese momento. El writer escribe esos bytes. No rearma el archivo cuando arranca.
- Por ruta, el actor descarta todo `ShowSave` con `version` menor o igual a la última aceptada para esa ruta. El oneshot de ese comando es `StoreError::Superseded`. No crea temporal.
- Coalescencia de los que todavía no empezaron: el pendiente de `version` mayor reemplaza a los encolados. Cada reemplazado recibe `Superseded`. El que ya está en el writer termina su replace. Después arranca el pendiente.
- La UI guarda a lo sumo un `ShowSave` pendiente por show. Si `try_send` devolvió `TrySendError::Full` (`EngineError::Busy` para la UI), el reintento manda el estado más nuevo, no el que no entró.
- `ShowRename` pasa por la misma cola. Un `ShowSave` pendiente con el nombre viejo se reencamina a la ruta nueva o se descarta con `Superseded`. No vuelve a crear el archivo viejo. Test `rename_with_pending_save_no_resurrect`.
- El chequeo de hash/mtime y el replace corren dentro de esa cola, de a un save por vez.
- Después de cada replace propio que salió bien, el hash y el mtime base de esa ruta pasan a ser los de los bytes recién escritos. El próximo `ShowSave` propio compara contra esa base, no contra la de la lectura original. Un segundo guardado seguido no ve su propia escritura como cambio externo.
- Test `consecutive_saves_no_self_conflict`: tres `ShowSave` seguidos del mismo show, cero `StoreError::Conflict`.
- Test `retried_save_does_not_override_newer`: un `ShowSave` que no entró (`TrySendError::Full`) se reintenta con el estado más nuevo. El de `version` vieja, si llega después, es `Superseded` y no pisa el archivo.
- Test `saves_same_path_are_ordered`: dos `ShowSave` del mismo `.show`, misma regla de versión. El archivo final es el de la versión más nueva.
- Test `save_snapshots_state_at_request`: los bytes son los del `ShowSave` aceptado. Una mutación posterior del show no entra en ese archivo.

Procedimiento de cada escritura que sí llega a disco:

1. Temporal en el **mismo directorio** que el destino (`Canto.show.tmp-<id>`). No `%TEMP%` ni `/tmp` si el show está en otro volumen: el rename dejaría de ser atómico (`EXDEV`).
2. `sync_all` del temporal antes del replace.
3. En Windows, si el destino existe: `ReplaceFileW`. Si no existe: `MoveFileExW` con `MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH`. En el resto, `rename` en el mismo directorio. Si `ReplaceFileW` devuelve `ERROR_UNABLE_TO_MOVE_REPLACEMENT` (1176) o `ERROR_UNABLE_TO_MOVE_REPLACEMENT_2` (1177) —antivirus u OneDrive—, entra en el mismo tope de reintentos del punto 5. En 1176 el destino sigue intacto. Agotado el reintento de `ReplaceFileW`, se cae a `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)`. Si ese también falla, el temporal se deja (no se adopta como `.show`) y el error es `StoreError::SharingViolation`.
4. Los lectores de `ih-store` abren con `std::os::windows::fs::OpenOptionsExt::share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)`. El test `rename_replaces_whole_file` abre el lector del loop con el mismo flag. Sin `FILE_SHARE_DELETE`, `MoveFileExW` / `ReplaceFileW` fallan por violación de uso compartido. El default de `OpenOptions::new` ya trae esos tres flags; se fijan igual, a mano, para que un helper que arme las opciones de cero no los pierda. `StoreError::SharingViolation` es ese archivo bloqueado. No es `EngineError::Busy` ni `TrySendError::Full`.
5. Un lector externo abierto **sin** `FILE_SHARE_DELETE` (FreeShow viejo, antivirus, OneDrive, Dropbox) hace fallar el replace. Reintentos con tope y backoff: 8 intentos, espera inicial 20 ms, se duplica cada vez y se capa en 500 ms. No hay un noveno intento ni un loop. Después de los 8, `StoreError::SharingViolation`. El archivo anterior sigue entero.
6. `EACCES` y `EPERM` usan el mismo tope y el mismo backoff.
7. Si el proceso muere antes del replace, el destino anterior sigue intacto. El temporal no se adopta como `.show`. Al abrir la carpeta se borran los `*.tmp-*` con mtime de más de 30 minutos. Uno más nuevo se deja: puede ser un save en curso.

Conflicto con un escritor de afuera (M3): al leer se guardan el hash y el mtime, y esa pareja es la base de la cola de la ruta. El writer la compara en el momento del replace. Si no coincide (FreeShow viejo, OneDrive, Dropbox escribieron en el medio), `StoreError::Conflict` y no se pisa. Cada replace propio exitoso actualiza hash y mtime de la base, así que el save siguiente no entra por este error. El test `external_change_not_silent` sigue, junto con `consecutive_saves_no_self_conflict`. El watcher de la carpeta puede esperar a la Etapa 2; la detección en el momento de guardar no.

## 13. FFmpeg frente a GStreamer

Hoy el video en salida no usa una librería enlazada. La ventana Chromium decodifica con el stack de Chromium, y RTMP/grabación lanzan un `ffmpeg.exe` que se busca en el PATH o se descarga (`ffmpegManager.ts`, releases de `ffmpeg-static`). `mp4box` solo inspecciona el contenedor.

El plan pide elegir `ffmpeg-next` o GStreamer para `ih-media`. **No se cierra el enlace en proceso hasta un prototipo en Windows.** Para no bloquear el diseño de crates, la hipótesis de trabajo es esta:

**Hipótesis: decodificar con FFmpeg, no con GStreamer.** Primero como proceso `ffmpeg.exe` (lo que ya funciona en este repo); pasar a `ffmpeg-next` solo si el prototipo muestra que hace falta el frame en proceso. GStreamer queda como alternativa si ese prototipo falla el criterio de abajo.

| | FFmpeg como `ffmpeg.exe` (hoy) | `ffmpeg-next` (enlace) | GStreamer (`gstreamer-rs`) |
| --- | --- | --- | --- |
| Pros en Windows | Cero `unsafe` nuestro. El binario ya está resuelto. Se puede no redistribuir codecs nonfree. Aísla un crash del decoder. | Un solo proceso, frames sin pipe, seek más fino, clock más simple. | Pipeline explícito, decode por hardware (`d3d11`), LGPL, plugins. |
| Contras | Latencia del pipe, seek más bruto, otro proceso que vigilar, path del `.exe` con espacios y `ñ`. | El crate tiene `unsafe` adentro (dependencia, no nuestro código). Hay que fijar un build LGPL/GPL y no nonfree. El enlace en Windows (MSVC, DLL de avcodec) es la parte cara. | Runtime grande, registro de plugins, en Windows es fácil que falte un plugin y el decode falle en silencio. Más piezas para el instalador. |
| Licencia | la del binario que se descarga; hay que fijar un build LGPL o GPL | igual, y `ffmpeg-next` es MIT (la librería C no) | LGPL-2.1, entra en la allowlist |

Criterio para quedarse con la hipótesis: el prototipo pasa. Si no pasa, se prueba GStreamer antes de escribir `ih-media` de producción. El prototipo **no** es un crate del workspace de producto. Es un binario de spike, en un PR propio de la Etapa 4 (o un PR corto al final de la Etapa 3 si la salida ya muestra un color sólido), que no se instala.

Prototipo mínimo en Windows 10/11 x64:

1. Un MP4 H.264 + AAC 1080p30 de unos segundos, en un path con `ñ` y en un path de más de 260 caracteres.
2. Si hay archivo a mano, un segundo H.265 4K. No es bloqueante.
3. Tres backends detrás de un trait `pull_frame() -> Bgra`: spawn de `ffmpeg.exe`, `ffmpeg-next`, y GStreamer.
4. Medir: tiempo al primer frame, CPU de un núcleo en régimen, RAM del proceso, y si el frame es BGRA usable por una textura `wgpu`.
5. Audio de ese archivo por `cpal`, desfase estimado contra el video menor a 40 ms en el backend ganador.
6. Desconectar nada: este spike no prueba monitores. Eso es §10.

Pasa la hipótesis FFmpeg si el primer frame de 1080p llega en menos de 300 ms, el proceso no necesita administrador, el path con `ñ` y el path largo abren, y la CPU queda por debajo de un núcleo entero a 1080p30. Entre `ffmpeg.exe` y `ffmpeg-next`, gana el enlace solo si el seek a un slide con video (salto de 2 s, 20 veces) es claramente más estable que el pipe. Si ambos cumplen, se elige `ffmpeg.exe` para no meter FFI. GStreamer se elige si es el único que entrega decode por hardware en la máquina de prueba y el enlace FFmpeg no lo hace.

## 14. GPUI y Slint

No hay decisión de toolkit en este documento. `ih-ui` es el único crate que puede depender de uno. Hasta el prototipo de Frontend, `ih-ui` puede no existir en el workspace (la Etapa 1 no lo crea).

El prototipo, a cargo de Frontend, en Windows, tiene que mostrar:

- Dos ventanas de salida en dos monitores a la vez.
- DPI distinto en cada monitor (100 % y 150 %, o 100 % y 175 %).
- Unplug de uno de los dos, con la ventana de edición todavía usable, y replug.
- Texto de un slide (una línea con emoji y una línea en hebreo o árabe) con el layout que va a usar el motor (`cosmic-text` o `parley` viven en `ih-render`, no en el toolkit; el prototipo igual tiene que mostrar el bitmap que `ih-render` produzca, o un sustituto si `ih-render` todavía no está).

GPUI se consume por git con commit fijado el día que ese prototipo lo elija. Slint, si gana, se fija por versión de crates.io (es publicación normal) y también se anota el checksum. Ninguno de los dos se agrega “de paso” en un PR de `ih-core`.

Ambos hay que pasarlos por `cargo deny` el día que entren. La expectativa es que caigan en GPL-3.0 (compatible con el proyecto). Si el commit elegido trae otra licencia, se frena y lo ve el juez. No se anticipa un SHA en este archivo.

## 15. Etapas y PRs

La definición de “terminado” del plan no cambia. Acá se parten solo las Etapas 1 y 2, que son las que arrancan ya. Cada ítem es un PR contra `rust-migration`, rama `rust/<etapa>-<tema>`. Un PR no mezcla dos filas.

### Etapa 1 — fundaciones

| PR | Entrega | Aceptación |
| --- | --- | --- |
| `rust/1-workspace-ci` | `/crates` con el workspace vacío (un `ih-model` que compila y un test trivial), `rust-toolchain.toml` con `channel = "1.100.1"` y components `rustfmt` y `clippy`, `Cargo.lock` commiteado, `deny.toml` con la allowlist de §1.2, workflow de GitHub Actions. **Este es el PR que enciende CI.** MSRV = 1.100.1, edition 2024. | `fmt`, `clippy -D warnings`, `test` y `cargo deny check` verdes en `windows-latest` y `ubuntu-latest` con rustc 1.100.1. El build de Electron no se toca. Cero `unsafe`. |
| `rust/1-model-show` | `Show`, `Slide`, `Item`, `Line`, `Layout`, `SlideData`, `Media` y el sobre `[id, show]`. Parseo de §11. `semantic_eq`. `crates/ih-serde-regression` con `arbitrary_precision` apagada en el crate de producto. | Golden de §16. Además: `timestamps` y `chords[].pos` como `u64` sin `.0`; `9007199254740993` (2^53+1) exacto en un campo `u64`, en `extra` y en un `Value` (los bytes guardados son `9007199254740993`); un `f64` (`volume`, `speed`, `18446744073709552000`) sale como `JSON.stringify`; `semantic_eq` de ese `u64` contra el `f64` del mismo literal es verdadero (los dos se convierten a `f64`); `1.5` o `-1` en un `u64` no es `ParseError`: el token se conserva y se reescribe byte a byte; un escalar con otro tipo JSON (`CCLI` numérico, `notes: 5`, `private: "true"`, `name: 12`, `created: "1700"`) se conserva byte a byte; `34000e0040000` en `extra` o en un `Value` abre el show, avisa `NumberOutOfRange` y vuelve byte a byte; una clave conocida duplicada falla en estricto y en compat se queda con la última; el paquete de regresión falla con `invalid type: map` si la feature prohibida está prendida. |
| `rust/1-model-library` | `Bible`, `Project`, `Output` (el dato, no la ventana), `Stage`, settings y overlays/templates como tipos. | Un golden por tipo, mismo criterio semántico. Un `.fsb` objeto suelto se lee; un `.show` objeto suelto no. |
| `rust/1-store-read` | `ih-store` abre una carpeta copiada con la forma de §3.1 y lista shows, proyectos y biblias. Paths con `camino`/`dunce`. Lectura por id. En Windows cada lectura usa `FILE_SHARE_READ \| FILE_SHARE_WRITE \| FILE_SHARE_DELETE`. | El test corre en Windows y en Ubuntu. Incluye un path con `ñ` y uno largo. No modifica ningún archivo del fixture (hash del directorio igual al salir). No reescribe ids duplicados. `A.show`/`a.show` y el par NFC/NFD de `Canción.show` devuelven `StoreError::NameCollision` con los dos paths. |
| `rust/1-store-index` | SQLite (`rusqlite`) con migraciones, como índice reconstruible (id, nombre, texto de búsqueda). No es la fuente de verdad. | Borrar el `.sqlite` y volver a abrirlo regenera el índice desde los `.show`. Un backup de la Etapa 1 puede ser “copiar la carpeta”; el zip compatible con FreeShow puede esperar a un PR de store posterior si este se pasa de tamaño. |

### Etapa 2 — núcleo

| PR | Entrega | Aceptación |
| --- | --- | --- |
| `rust/2-core-actor` | Actor, `Command`, `Event` versionado, `RequestSnapshot { reply }` por oneshot, `subscribe()` antes del snapshot, manejo de `Lagged`. Estado todavía chico. | Un receptor lento recibe `Lagged`, pide snapshot por oneshot y queda con la versión del actor; el otro suscriptor no ve ese snapshot. Suscribir primero y pedir snapshot después no pierde el hecho del medio. Un incremento de versión emite un solo evento; el `watch` del slide no sube la versión. `try_send` con la cola llena devuelve `TrySendError::Full` enseguida, sin bloquear el hilo. La UI lo ve como `EngineError::Busy`. No es `StoreError::SharingViolation`. |
| `rust/2-core-shows` | Abrir, editar en memoria, undo/redo, `ShowSave`, `ShowRename` y `ProjectAdvance`. Cola FIFO de §12. | **Escrituras serializadas por ruta, gana el último comando:** gana la versión más nueva; empate de `version`, se queda la ya aceptada. `retried_save_does_not_override_newer`: la UI reintenta el estado más nuevo y un `ShowSave` con `version` vieja es `Superseded`. `rename_with_pending_save_no_resurrect`: `ShowRename` usa la misma cola y no recrea el archivo viejo. `consecutive_saves_no_self_conflict`: tres `ShowSave` seguidos, cero `Conflict`. `external_change_not_silent` sigue. Sin `FILE_SHARE_DELETE`, 8 intentos y `StoreError::SharingViolation` (archivo bloqueado, no `EngineError::Busy`). |
| `rust/2-core-projects` | Cargar `projects.json`, elegir ítem, avanzar y retroceder slide según el layout activo. | `ih-cli` aún no; un test de librería recorre un proyecto de tres shows y uno de tipo `video` (el id es un path, no se abre el archivo). |
| `rust/2-bible` | `ih-bible`: referencia (libro, capítulo, verso) y búsqueda simple sobre un `.fsb`. | Golden de biblia chica. Un libro ausente es error tipado. |
| `rust/2-import-text` | txt y ChordPro → `ShowFile`, sin escribir disco salvo que el test lo pida en un temp. | Comparar el `Show` con el que producen `txt.ts` y `chordpro.ts` sobre los mismos fixtures (golden). Acordes en `pos` UTF-16. |
| `rust/2-import-openlp` | SQLite de OpenLP, solo lectura, `rusqlite`. | Fixture sintético mínimo. No se exige la app OpenLP. |
| `rust/2-import-propresenter` | Protobuf con `public/proto/presentation.proto` y el resto de `public/proto/`. | Un fixture binario chico (generado en el test o commiteado si no tiene letra con copyright) produce un show con al menos un slide de texto. |
| `rust/2-import-easyworship` | MDB, el camino de `easyworship.ts` / `mdb-reader`. | Fixture sintético. Si el lector MDB no puede crearse en Rust a tiempo, el PR se parte y el formato queda como `ImportError::Unsupported` explícito, no un panic. Eso se anota en el PR para el juez. |
| `rust/2-cli` | `ih-cli open`, `next`, `snapshot` sobre una carpeta fixture. | En CI, sin ventana: avanzar dos slides imprime el id y el texto, exit code 0. Un archivo truncado imprime el error y exit code distinto de 0. |

Etapas 3 a 7 siguen el plan: render y salida (con el `DisplaySource` de §10), medios y audio (con el prototipo de §13), UI, red, paridad. No se detallan en PRs hasta cerrar la etapa anterior.

## 16. Golden files

**En este repo no hay `.show`, `.fsb` ni proyectos de un usuario.** Los tests de sync fabrican tuplas mínimas (`src/electron/cloud/syncManager.test.ts`). Los golden hay que construirlos y commitearlos en `crates/ih-model/tests/fixtures/` a partir de `rust/1-model-show`. No se copian canciones con copyright. Letras de una línea escritas para el test, o texto de `createDefaultShow` (“welcome”), que es del propio programa.

Archivos reales del repo que sí sirven como entrada de golden, el día del PR que los use:

| Qué | Ruta en el repo | Para qué |
| --- | --- | --- |
| Protos de ProPresenter 7 | `public/proto/*.proto` (`presentation.proto` y los que importa) | `ih-import`, generar el código con `prost` y un binario de prueba |
| Show de fábrica “welcome” | construido por `createDefaultShow` en `src/frontend/utils/createData.ts` | forma de un `.show` de presentación |
| Show vacío | `ShowObj` en `src/frontend/classes/Show.ts` | mínimos y campos vacíos que igual se escriben |
| Grupos verse/chorus/… | `defaultGroups` en `src/electron/data/defaults.ts` | nombres y colores de grupo |
| Biblia índice por defecto | `defaultSyncedSettings.scriptures` en `defaults.ts` | entradas `api: true` sin `.fsb` |
| Salida por defecto | `defaultSettings.outputs.default` en `defaults.ts` | bounds 1920×1080 |
| Detección de biblias | `src/electron/data/bibleDetecter.ts` | strings que el detector exige; el fixture XML los contiene |

Fixtures que hay que **escribir** (sintéticos) y contra qué se comparan:

| Fixture | Qué prueba |
| --- | --- |
| `show-empty.show` | `ShowObj` |
| `show-welcome.show` | un slide de texto, layout `default` |
| `show-song.show` | dos grupos, acordes, `meta.CCLI` |
| `show-unicode.show` | `ñ`, emoji, una línea en hebreo, `pos` del acorde después del emoji |
| `show-unknown.show` | una clave `futureField` en el show, en el slide y en el item |
| `show-missing.show` | sin `meta` y sin `quickAccess`; el round-trip no las inventa |
| `show-bom.show` | BOM UTF-8 delante del `[` |
| `show-truncated.show` | corte a mitad; estricto falla; `compat` recupera solo si el corte cae en `}}]` |
| `show-not-tuple.json` | objeto suelto; error |
| `bible-mini.fsb` | un libro, dos versos, más una clave desconocida |
| `bible-bare.json` | objeto biblia sin tupla; se acepta |
| `projects.json` | un show, un video cuyo `id` es `\\servidor\media\a.mp4`, un path `C:\Iglesia\niños\loop.mp4` |
| `settings-outputs.json` | dos salidas, una con `x` negativo, una `boundsLocked` |
| `legacy-shows-content.json` | mapa id → show, como `restoreShows` |
| `chordpro-mini.cho` / `song.txt` | entrada de `ih-import` |
| `openlp-mini.sqlite`, `easyworship-mini.mdb` | solo si se pueden generar sin la app cerrada; si no, el PR de ese import lo dice |

Carpeta “real” para `rust/1-store-read`: un directorio fixture con `Shows/`, `Bibles/`, `Config/projects.json` armado con los archivos de arriba, más un path largo y uno con `ñ` creados en el test (no hace falta commitear el path largo). QA compara con `semantic_eq`, nunca con `diff` de bytes.

## 17. Riesgos y lo que todavía hay que escalar

Cerrado en §1 y no se vuelve a preguntar: allowlist de licencias, NDI/DeckLink por `libloading`, criterio semántico del JSON (`float_roundtrip`, entero `u64` exacto también por encima de 2^53, `semantic_eq` entre entero y `f64` convierte los dos a `f64`), toolchain rustc 1.100.1 (MSRV y edition 2024), actor único con snapshot y respuestas puntuales por oneshot, un incremento de versión = un evento, `try_send` desde la UI (`TrySendError::Full` se ve como `EngineError::Busy`, aparte de `StoreError::SharingViolation`), escrituras serializadas por ruta (gana la versión más nueva; empate por orden de llegada), replace atómico con `FILE_SHARE_DELETE` en los lectores propios, colisión tipada de `A.show`/`a.show` y de NFC/NFD sin fundir ids, frames fuera del actor, CI en el primer PR de la Etapa 1, motor independiente de la UI.

Sigue abierto, y lo decide el juez (o el prototipo que este documento nombra):

| Tema | Por qué no se cierra acá |
| --- | --- |
| GPUI vs Slint | Hace falta el prototipo de Frontend en Windows con dos monitores y DPI mixto. |
| `ffmpeg-next` vs proceso `ffmpeg.exe` vs GStreamer | Hace falta el spike de §13. La hipótesis es FFmpeg, proceso primero. |
| Licencia exacta de OMT | Hasta leerla, se trata como SDK de carga dinámica. |
| Id de display estable en Windows | Electron ya no lo garantiza. Hay que ver qué identificador da el backend de ventana el día del prototipo (device path vs índice). El estado `displaced` no depende de acertar el id. |
| MDB de EasyWorship | Puede no haber un lector Rust usable. El PR `rust/2-import-easyworship` tiene permiso de devolver `Unsupported` en vez de trabar la etapa. |
| PowerPoint | `slideshow` es nativo y opaco. No entra en los import prioritarios de la Etapa 2. |
| Cam | El servidor no está conectado. No se porta salvo que alguien lo pida. |
| Providers (Planning Center, ChurchApps, Canva, Drive) | Etapa 6 / `ih-cloud`. El sync ledger (`src/electron/cloud/syncLedger.ts`) es lógica pura y se puede portar cuando toque sync, no antes. |
| Historial en disco | El undo nuevo no tiene por qué escribir el `history.json` viejo. Hay que decirlo en el PR de `ih-core` para que un backup de FreeShow no se lea como autoridad. |
| Meta de RAM y arranque | `< 300 MB`, `< 1,5 s` es el objetivo del plan para la Etapa 7. No se mide en la Etapa 1. |
| ¿El índice SQLite se commitea o es siempre reconstruible? | Propuesta: siempre reconstruible, no se sincroniza a la nube. Confirmar cuando exista sync Rust. |

Riesgos ya vistos en el código, que los PRs de store y de output tienen que nombrar en la descripción:

- Reescritura silenciosa de ids duplicados al cargar (`loadShows`). La lectura Rust no la imita.
- Borrado de JSON de settings si no parsea (`checkStores`). Rust no borra.
- `isSaving` que tira el save nuevo. Acá se escribe el último comando de la ruta. Uno más viejo, todavía en la cola, se descarta antes de escribir.
- `getRenderBounds` que cambia de scale factor cuando el monitor desaparece. El present nuevo se pausa en vez de recapturar a otro DPI.
- Case-folding de NTFS contra un mapa case-sensitive. `A.show`/`a.show` y el par NFC/NFD son `NameCollision`, no un id elegido en silencio (§12).
