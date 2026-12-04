# Plan de pruebas (Etapa 0)

QA de la migración a Rust. Este archivo no cambia código de producto, no agrega workflow y no commitea los golden files reales. Esos entran en `crates/ih-model/tests/fixtures/` a partir de `rust/1-model-show`, con los nombres de [ARCHITECTURE.md](./ARCHITECTURE.md) §16.

La tabla que manda para cada formato (ruta TypeScript del parser y del escritor, crate Rust) es [ARCHITECTURE.md](./ARCHITECTURE.md) §6. El orden de etapas es el de [PLAN.md](./PLAN.md). Donde la [revisión senior del PR #1](https://github.com/jhosepqr/Iglesia-Hub/pull/1#pullrequestreview-6099990253) corrige una decisión que §1 daba por cerrada, **el test de este plan sigue la revisión**. Esas correcciones son B1, I1, I2, I3, I4 e I5, más los menores M1–M6 que también se testean. I5 es la cola FIFO por ruta. Este plan sigue `ARCHITECTURE.md` en `48c702d` de `rust/0-architecture`: cada `ShowSave` lleva `version`, la cola llena del `mpsc` es `TrySendError::Full` (la UI lo ve como `EngineError::Busy`) y el rename con un save pendiente es `rename_with_pending_save_no_resurrect`. El reintento lo pidió la [revisión del PR #3](https://github.com/jhosepqr/Iglesia-Hub/pull/3#pullrequestreview-6100174027). El caso del rename sale del menor N6 de la [re-revisión de `3821e79`](https://github.com/jhosepqr/Iglesia-Hub/pull/1#pullrequestreview-6100296551). N8 de la [re-revisión de `48c702d`](https://github.com/jhosepqr/Iglesia-Hub/pull/1#pullrequestreview-6100310761) lo fija: `ShowRename` sube la `version`, la última aceptada va por `ShowId` y el pendiente es `Superseded`. El sketch de `ShowSave` lleva `id`, `version` y `bytes` (N7 de esa misma revisión).

Snapshot analizado: FreeShow `1.6.8-beta.4`, commit `c8ec93ae`. Licencia GPL-3.0. Créditos a FreeShow / ChurchApps. No se toca `LICENSE`.

Los ejemplos chicos de esta etapa están en [golden-examples/](./golden-examples/). No son la suite. El README de esa carpeta dice a qué fixture de §16 corresponde cada uno.

## 1. Criterio de igualdad

El plan maestro dice «byte-equivalente semántico». La definición operativa es la de ARCHITECTURE §1.3, con el arreglo B1:

> Dos documentos son compatibles si su JSON normalizado es semánticamente equivalente. No se compara el archivo byte a byte.

`semantic_eq(a, b)`:

- Objetos: mismas claves, comparación recursiva. El orden de las claves no decide el pasa/no pasa.
- Arrays: mismo largo, mismo orden.
- Números: se comparan por valor, no por la grafía (`1.50` y `1.5` no deciden el pasa/no pasa por las letras).
  - Un entero que entra en `u64` o `i64` (`timestamps.created`, `chords[].pos`, y también un número entero en `extra` o en un `Value`) se reescribe con `to_string()`, con todos los dígitos, también por encima de 2^53, sin `.0` y sin bajarlo a `f64`. `9007199254740993` sigue `9007199254740993`. Un `f64` se compara como `f64` y al guardar sale como `JSON.stringify` (`ryu-js`): `1e3` sale `1000`, `-0` sale `0`. `18446744073709552000` no entra en `u64` y sigue esa grafía.
  - Un campo `f64` se compara como `f64`. `1` y `1.0` son el mismo valor. Al guardar sale como `JSON.stringify` (`1`, no `1.0`), con `ryu-js`.
  - `semantic_eq` entre un `u64`/`i64` y un `f64` convierte los dos a `f64` y compara esos bits. Así un `u64` exacto `9007199254740993` y el `f64` que JavaScript habría producido de ese literal se consideran el mismo número en el cruce de tipos. El round-trip del campo `u64` sigue siendo el entero exacto, sin `.0`.
- Strings: code points exactos. No se normaliza a NFC ni a NFD para decidir igualdad.
- `null` y clave ausente no son iguales.
- Round-trip de un archivo no editado: `semantic_eq(parse(original), parse(serialize(parse(original))))`.
- Una clave desconocida del original sigue presente, con el mismo valor, dentro de `extra`.

`preserve_order` se queda para el camino que reescribe un `serde_json::Value` sin pasar por el struct (diffs de git más chicos). No es el criterio de aceptación del modelo. Los structs serializan en el orden de la declaración y después `extra`. Eso puede reordenar claves del struct y el round-trip sigue siendo válido. Con `preserve_order`, el `Map` de `extra` es un `IndexMap`: `Map::remove` hace `swap_remove` y mueve la última clave al hueco. Sacar una clave de `extra` es `shift_remove`, y el orden de las que quedan se testea. La feature se unifica en el workspace: cualquier crate que use `serde_json::Map` hereda el `IndexMap`.

### 1.1 `float_roundtrip`, no `arbitrary_precision` (B1)

`ih-model` e `ih-store` dependen de `serde_json` con la feature **`float_roundtrip`**. No se activa `arbitrary_precision`.

FreeShow escribe los números con `JSON.stringify` de JavaScript. En el archivo se ven como JSON number. En Rust, el entero que cabe en `u64`/`i64` se queda en ese tipo (serde_json no lo baja a `f64` al leer un token entero). El `f64` de verdad (un `1.5`, un `0.1`) usa `float_roundtrip` para que el **parseo** no quede a 1 ULP del literal. La escritura de serde_json ya usa ryu y emite la grafía más corta que reproduce el valor exacto: `float_roundtrip` no está para «arreglar la grafía». Sacarla porque «igual escribe bien» deja el parseo corrido.

`arbitrary_precision` no se usa porque, con `#[serde(flatten)]`, serde mete los campos hermanos en un buffer interno y cada número llega como un mapa privado, no como número. El deserializado de los structs que el doc aplana (`Show`, `Slide`, `Item`, `Layout`, `SlideData`, `Media`, `Project`, `Bible` y los JSON de stores) falla con `invalid type: map, expected u64` (o `f64`, o `i64`). El test de regresión de abajo deja esa falla escrita para que nadie vuelva a prender la feature.

Reglas de tipos, iguales a §1.3 salvo el feature de números:

- Campos que FreeShow puede omitir: `#[serde(default)]` en `Option<T>` o en un tipo cuyo `Default` es la ausencia.
- Prohibido `#[serde(deny_unknown_fields)]` en un tipo de archivo. Un test de CI falla si aparece en `Show`, `Slide`, `Item`, `Layout`, `SlideData`, `Media`, `Project`, `Bible` o en un JSON de store.
- Desconocidos: `#[serde(flatten)] extra: serde_json::Map<String, serde_json::Value>`. Al serializar, vuelven a salir.
- No se usa `skip_serializing_if` para «limpiar». Un `false`, un `0` o un `{}` que estaban en el archivo siguen estando. `skip_serializing_if = "Option::is_none"` solo cuando la clave ausente es ausencia real. Una clave que faltaba no se escribe como `null`. Una clave que era `null` se conserva.

### 1.2 Tests de números y de flatten (entran en `rust/1-model-show`)

| Test | Qué afirma |
| --- | --- |
| `f64_roundtrip_timestamps_and_pos` | `timestamps.created`, `timestamps.modified` y `chords[].pos` son `u64` (un campo que puede ser negativo, `i64`). El round-trip los reescribe como entero JSON, sin `.0`. Un decimal del mismo archivo que sí es `f64` (`1.5` en otro campo) vuelve como el mismo `f64`. |
| `u64_tolerant_keeps_fraction_and_negative` | Decisión de `rust/1-model-show`: un `1.5`, un `-1`, un `1e3`, `18446744073709551616` (`u64::MAX + 1`) o `-0` en un campo `u64` no es `ParseError` del documento. El token original se conserva (`Lenient<u64>::Raw`) y al serializar se reescribe byte a byte. No se trunca a `1` ni pasa a `0`. Un string o un bool en ese campo también quedan en `Raw` (`u64_string_is_kept_raw`, `u64_bool_is_kept_raw`). `semantic_eq` compara por valor (`1.5` con `1.50`, `1` con `1.0`, `1e3` con `1000`, `-0` con `0`); un entero contra un `f64` convierte los dos a `f64`. Dos enteros distintos siguen distintos. El archivo en disco no se toca. `-0` == `0` y `u64::MAX` == el f64 de `2^64` valen en el build de producto. `workspace_build_keeps_arbitrary_precision_off` lo afirma también en `cargo test --workspace`. |
| `meta_ccli_and_year_as_numbers`, `notes_as_number`, `private_as_string`, `name_as_number`, `timestamps_created_as_string`, `show_loose_types_roundtrip_bytes` | FreeShow abre un escalar con otro tipo JSON. `Lenient<T>` lo deja en `Raw` y `write_show` reescribe el token byte a byte. `semantic_eq` del fixture `show-loose-types.show` pasa. |
| `duplicate_known_key_strict_fails_compat_keeps_last` | `{"name":"x","name":"y"}` es `ParseError` en `parse_show`. `parse_show_compat` devuelve `Recovered` con `DuplicateKeys` y `name` = `"y"`. El buffer no se toca. Una clave desconocida repetida ya entra en el estricto y gana la última. |
| `each_wrong_container_opens_with_its_path` | Cada caso de `container_types.rs` abre, se reescribe byte a byte y deja un `TypeMismatch` en la ruta (`slides.s.items[0]`, `metadata.tags`, …). |
| `duplicate_key_in_a_subtree_keeps_sibling_spelling` | `notes` repetido en un slide se queda con el último y avisa `DuplicateKey` en `slides.s`. Un `created: 1.50` al lado sigue escrito `1.50`. |
| `clean_show_rewrites_bytes_and_reports_only_real_raw_tokens` | Un show canónico, con un `u64` por encima de 2^53, tiene `diagnostics` vacío y el round-trip es byte a byte. `pos: 1.50` también vuelve byte a byte y avisa `RawFallback` solo en ese campo. |
| `show_root_rejects_null_array_and_string` | `["id",null]`, `["id",[1,2]]` y `["id","x"]` son `Shape` en estricto y en compat. |
| `raw_fields_are_read_through_options` | Un show con campos `Raw` se lee con `as_valid`, `as_raw`, `as_str`, `as_bool`, `as_u64`, `as_f64`, `origin` y `diagnostics` sin pánico. |
| `f64_roundtrip_float_bits` | `0.1` (y otro literal que no es un entero) se parsea al `f64` exacto del token y se reescribe al mismo bit pattern. Sin `float_roundtrip` el parseo puede quedar a 1 ULP aunque ryu, al serializar, ya elija la grafía más corta del valor que haya quedado. El test compara bits del `f64` parseado contra el valor correcto del literal, no «que la grafía se vea linda». |
| `u64_above_mantissa_stays_exact` | `big = 9007199254740993` (2^53+1), el de [golden-examples/serde/roundtrip-input.json](./golden-examples/serde/roundtrip-input.json). El campo `u64` y `extra` se reescriben `9007199254740993` (los bytes guardados, no solo `as_u64()`). `semantic_eq` de ese `u64` contra el `f64` del mismo literal es verdadero, porque el cruce de tipos convierte los dos a `f64`. `saved_integer_bytes_stay_exact_in_extra_value_and_timestamps` afirma lo mismo para 2^53+1, 2^60, `u64::MAX` e `i64::MIN` en `extra`, en un `Value` y en `timestamps`. |
| `saved_numbers_match_json_stringify_in_f64_extra_and_value` | `1`, `2`, `0`, `0.5`, `-0`, `1e3`, `1000`, `1e21`, `5e-7`, `0.30000000000000004` y `18446744073709552000`, cada uno en `volume`, en `extra` y en `fromTime`, salen como `JSON.stringify`. |
| `out_of_range_number_opens_and_keeps_its_token` | `34000e0040000` en `zz`, `slides.s.future` y `quickAccess.n` abre el show, avisa `NumberOutOfRange` en esa ruta y se reescribe byte a byte. Al lado de un `u64` con el mismo token, el campo tipado avisa `RawFallback` y también vuelve byte a byte. Un `1e3` al lado sale `1000`. |
| `flatten_plus_arbitrary_precision_fails` | Test de regresión, en un paquete aparte (ver abajo). Deserializar un struct con un campo numérico tipado y `#[serde(flatten)] extra` **con** `serde_json/arbitrary_precision` devuelve error, y el mensaje contiene `invalid type: map`. El mismo JSON, contra el `ih-model` de producto (solo `float_roundtrip`), deserializa. |
| `unknown_field_roundtrip` | `futureField` en el show, en el slide y en el item (fixture `show-unknown.show` de §16) vuelve a salir con el mismo valor. |
| `missing_key_is_not_invented` | `show-missing.show` (sin `meta` y sin `quickAccess`) no gana esas claves al reescribir. |
| `null_is_not_absent` | Una clave presente con `null` sigue en `null`. Una clave ausente no aparece. |
| `deny_unknown_fields_is_absent` | Búsqueda en el crate: ningún tipo de archivo tiene `deny_unknown_fields`. |
| `preserve_order_value_rewrite` | Round-trip de un `serde_json::Value` (sin struct) mantiene el orden de inserción de [roundtrip-input.json](./golden-examples/serde/roundtrip-input.json) (`b` antes que `a`). Esto no es `semantic_eq`. |
| `extra_keeps_order_after_remove` | `extra` es un `IndexMap`. Sobre el orden de [roundtrip-input.json](./golden-examples/serde/roundtrip-input.json) (`b`, `a`, `ratio`, `big`, `extra_field`, `name`), `shift_remove` de `ratio` deja `b`, `a`, `big`, `extra_field`, `name`. `swap_remove` no se usa: pondría `name` en el hueco de `ratio`. |
| `tuple_extra_elements` | Una tupla `[id, show, extra]` conserva el tercer elemento. |
| `show_object_rejected` | Un `.show` que es objeto suelto es `ParseError`. Un `.fsb` objeto suelto se acepta, como `importFSB`. |
| `bom_stripped` | BOM UTF-8 se quita al leer y no se escribe. `semantic_eq` ignora el BOM. |
| `strict_vs_compat` | JSON truncado a mitad: el parser estricto es `ParseError::Syntax` y no toca el archivo. `parse_show_compat` recupera solo si el corte cae en la secuencia literal `}}]` (el caso de [trailing-after-closer.show](./golden-examples/show/trailing-after-closer.show)). Un save automático no pisa el original con el rescate. |
| `emoji_chord_pos_utf16` | `pos` es un offset UTF-16 (`encode_utf16().count()`), no `.chars()` ni graphemes. Un acorde después de un emoji y otro después de un combinante. |

El test `flatten_plus_arbitrary_precision_fails` no puede vivir dentro de `ih-model`: en Cargo las features se unifican, y prender `arbitrary_precision` en el test se la prendería también a la librería. Va en `crates/ih-serde-regression`, excluido del workspace, con su `Cargo.lock`. Depende de `serde_json` con `arbitrary_precision` y no exporta nada. El CI lo corre en un paso propio. Si ese paquete no compila en `rust/1-model-show`, el PR no pasa.

El resto de la tabla de parseo de ARCHITECTURE §11 (vacío, UTF-16, surrogates sueltos, RTL sin marcas de dirección, `NaN`/`Infinity`) se testea en el mismo PR. Rust no borra un JSON ilegible (Electron sí borra un `settings.json` que no parsea, en `checkStores`).

## 2. Golden files, siguiendo la tabla §6

No hay una carpeta `tests/golden/` en la Etapa 0 ni en la Etapa 1. §16 fija el lugar: `crates/ih-model/tests/fixtures/`. Los tests de `ih-import`, `ih-store` e `ih-bible` leen esos archivos (ruta relativa del workspace). No se duplica el fixture en cada crate.

Cada fila de §6 tiene al menos un fixture cuando el PR de esa fila llega. La prioridad de importación del plan no cambia el lugar: txt, ChordPro, OpenLP, ProPresenter y EasyWorship son los primeros de `ih-import`, y sus archivos igual se llaman como §16.

| Fila §6 | Fixture §16 (o el que falta nombrar) | Crate que lo afirma | Cuándo |
| --- | --- | --- | --- |
| `.show` `[id, show]` | `show-empty`, `show-welcome`, `show-song`, `show-unicode`, `show-unknown`, `show-missing`, `show-bom`, `show-truncated`, `show-not-tuple` | `ih-model` + `ih-store` | `rust/1-model-show` |
| `shows.json`, `cache.json` | se reconstruyen; no son fuente de verdad | `ih-store` | `rust/1-store-index` |
| `.fsb` | `bible-mini.fsb`, `bible-bare.json` | `ih-model`; consultas en `ih-bible` | `rust/1-model-library`, `rust/2-bible` |
| Biblias ajenas (Zefania, OSIS, Beblia, OpenSong) | XML sintético. El de Zefania de ejemplo es [zefania-rv1909-gn1.xml](./golden-examples/bible/zefania-rv1909-gn1.xml): un versículo de Reina-Valera 1909, dominio público | `ih-import` | después de los cinco prioritarios, salvo que un PR lo adelante |
| `projects.json` | `projects.json` con un video cuyo id es `\\servidor\media\a.mp4` y un path `C:\Iglesia\niños\loop.mp4` | `ih-model` + `ih-store` | `rust/1-model-library` |
| `settings.json`, `settings_synced.json` | `settings-outputs.json` (dos salidas, una con `x` negativo, una `boundsLocked`) | `ih-store` | `rust/1-model-library` |
| themes, overlays, templates, stage, events | un documento mínimo por archivo | `ih-model` + `ih-store` | `rust/1-model-library` |
| `media.json` | un ítem con path Windows con espacios y backslash; dot-notation apagada, como `store.ts` | `ih-store`; decode en `ih-media` | store en Etapa 1, decode en Etapa 4 |
| `config.json` | solo `dataPath` y flags de arranque | `ih-store` | `rust/1-store-read` |
| `history.json` | no es golden de round-trip de la Etapa 1. `ih-core` lee best-effort | `ih-core` | Etapa 2 |
| Backup `.zip` y legado `SHOWS_CONTENT` | `legacy-shows-content.json`; un zip con `SHOWS/<nombre>.show` | `ih-store` | PR de store posterior a `rust/1-store-index` si ese se pasa de tamaño |
| ChordPro, txt, csv | `chordpro-mini.cho`, `song.txt`. Ejemplos: [acentos.cho](./golden-examples/chordpro/acentos.cho), [verso.txt](./golden-examples/txt/verso.txt), [con-bom-crlf.txt](./golden-examples/txt/con-bom-crlf.txt) | `ih-import` | `rust/2-import-text` |
| ProPresenter protobuf | binario chico generado desde `public/proto/presentation.proto`, sin letra con copyright. El [minimo.pro4](./golden-examples/propresenter/minimo.pro4) es el XML viejo, no el gate de la Etapa 2 | `ih-import` | `rust/2-import-propresenter` |
| EasyWorship / OpenLP / SoftProjector (SQLite) | `openlp-mini.sqlite` sintético. EasyWorship es SQLite (`SongsWords.db` / `SongWords.db`, y `Songs.db` opcional) según §6 y `import.ts` `specialImports.sqlite`. El XML [canto.xml](./golden-examples/openlp/canto.xml) es el otro camino de `openlp.ts`, no el gate | `ih-import` | `rust/2-import-openlp` y el PR de EasyWorship |
| MediaShout (`.mdb`) | `easyworship-mini.mdb` está mal nombrado en §16: el `.mdb` es MediaShout (`mediashout.ts`, `mdb-reader`). El fixture se llama `mediashout-mini.mdb` y es sintético | `ih-import` | después de los cinco, o el PR que §15 llama `rust/2-import-easyworship` si el autor lo usa para MDB |
| Word, PowerPoint | después de txt/ChordPro. PowerPoint no es prioritario | `ih-import` | etapa posterior |
| SongBeamer, EasySlides, Quelea, VerseVIEW, VideoPsalm, canciones OpenSong | un archivo sintético por formato, cuando se porten | `ih-import` | después de los cinco |
| Proyecto / template / overlay exportados | JSON de `data.json` dentro del zip, y el JSON pelado | `ih-store` | PR de store |
| PDF, tags de audio, codecs MP4 | no son texto. Tests de `ih-media` en la Etapa 4 | `ih-media` | Etapa 4 |

Nota de QA sobre EasyWorship. §6 y el código leen SQLite. §15 (`rust/2-import-easyworship`) y §17 hablan de MDB y de `mdb-reader`, que en el código es MediaShout. El PR de EasyWorship pasa si importa el `.db` de SQLite. Si solo devuelve `ImportError::Unsupported` para un `.mdb`, eso cubre MediaShout, no EasyWorship. Las dos cosas se anotan en el reporte. Un pánico en cualquiera de los dos es no pasa.

Licencia de los fixtures: texto generado en el repo, o dominio público (RV1909, un versículo). No entran RV1960, NVI, DHH, ni letras publicadas, ni un `.show` de un usuario. KJV queda afuera: en el Reino Unido no es dominio público.

Bordes que cada fixture de texto tiene que poder expresar, aunque no todos en el mismo archivo: Unicode (ñ, emoji, hebreo en orden lógico), vacío, truncado, BOM, CRLF y LF, path Windows con espacios y backslash, biblia de un solo versículo (la enorme es un bench, no un golden commiteado), show con muchos slides generado en el test, medio con path que no existe, y un `.show` con una clave de una versión vieja (`timerId` pre 1.5.0, `layouts.*.recording` pre 1.5.7, `verse.value` en `.fsb` pre 1.3.0). Esas claves viejas, si siguen en archivos reales, van a `extra` o al campo que §6 ya migra. El test nombra cuál de las dos.

La carpeta de `rust/1-store-read` arma `Shows/`, `Bibles/` y `Config/projects.json` con esos archivos, más un path largo y uno con `ñ` creados en el test. Al salir, el hash del directorio fixture no cambió. Rust no reescribe ids duplicados (Electron sí, en `loadShows`).

## 3. Qué test corre en cada crate

Workspace en `/crates`. CI bloqueante, desde `rust/1-workspace-ci`: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo deny check`, en `windows-latest` y `ubuntu-latest`. Fuzz y el arnés diferencial no son esos cuatro comandos: entran como job propio cuando existe el parser, y un fallo ahí también es no pasa del PR que toca ese parser.

| Crate | Tests |
| --- | --- |
| `ih-model` | Unitarios de parseo §11, `semantic_eq`, flatten, `float_roundtrip`, `proptest` de round-trip sobre shows chicos generados, sin `unsafe`. |
| `ih-serde-regression` | Un solo test: flatten + `arbitrary_precision` falla como dice B1. Excluido del workspace para que esa feature no se unifique en `ih-model`. |
| `ih-store` | Integración con temp dir: lectura de la carpeta, hash intacto, paths `camino`/`dunce`, escritura atómica (§5), cola FIFO por ruta (`Superseded`, `Conflict`, `SharingViolation`), colisión de mayúsculas y de NFC/NFD en el nombre del `.show`. |
| `ih-core` | Actor: `oneshot`, `Lagged`, invariante de versión, `try_send` (`TrySendError::Full`, que la UI ve como `EngineError::Busy`), undo/redo, `proptest` de secuencias de `ProjectAdvance`, `ShowRename` y `ShowSave`. |
| `ih-cli` | `open` / `next` / `snapshot` sin ventana. Exit code 0 con dos slides; distinto de 0 si el archivo está truncado en modo estricto. |
| `ih-import` | Un test por formato de la tabla, en el orden del plan. Fuzz de esos parsers. Arnés diferencial contra el TS. |
| `ih-bible` | `lookup` y `search` sobre `bible-mini.fsb`. Libro ausente es error tipado. |
| `ih-render` | Snapshot del slide por el `watch`, no por `broadcast`. Ningún `Vec<u8>` de frame dentro de `Event`. |
| `ih-media` | Con `ffmpeg` y sin `ffmpeg` (§8). Thumbnails. Medio faltante no tumba el actor. |
| `ih-output` | `DisplaySource` falso en la Etapa 3. Hot-plug. API segura que compila sin los SDK. |
| `ih-output-ndi-sys`, `ih-output-decklink-sys`, `ih-output-omt-sys` | `libloading`. Feature off por defecto. El `unsafe` no sale del crate. Test de arranque sin la DLL (§9). |
| `ih-audio` | Niveles y ruteo sin dispositivo, con un backend falso. El audio en vivo no entra al actor. |
| `ih-net` | Remote/OSC/MIDI/LTC traducen a `Command`. Un cliente lento de broadcast pide snapshot por `oneshot` y no recibe el show de otro cliente. |
| `ih-cloud` | Fuera de las etapas 1–4. Cuando exista, el ledger de `syncLedger.ts` se testea puro, sin red. |
| `ih-ui` | No existe en la Etapa 1. Prototipo de Frontend: multi-monitor y DPI mixto (§10). No es dependencia de los crates de arriba. |
| `ih-app` | Arranque del binario. Las métricas de producto se miden acá desde la Etapa 3 (motor) y se exigen en la Etapa 7 (app). |

`ih-media-sys` solo se crea si el spike elige `ffmpeg-next`. Si gana `ffmpeg.exe`, ese crate no existe y no hay `unsafe` de FFmpeg.

## 4. Actor

El estado vive en un solo task. No hay `Arc<Mutex<_>>` ni `Arc<RwLock<_>>` del documento compartido con la UI, el render o el decoder. Un test de clippy o una búsqueda en CI falla si `EngineState` aparece dentro de un `Mutex` visible para otro crate.

### 4.1 `oneshot` para lo puntual, `broadcast` para el hecho (I1)

`Snapshot` y cualquier respuesta de un pedido (`OpenShow`, `Reply`) vuelven por el `oneshot` que viaja **dentro del comando**:

```rust
Command::RequestSnapshot { reply: oneshot::Sender<Snapshot> }
Command::ShowSave { id: ShowId, version: u64, bytes: Arc<[u8]>, reply: oneshot::Sender<Result<(), StoreError>> }
Command::ShowRename { id: ShowId, new_name: String, reply: oneshot::Sender<Result<(), StoreError>> }
Command::OpenShow { id: ShowId, reply: oneshot::Sender<Result<ShowFile, EngineError>> }
```

Por `broadcast` solo salen hechos del documento, chicos: `ShowSaved`, `SlideChanged`, `OutputDisplaced`, `EngineBusy`. No sale el show completo, no sale un PNG, no sale un frame.

Tests:

| Test | Qué afirma |
| --- | --- |
| `snapshot_is_oneshot` | Dos suscriptores de `broadcast`. El cliente A pide snapshot. El `Receiver` de B no observa ese snapshot. A lo recibe en su `oneshot`. |
| `open_show_reply_is_oneshot` | `OpenShow` no publica el documento en el broadcast. El otro suscriptor solo ve, como mucho, un hecho chico (`ShowOpened { id, version }`) si el diseño emite ese hecho. El cuerpo del show está en el `oneshot`. |
| `broadcast_has_no_frame_bytes` | El enum `Event` no tiene variante con `Vec<u8>`, `Bytes` ni un show entero. Un test de compilación o una aserción sobre el tamaño serializado de cada variante de hecho (un tope, por ejemplo 4 KiB) traba un PNG embebido. |
| `lagged_resync_uses_oneshot` | Se llena el broadcast (capacidad chica, por ejemplo 64) hasta `RecvError::Lagged(n)`. El cliente loguea el `n`, tira su estado derivado, manda `RequestSnapshot` y aplica el `Snapshot` del `oneshot` (versión actual, no la perdida). Los hechos con `version <= snapshot.version` se ignoran. Un segundo `Lagged` antes de aplicar repite el pedido. Un solo snapshot en vuelo por cliente. |
| `frames_do_not_lag_the_document` | Un productor pisa un `arc_swap::ArcSwap<Frame>` (o el generation de una textura) N veces (N grande, por ejemplo 10_000). El broadcast no suma `Lagged` por esos frames. Un `Command` de ping responde por `oneshot` antes de que terminen esos N frames. El tope de tiempo es un respaldo holgado de 500 ms, no la aserción principal: en `windows-latest` hay pausas de cientos de ms y un tope de 50 ms falla de casualidad. |

El actor no espera adentro del loop el `JoinHandle` de un `spawn_blocking` (I3 de la revisión del PR #1). El resultado del disco vuelve como mensaje interno (`ShowSaveFinished { id, result }`). Test `advance_during_slow_save`: un save cuya escritura bloquea 200 ms no impide que un `ProjectAdvance` encolado después del inicio del save se aplique antes de que el save termine. El slide en vivo cambia; el archivo aparece cuando el mensaje de disco vuelve.

Cada ruta es una cola FIFO con un solo writer (I5, `48c702d`). `ShowSave` y `ShowRename` del mismo show entran en esa cola. Otra ruta sigue en paralelo. Cada `ShowSave` trae el `id`, la `version` del documento y los bytes de ese momento. El writer escribe esos bytes y no rearma el archivo cuando arranca. Por `ShowId` se descarta, con `StoreError::Superseded` y sin temporal, el `ShowSave` cuya `version` es igual o más vieja que la ya aceptada para ese id. El pendiente de `version` mayor reemplaza a los encolados que todavía no empezaron. Empate de `version`: se queda la ya aceptada (la que llegó primero). El que ya está escribiendo termina su replace, y después arranca el pendiente. El archivo final es el de la versión más nueva. El hash y el mtime base de la ruta se actualizan después de cada replace propio. El `ShowSave` siguiente compara contra esa base.

| Test | Qué afirma |
| --- | --- |
| `saves_same_path_are_ordered` | Dos `ShowSave` del mismo `.show`. Cada uno lleva `version`. Un solo writer: se ejecutan de a uno. No hay dos escrituras de esa ruta a la vez. Por `ShowId`, el que trae una `version` igual o más vieja que la ya aceptada para ese id recibe `StoreError::Superseded` y no crea temporal. El pendiente de `version` mayor reemplaza a los encolados que no arrancaron. Empate de `version`: se queda la ya aceptada. El que ya está en el writer termina su replace y después arranca el pendiente. El archivo final es el de la versión más nueva. |
| `consecutive_saves_no_self_conflict` | Tres `ShowSave` seguidos del mismo show, cero `StoreError::Conflict`. Después de cada replace propio el hash y el mtime base pasan a ser los de los bytes recién escritos, y el siguiente compara contra esa base. |
| `save_snapshots_state_at_request` | El `ShowSave` congela los bytes del momento en que se aceptó el comando, no el estado de cuando arranca el writer. Entre la aceptación y el arranque del writer el test muta el show. El archivo tiene el snapshot del comando, no esa mutación posterior. |
| `rename_with_pending_save_no_resurrect` | Un `ShowRename` llega mientras hay un `ShowSave` pendiente del mismo show. `ShowRename` sube la `version` del documento. La última aceptada se indexa por `ShowId`. El pendiente tiene una `version` anterior y es `StoreError::Superseded`: no se reencamina y no crea temporal. No existe el archivo con el nombre viejo. El `.show` nuevo tiene el `name` interno igual al nombre nuevo. |

### 4.2 Un incremento de versión, un evento (I2)

Invariante: cada vez que `version` sube en 1, el broadcast emite exactamente un hecho con esa versión. Si un cambio solo viaja por el `watch` del slide, el cliente ve un salto y pide snapshot en cada slide. Eso no pasa.

`proptest` de secuencias aleatorias (largo 1..64) mezclando `ProjectAdvance`, `Undo`, `Redo`, `ShowRename`, `ShowSave` (sobre un temp dir) y `RequestSnapshot`:

- Las versiones de los hechos recibidos por un suscriptor que no hizo `Lagged` son `1, 2, 3, …` sin saltos ni repetidos.
- `snapshot.version` coincide con el último hecho aplicado, o con la versión de un hecho que todavía no se leyó y que se descarta por la regla `<=`.
- `Undo` emite un hecho nuevo con versión nueva. No rebobina el contador.
- Ninguna secuencia genera un segundo hecho con la misma versión.

M1, orden de suscripción: `EngineHandle::subscribe()` existe. El test se suscribe, después pide el snapshot, y descarta hechos con `version <= snapshot.version`. El orden inverso (snapshot primero, suscripción después) pierde el hecho que ocurrió en el medio: el test del orden correcto no pierde un `ShowRename` disparado después del snapshot y antes de leer el broadcast, porque la suscripción ya estaba activa. El test del orden invertido queda como documentación de la carrera, con el suscriptor creado después a propósito, y se acepta que ese suscriptor pida otro snapshot.

### 4.3 `try_send` y cola llena (I3)

La UI no es un runtime de tokio. Desde `ih-ui` (y desde cualquier llamada que pueda correr en el hilo de GPUI) el envío es `try_send`. La cola llena del `mpsc` es `TrySendError::Full`. `EngineHandle::try_send` lo entrega como `EngineError::Busy` y la UI lo ve así. El archivo bloqueado en Windows es otro error: `StoreError::SharingViolation` (§5). No es `Busy` ni `Full`.

| Test | Qué afirma |
| --- | --- |
| `ui_try_send_does_not_block` | Cola de comandos llena (capacidad de prueba = 1, con el actor pausado). El `mpsc` devuelve `TrySendError::Full` y `EngineHandle::try_send` lo entrega como `EngineError::Busy`. Vuelve enseguida. El hilo que llama no entra a `send().await` ni a `blocking_send`. Un timeout del test (por ejemplo 100 ms) falla si bloqueó. |
| `busy_is_visible` | La UI muestra `EngineError::Busy` cuando el `mpsc` devolvió `TrySendError::Full`, como «motor ocupado». No es `StoreError::SharingViolation`. No hay panic. |
| `coalesce_fader` | Dos `SetFader` seguidos con la cola llena: el diseño puede quedar con el último valor y un solo comando. El test fija el comportamiento que el PR elija (coalesce del último, o `TrySendError::Full` visto como `EngineError::Busy` en cada uno) y lo deja escrito. Cambiarlo después es un cambio de test, no un silencio. |
| `save_is_not_dropped` | Un `ShowSave` no se descarta por cola llena: o entra, o `try_send` devuelve `TrySendError::Full` y la UI lo ve como `EngineError::Busy`. Hay a lo sumo un pendiente por show. El reintento sale de un task de tokio (no del hilo de UI) y manda el estado más nuevo, no el que no entró. Distinto del `isSaving` de `save.ts`, que tira el save concurrente. |
| `retried_save_does_not_override_newer` | Un `ShowSave` no entra porque `try_send` devuelve `TrySendError::Full` (la UI lo ve como `EngineError::Busy`). El reintento manda el estado más nuevo, no el que falló. Si el de `version` igual o más vieja que la ya aceptada para ese `ShowId` igual llega después, es `StoreError::Superseded` y no pisa el archivo. En disco queda el de la versión más nueva. |

## 5. Escritura atómica (I4)

Vale para `.show`, `projects.json`, `media.json`, `settings.json` y `settings_synced.json`. No solo para el reemplazo de electron-store.

Procedimiento que el test exige:

1. Escribir el contenido completo a un temporal **en el mismo directorio** que el destino (`Canto.show.tmp-<id>`, no `%TEMP%` ni `/tmp` si el show está en otro volumen).
2. `sync` del temporal.
3. Reemplazar en el mismo volumen. En Windows, si el destino existe: `ReplaceFileW`. Si no existe: `MoveFileExW` con `MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH`. En el resto, `rename` en el mismo directorio. Si `ReplaceFileW` devuelve `ERROR_UNABLE_TO_MOVE_REPLACEMENT` (1176) o `ERROR_UNABLE_TO_MOVE_REPLACEMENT_2` (1177) —antivirus u OneDrive—, entra en el mismo tope de reintentos. En 1176 el destino sigue intacto. Agotado el reintento de `ReplaceFileW`, se cae a `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)`. Si ese también falla, el temporal se deja (no se adopta como `.show`) y el error es `StoreError::SharingViolation`. Ante `EACCES`, `EPERM` o violación de uso compartido: 8 intentos, espera inicial 20 ms, se duplica cada vez y se capa en 500 ms. No hay un noveno intento ni un loop. Ese error no es `EngineError::Busy` ni `TrySendError::Full`.
4. Borrar el temporal si el reemplazo terminó. Si el proceso muere antes del reemplazo, el destino anterior sigue intacto. El temporal no se adopta como `.show`. Al abrir la carpeta de datos se borran los `*.tmp-*` con mtime de más de 30 minutos. Uno más nuevo se deja: puede ser un save en curso. Después de varios cortes de luz no se acumulan para siempre.

Tests, en Linux (CI) y en Windows (CI):

| Test | Qué afirma |
| --- | --- |
| `crash_before_rename_keeps_previous` | Se mata el escritor después de crear el temporal y antes del rename (el test usa un hook `failpoint` o cierra el file y no llama a rename). El `.show` anterior parsea igual. El temporal no entra en `load`. |
| `crash_during_temp_write` | El temporal queda a media escritura. El destino no se tocó. `parse` del destino es el show viejo. No aparece un `.show` truncado. |
| `rename_replaces_whole_file` | El destino nuevo pasa `semantic_eq` con lo que se quiso guardar. No hay ventana en la que un lector vea un JSON cortado: el lector o ve el archivo viejo completo o el nuevo completo. En Windows el lector del loop abre con `OpenOptionsExt::share_mode(FILE_SHARE_READ \| FILE_SHARE_WRITE \| FILE_SHARE_DELETE)`. Sin `FILE_SHARE_DELETE`, `std::fs::File::open` no comparte el delete y `MoveFileExW` / `ReplaceFileW` fallan siempre por uso compartido: ese fallo es del test, no del motor. |
| `same_directory_temp` | El temporal está en el mismo directorio que el destino. Un mock de «otro volumen» no se usa como carpeta de temporales. |
| `windows_retry_on_eperm` | En Windows, el primer `MoveFileExW` devuelve acceso denegado y un reintento posterior, dentro del tope y con el backoff de arriba, reemplaza. El test simula el primer fallo. Sin el reintento, el PR no pasa. |
| `windows_replacefile_1176_1177_falls_back` | El test simula `ReplaceFileW` devolviendo 1176 y, en otra pasada, 1177. Los dos entran al tope de 8 intentos (20 ms, se duplica, tope 500 ms). En 1176 el destino sigue intacto mientras reintenta. Agotado `ReplaceFileW`, se usa `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)`. Si ese replace sale bien, el destino es el contenido nuevo. Si también falla, el temporal no se adopta como `.show` y el error es `StoreError::SharingViolation`. |
| `windows_sharing_violation_gives_up` | Otro proceso tiene el destino abierto **sin** `FILE_SHARE_DELETE` (FreeShow viejo, OneDrive, Dropbox). Después de los 8 intentos el save devuelve `StoreError::SharingViolation`. El archivo anterior sigue entero. No hay un noveno intento ni un loop. No es `EngineError::Busy`, ni `TrySendError::Full`, ni `StoreError::Busy`. |
| `orphan_tmp_cleanup` | Un `*.tmp-*` de hace más de 30 minutos se borra al abrir la carpeta. Uno más nuevo no se borra y tampoco se carga como `.show`. |
| `projects_media_settings_same_protocol` | El mismo crash-before-rename para `projects.json`, `media.json` y `settings.json`. |
| `external_change_not_silent` (M3) | Con el show abierto, otro proceso escribe el archivo (hash o mtime distinto de la base). El `ShowSave` no lo pisa y devuelve `StoreError::Conflict`. Un replace propio no dispara este error: la base se actualiza, y eso es `consecutive_saves_no_self_conflict`. El watcher de carpeta puede esperar a la Etapa 2; la detección en el momento de guardar no. |

`read_show` público busca por id (M2 de la revisión del PR #1). El nombre de archivo sale de `show.name` y cambia con un rename. En un volumen que distingue mayúsculas, `A.show` y `a.show` pueden coexistir y el índice informa la colisión al encontrar ambas entradas. En Windows, en un volumen NTFS con la configuración habitual, `A.show` y `a.show` chocan porque solo difieren en mayúsculas. Ambos nombres apuntan al mismo archivo y Git puede materializar una sola entrada al clonar el fixture. Compará el listado antes y después de guardar en el mismo volumen. Usá un volumen que distinga mayúsculas para verificar los bytes de ambos archivos o el hash del árbol completo de QA. `Canción.show` en NFC y el mismo nombre en NFD son **dos archivos distintos** en NTFS y pueden ser dos shows distintos. No se pliegan al mismo id. Se tratan como la misma clase de colisión (error tipado). La comparación NFC + case fold de §6 sigue valiendo solo para «¿es el mismo medio?», no para el nombre del `.show`.

## 6. Rutas

`camino::Utf8PathBuf` en la API. `dunce` al volver de un prefijo `\\?\` hacia el string que se compara con el JSON. Las reglas son las de ARCHITECTURE §12. Tests de la Etapa 1, el de path largo y el de `ñ` corren en Windows y en Ubuntu:

- Path de más de 260 caracteres, abierto con prefijo `\\?\` en la llamada al OS, sin depender de `LongPathsEnabled`.
- Directorio con `ñ`.
- UNC `\\servidor\recurso\...` y unidad `Z:\` conservados en el JSON. El round-trip no los pasa a slash ni a `\\?\`.
- `~` no se expande.
- `CON`, `PRN`, `AUX`, `NUL`, `COM1`, `LPT1`, y nombres que terminan en punto o espacio: `StoreError::InvalidFileName` al guardar. Al leer, un archivo que ya existe se abre.
- `file://` se decodifica como `locateMediaFile`. La comparación de «¿es el mismo medio?» es NFC + case fold. Las letras del show no pasan por esa función. El nombre del archivo `.show` no usa ese pliegue: NFC y NFD son colisión, como dice §5.

## 7. Arnés diferencial (TS contra Rust)

Los importadores de hoy arman el `Show` dentro del renderer y lo guardan con `save.ts`. El arnés no importa Svelte. Extrae, en un script de Node que vive junto a los tests de `ih-import` cuando ese PR exista, las funciones puras (`convertTexts`, `convertChordPro`, y las que se puedan llamar sin store). Donde el converter llama a `uid()` y a stores, el script stubbea `uid` con ids estables (`id-1`, `id-2`, …) en el orden de creación.

Las dos salidas se proyectan a un JSON de show (texto de líneas, grupos, `chords[].key`, `chords[].pos` en UTF-16, `meta`, orden de slides) y se comparan con `semantic_eq`. Los ids estables tienen que coincidir. Un id aleatorio que se escape del stub es un fallo del arnés, no una diferencia de formato.

Round-trip FreeShow: leer el `.show` o el `.fsb` con Rust, escribir, leer. `semantic_eq` con el parseo del original. El archivo nuevo puede tener otro orden de claves. Eso pasa.

Orden del arnés, el mismo de los fuzz:

1. txt (`txt.ts` `convertTexts`)
2. ChordPro (`chordpro.ts` `convertChordPro`)
3. OpenLP SQLite (`openlp.ts` `sqliteConvert` / `getSong`, lectura en `import.ts` `specialImports.sqlite`)
4. ProPresenter protobuf (`import.ts` `decodeProto` + `propresenter.ts` `convertProToSlides`)
5. EasyWorship SQLite (`easyworship.ts` `convertEasyWorship`)

El XML de OpenLP y el `.pro4`/`.pro5`/`.pro6` quedan en la segunda ola, con SongBeamer, VideoPsalm y el resto de la fila §6.

`cargo-fuzz` (libFuzzer) sobre cada parser de esa lista, target por formato, corpus sembrado con el fixture §16. En CI, un job corto (por ejemplo 30 s por target) en `ubuntu-latest` cuando el parser ya está. Un crash, un panic o un `catch_unwind` que no devuelve `Result` es no pasa. Un `ParseError` / `ImportError` tipado es el resultado válido de basura.

`proptest` en `ih-import` para ChordPro y txt: líneas Unicode, acordes en cualquier offset UTF-16 válido, CRLF, archivo vacío. La propiedad es «no panic y, si devuelve `Ok`, `semantic_eq` con la proyección del script Node sobre el mismo string».

Snapshots de `insta` se pueden usar como artefacto para mirar el diff en el review. El assert que decide es `semantic_eq` contra el oráculo TS o contra la proyección commiteada. Un snapshot que cambia porque se reordenaron claves, con `semantic_eq` en verde, no falla el PR.

## 8. FFmpeg

Hipótesis de ARCHITECTURE §13: decodificar con FFmpeg, primero el proceso `ffmpeg` / `ffmpeg.exe` que ya resuelve `src/electron/streaming/ffmpegManager.ts` (`resolveFfmpegPath`, `getFfmpegPathLocal` en `userData/bin`, nombre `ffmpeg.exe` en Windows y `ffmpeg` en el resto, versión de referencia `b6.1.1` de `ffmpeg-static`). `ffmpeg-next` solo si el spike muestra que el seek lo necesita. GStreamer si el spike de FFmpeg no cumple. El spike no es un crate de producto y no se instala.

Tests de `ih-media`, los dos lados:

| Test | FFmpeg en el PATH o en `userData/bin` | Qué afirma |
| --- | --- | --- |
| `media_open_without_ffmpeg` | no | `MediaOpen` devuelve un error tipado (`MediaError::FfmpegMissing`). El actor sigue. Un `ProjectAdvance` posterior responde. No hay panic ni intento de descargar dentro del test (la descarga queda detrás de un comando explícito, como hoy `downloadFfmpeg`). |
| `media_open_with_ffmpeg` | sí, binario LGPL o GPL, no un build `--enable-nonfree` | Abre un MP4 H.264 + AAC 1080p30 de pocos segundos, path con `ñ` y, en Windows, un path de más de 260 caracteres. El primer frame BGRA llega. El frame va al slot de `ih-media`, no a un `Event`. |
| `ffmpeg_crash_is_isolated` | sí, y el test mata el proceso hijo | El motor marca el medio en error y sigue aceptando comandos. |
| `missing_file` | sí | Path que no existe: error tipado, slot vacío, actor vivo. |

El spike de la Etapa 4 (o un PR corto al final de la Etapa 3 si ya hay una salida de color sólido) mide, en Windows 10/11 x64: tiempo al primer frame (hipótesis: menos de 300 ms a 1080p), CPU por debajo de un núcleo a 1080p30, RAM del proceso, path con `ñ` y path largo, audio por `cpal` con desfase menor a 40 ms en el backend que gane. Esas cifras son del spike, no de esta VM. Entre `ffmpeg.exe` y `ffmpeg-next`, el enlace gana solo si el seek de 2 s repetido 20 veces es claramente más estable. Si ambos cumplen, se elige el proceso, para no meter FFI. Si se elige el enlace, `ih-media-sys` nace en ese PR y el binario de FFmpeg que se linkea es LGPL o GPL.

## 9. NDI, DeckLink, OMT

Carga dinámica con `libloading` en `ih-output-ndi-sys`, `ih-output-decklink-sys` e `ih-output-omt-sys`. Features `ndi`, `decklink` y `omt` apagadas por defecto. CI compila `ih-output` sin los SDK y sin las DLL. No se commitean headers ni binarios de NDI Runtime ni de Desktop Video.

| Test | Qué afirma |
| --- | --- |
| `boot_without_ndi_dll` | `libloading` no encuentra la DLL. La feature queda inactiva. El proceso arranca, abre un `.show` y presenta por la salida de ventana (o por el `DisplaySource` falso). Cero panic. |
| `boot_without_decklink_dll` | Igual para DeckLink. El mensaje es el equivalente del `getMacadam()` actual: warning y `None`, no un abort. |
| `boot_without_omt` | Igual hasta que la licencia de OMT se confirme. Si entra en la allowlist, el PR que la enlace quita este test y lo dice. |
| `sdk_present_is_manual` | Con la DLL instalada, un ensayo manual (no corre en CI) manda un frame de prueba y corta. El frame no viaja por el actor. |

Hoy NDI entra por `import("grandiose")` en `src/electron/ndi/ndiWorker.ts`, que atrapa el error y sigue. DeckLink entra por `require("macadam")` en `getMacadam()` (`src/electron/blackmagic/macadamLoader.ts`), que deja el módulo en `null`. El test de Rust reproduce esa degradación.

## 10. GPUI y Slint

No se decide el toolkit en este plan. `ih-ui` es el único crate que puede depender de uno. El prototipo de Frontend, en Windows, es el que cierra la decisión. QA pide estas corridas, manuales y automatizables, sobre el prototipo (no sobre Electron):

- Dos monitores. Uno al 100 % y otro al 150 % o 175 %.
- Una salida en cada monitor, bounds en píxeles lógicos de escritorio, los mismos números que `settings.json`. El scale se aplica al swapchain. Guardar y reabrir no reescribe los bounds porque cambió el DPI.
- Monitor a la izquierda del primario (`x` negativo).
- Desconectar el monitor de una salida: estado `displaced`, no se salta al primario, no se borra la salida. Volver a conectarlo con el mismo id o los mismos bounds limpia `displaced`.
- Lista de displays vacía: todo `displaced`, cero panic.
- El hilo de UI usa `try_send`. Con el actor pausado, la ventana sigue pintando y muestra «motor ocupado».

Automatizable: el `DisplaySource` falso de la Etapa 3 cubre la máquina de estados (unplug, replug, `x` negativo, lista vacía) en CI, sin GPU. El DPI mixto real queda manual en el prototipo, con captura de las dos pantallas en el reporte. Si un toolkit no puede colocar la ventana en el monitor al 175 %, ese toolkit no pasa la decisión.

## 11. Licencias (`cargo deny`)

Allowlist que tiene que traer `deny.toml` en `rust/1-workspace-ci`. Amplía la de ARCHITECTURE §1.2: Unicode-3.0, ISC, Zlib, CC0-1.0 y BSL-1.0 entran de entrada, no como excepción por PR.

| SPDX |
| --- |
| `MIT` |
| `Apache-2.0` |
| `BSD-2-Clause`, `BSD-3-Clause` |
| `MPL-2.0` |
| `LGPL-2.0-only`, `LGPL-2.1-only`, `LGPL-2.1-or-later`, `LGPL-3.0-only`, `LGPL-3.0-or-later` |
| `GPL-3.0-only`, `GPL-3.0-or-later` |
| `Unicode-3.0` |
| `ISC` |
| `Zlib` |
| `BSL-1.0` |
| `CC0-1.0` |

`Unicode-DFS-2016` no está. Si un crate la trae, el PR la pide y el juez la agrega. `GPL-2.0-only` y `AGPL` no entran. Tampoco una licencia propietaria: por eso NDI y DeckLink no se vendorizan.

`cargo deny check` rojo es no pasa. El crate de producto declara `license = "GPL-3.0-only"`.

## 12. Línea base de Electron, y umbrales

Umbral de producto, Etapa 7, uso típico: menos de 300 MB de RAM y arranque en frío menor a 1,5 s. Los benches formales del motor arrancan en la Etapa 3 (`criterion` para parseo, y el mismo protocolo de arranque de abajo contra el binario Rust). La Etapa 1 no los exige. ARCHITECTURE §17 dice lo mismo.

### 12.1 Qué se midió acá

Se midió el binario de FreeShow, no un `npm start` de esta VM. El checkout no tiene `node_modules`. El binario es el AppImage oficial `FreeShow-1.6.8-beta.4-x86_64.AppImage` de `ChurchApps/FreeShow` (misma versión que `package.json`), extraído con `--appimage-extract`.

Entorno, 2026-11-28:

- Linux `6.12.113+`, x86_64, KVM, 4 vCPU Intel Xeon.
- Un monitor 1920×1200, 96 dpi, Xtigervnc `:1`, `XAUTHORITY=/home/ubuntu/.Xauthority`.
- Perfil vacío: `HOME=/tmp/fs-home-bench` (sin shows ni biblias).
- Arranque: `freeshow --no-sandbox --disable-dev-shm-usage`.
- El log del proceso dijo GPU por software (`gpu_compositing=disabled_software`). DBus del sistema no estaba. La app igual quedó viva.
- Con la config de fábrica la app abre una salida llamada `Primary` a pantalla completa. La RAM de reposo la incluye (dos procesos renderer).
- Page cache caliente: el binario ya se había ejecutado una vez. No se pudo vaciar la cache de páginas.

Marcadores, con `xdotool search --class freeshow` y `getwindowname` / `getwindowgeometry`. El primer window de 10×10 que aparece ~0,5 s no cuenta. «Ventana principal» es nombre `FreeShow` y ancho mayor a 400. «Loading cerrado» es la desaparición de `FreeShow - Loading` después de haber estado. «Salida» es el nombre `Primary`.

RAM a los 8 s de la ventana principal: suma de `VmRSS` y suma de `Pss:` en `smaps_rollup` de los procesos cuyo `cmdline` contiene `squashfs-root/freeshow` o `chrome_crashpad`. La suma de RSS cuenta páginas compartidas más de una vez. La cifra comparable con el umbral es el PSS.

Tres corridas, perfil ya creado:

| Corrida | Ventana principal (s) | Loading cerrado (s) | Salida Primary (s) | RSS suma (MiB) | PSS (MiB) |
| --- | --- | --- | --- | --- | --- |
| 1 | 0,628 | 1,206 | 4,065 | 1186,3 | 559,8 |
| 2 | 0,723 | 1,365 | 4,168 | 1181,0 | 557,7 |
| 3 | 0,651 | 1,235 | 4,099 | 1183,8 | 562,0 |

Esto no es uso típico de un culto (sin video, sin biblioteca, un solo monitor, GL por software, `--no-sandbox`). Es el reposo de un perfil vacío más la salida automática. El PSS ya está cerca de 560 MiB, por encima del umbral de 300 MB. El cierre del loading está debajo de 1,5 s en esta VM con cache caliente; la salida Primary aparece alrededor de los 4,1 s. El umbral de 1,5 s de la app Rust se mide hasta el equivalente de «loading cerrado» (UI principal usable), en frío de proceso, y se informa aparte el tiempo hasta la primera salida.

En la Etapa 3 el mismo protocolo se corre contra el binario Rust headless (`ih-cli` o `ih-app` sin UI, según exista) y, cuando haya UI, contra la ventana principal. Herramientas: `hyperfine` para el tiempo de proceso si el binario termina solo (`--quit-after-ready`, a definir en ese PR); `/usr/bin/time -v` para el máximo RSS del proceso padre en Linux; en Windows, `PeakWorkingSet64` del árbol de procesos; en macOS, `/usr/bin/time -l`. `criterion` para el parseo de un `.show`, de un `.fsb` chico y de la proyección de un import. Esas corridas de macOS no están en la matriz de CI.

No hay otra cifra en este documento. Lo que no se midió queda sin número.

## 13. CI que se describe y no se agrega

El workflow lo crea `rust/1-workspace-ci`. Acá queda el contenido, para no pisar ese PR. El compilador es el de `rust-toolchain.toml`: rustc `1.100.1` y edition 2024. `dtolnay/rust-toolchain` pineada por SHA no lee ese archivo, así que el canal entra por `toolchain` y el paso siguiente falla si `rustc --version` no coincide con `channel`. El job `cambios` usa `git diff --name-only --no-renames`. `crates` y `crates/*` se miran primero y corren el CI completo; un diff que solo toca `docs/*` o `*.md` no. `cargo deny` es `cargo deny --locked check`, con `rust-version: "1.100.1"`.

```yaml
name: Rust

on:
  push:
    branches:
      - rust-migration
      - "rust/**"
  pull_request:
    branches:
      - rust-migration
      - "rust/**"

permissions:
  contents: read

jobs:
  changes:
    name: cambios
    runs-on: ubuntu-latest
    outputs:
      rust: ${{ steps.detect.outputs.rust }}
    steps:
      - name: Checkout
        uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          fetch-depth: 0

      - name: Detectar cambios Rust
        id: detect
        shell: bash
        run: |
          set -euo pipefail
          if [ "${{ github.event_name }}" = "pull_request" ]; then
            git fetch --no-tags origin "${{ github.base_ref }}"
            files=$(git diff --name-only --no-renames "origin/${{ github.base_ref }}...HEAD")
          else
            before="${{ github.event.before }}"
            if [ -z "$before" ] || [ "$before" = "0000000000000000000000000000000000000000" ]; then
              echo "rust=true" >> "$GITHUB_OUTPUT"
              echo "Push sin commit anterior; se corre el CI completo."
              exit 0
            fi
            if ! git cat-file -e "${before}^{commit}" 2>/dev/null; then
              git fetch --no-tags origin "$before" || {
                echo "rust=true" >> "$GITHUB_OUTPUT"
                echo "No se pudo leer ${before}; se corre el CI completo."
                exit 0
              }
            fi
            files=$(git diff --name-only --no-renames "$before" "${{ github.sha }}")
          fi
          # rust=false solo si cada path es docs/* o *.md. En case, `*`
          # matchea `/`, así que docs/* cubre subcarpetas. crates/* corre
          # el CI completo aunque el archivo sea .md. --no-renames lista el
          # path viejo y el nuevo. Cualquier otro archivo corre el CI
          # completo. Un diff vacío también: lado seguro.
          rust=true
          docs_only=true
          saw=false
          while IFS= read -r f; do
            [ -z "$f" ] && continue
            saw=true
            case "$f" in
              crates|crates/*)
                docs_only=false
                break
                ;;
              docs/*|*.md) ;;
              *)
                docs_only=false
                break
                ;;
            esac
          done <<< "$files"
          if [ "$saw" = true ] && [ "$docs_only" = true ]; then
            rust=false
          fi
          echo "rust=$rust" >> "$GITHUB_OUTPUT"
          echo "rust=$rust"
          printf '%s\n' "$files"

  rust:
    name: ${{ matrix.os }}
    needs: changes
    # Si `cambios` falla o se salta, result != success: el job igual corre
    # (no está cancelado) y los pasos de toolchain, fmt, clippy y test
    # entran. El eco de "sin cambios" solo corre con result == success.
    if: ${{ !cancelled() }}
    runs-on: ${{ matrix.os }}
    strategy:
      fail-fast: false
      matrix:
        os: [windows-latest, ubuntu-latest]
    steps:
      - name: Checkout
        if: needs.changes.result != 'success' || needs.changes.outputs.rust == 'true'
        uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1

      - name: Toolchain
        if: needs.changes.result != 'success' || needs.changes.outputs.rust == 'true'
        # Pineada por SHA, esta action no lee rust-toolchain.toml: el canal
        # entra por input y el paso siguiente comprueba que coincida.
        uses: dtolnay/rust-toolchain@df2a88e9fe4098bad09cb42c3dec7187f15861fc # master 2026-11-15
        with:
          toolchain: "1.100.1"
          components: rustfmt, clippy

      - name: El compilador es el de rust-toolchain.toml
        if: needs.changes.result != 'success' || needs.changes.outputs.rust == 'true'
        shell: bash
        run: |
          set -euo pipefail
          channel=$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)
          active=$(rustc --version | awk '{print $2}')
          if [ "$channel" != "$active" ]; then
            echo "rust-toolchain.toml pide ${channel} y rustc es ${active}" >&2
            exit 1
          fi

      - name: Cache
        if: needs.changes.result != 'success' || needs.changes.outputs.rust == 'true'
        uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2.9.3

      - name: fmt
        if: needs.changes.result != 'success' || needs.changes.outputs.rust == 'true'
        run: cargo fmt --all -- --check

      - name: clippy
        if: needs.changes.result != 'success' || needs.changes.outputs.rust == 'true'
        run: cargo clippy --workspace --all-targets --locked -- -D warnings

      - name: test
        if: needs.changes.result != 'success' || needs.changes.outputs.rust == 'true'
        run: cargo test --workspace --locked

      - name: Sin cambios de Rust
        if: needs.changes.result == 'success' && needs.changes.outputs.rust != 'true'
        run: echo "El diff es solo docs o Markdown. El check queda en success."

  cargo-deny:
    name: cargo deny check
    needs: changes
    # Misma regla que el job de fmt/clippy/test: un `cambios` fallido
    # corre `cargo deny check`, no un success con el paso pesado salteado.
    if: ${{ !cancelled() }}
    runs-on: ubuntu-latest
    steps:
      - name: Checkout
        if: needs.changes.result != 'success' || needs.changes.outputs.rust == 'true'
        uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1

      - name: cargo deny check
        if: needs.changes.result != 'success' || needs.changes.outputs.rust == 'true'
        uses: EmbarkStudios/cargo-deny-action@bb119f768ea239e765aeaef5769558d4f21213aa # v2.1.5
        with:
          command: check
          # `--locked` es flag global de cargo-deny 0.22: va antes de `check`.
          # Esta action pone `arguments` delante de `command`, y el entrypoint
          # parte el string, así que corre `cargo-deny --locked check`.
          # En command-arguments quedaría después de `check` y 0.22 lo rechaza.
          arguments: --locked
          # El manifest pide rustc 1.100.1. La imagen de la action trae uno
          # anterior; sin esto `cargo metadata` no arranca.
          rust-version: "1.100.1"

      - name: Sin cambios de Rust
        if: needs.changes.result == 'success' && needs.changes.outputs.rust != 'true'
        run: echo "El diff es solo docs o Markdown. El check queda en success."
```

`cargo deny` usa el `deny.toml` de la raíz del repo con la allowlist §11. El build de Electron no entra en este workflow.

Jobs que se suman cuando hay código, y no en el primer PR:

- Fuzz corto de los cinco importadores, `ubuntu-latest`.
- Arnés diferencial Node, cuando el script exista.
- Benches `criterion` con `continue-on-error` hasta tener una baseline Rust; desde la Etapa 3, una regresión mayor al 20 % del tiempo de parseo contra esa baseline es no pasa del PR que la provocó.

## 14. Pasa / no pasa, y el reporte

No pasa, en cualquier PR contra `rust-migration`:

- `fmt`, `clippy -D warnings`, `cargo test` o `cargo deny` rojos en Windows o en Ubuntu.
- `semantic_eq` falla en un fixture de §16 que el PR dice cubrir.
- Se activa `arbitrary_precision` en un crate de producto, o el test de regresión de flatten deja de fallar en `ih-serde-regression`.
- Un `Snapshot` o un show completo viaja por `broadcast`.
- Una secuencia de `proptest` del actor salta o repite versión.
- `try_send` con la cola llena bloquea el hilo que llama, o la UI no ve ese `TrySendError::Full` como `EngineError::Busy`.
- Un crash a mitad de escritura deja un `.show`, `projects.json`, `media.json` o `settings.json` truncado, o el temporal se escribe en otro volumen.
- Dos `ShowSave` de la misma ruta corren a la vez, uno con `version` igual o más vieja que la ya aceptada no recibe `StoreError::Superseded`, o el archivo final no es el de la versión más nueva.
- Tres `ShowSave` seguidos del mismo show devuelven `StoreError::Conflict`. Un cambio externo real no devuelve `StoreError::Conflict`.
- Un `ShowSave` que no entró (`TrySendError::Full`) se reintenta con el estado viejo, o uno de `version` igual o más vieja pisa en disco un save más nuevo.
- Un `ShowRename` con un `ShowSave` pendiente vuelve a crear el archivo con el nombre viejo, el pendiente no es `StoreError::Superseded`, o el `name` interno del `.show` nuevo no es el nombre nuevo.
- El archivo bloqueado en Windows se reporta como `EngineError::Busy`, `TrySendError::Full` o `StoreError::Busy`, en vez de `StoreError::SharingViolation`. `ReplaceFileW` ante 1176 o 1177 no cae a `MoveFileExW` dentro del tope, o el temporal se adopta como `.show`.
- El replace de Windows se prueba con un lector abierto sin `FILE_SHARE_DELETE`, o los reintentos no tienen tope.
- Un parser prioritario hace panic con el corpus de fuzz.
- La app hace panic si falta la DLL de NDI o de DeckLink, o si falta `ffmpeg` en el test `media_open_without_ffmpeg`.
- Rust borra un JSON ilegible, o reescribe ids duplicados al leer.
- Aparece `unsafe` fuera de un `*-sys`.

Pasa con observación (no frena, se anota): reorden de claves con `semantic_eq` en verde; `ImportError::Unsupported` explícito para MediaShout MDB si el lector Rust no está, siempre que EasyWorship SQLite sí importe; DPI mixto todavía no corrido porque el prototipo de UI no existe.

Formato del reporte, en el comentario del PR:

```text
QA: PASA | NO PASA
Commit: <sha>
OS corridos: ubuntu-latest, windows-latest
Comandos:
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  cargo deny check

Falló:
  - <test> — <assert>
Cómo reproducir:
  cargo test -p <crate> <test> -- --nocapture

Observaciones:
  - <lo que no frena>
```

Si no se pudo correr un OS, el reporte dice no pasa por cobertura, no inventa el tick.

## 15. Riesgos de salida, video y audio

Además de los que ya lista ARCHITECTURE §17:

| Riesgo | Dónde está hoy | Qué test lo cubre |
| --- | --- | --- |
| Monitor desconectado | `OutputLifecycle.ts`: `display-removed` llama `restoreAllOutputBounds`. Si la ventana murió, no la recrea | `DisplaySource` falso: `displaced`, sin salto al primario, replug limpia el estado |
| DPI mixto y `x` negativo | `OutputBounds.getRenderBounds`, `screen.getDisplayMatching` | Prototipo Windows §10. El motor no reescribe `settings.json` |
| Video pesado bloqueando el documento | El frame de NDI/OMT/RTMP hoy va por el capture, no por el JSON del show | §4.1 `frames_do_not_lag_the_document` |
| Audio y niveles | `processAudio.ts`, ruteo, Icecast, Opus | El buffer no es un `Command`. Un test de backpressure del audio no llena el mpsc del actor |
| NDI / DeckLink / OMT sin SDK | `loadGrandiose`, `getMacadam` | §9 |
| LTC / MTC | `src/electron/timecode/LTC.ts`, `MTC.ts` | No pasa por el actor. Etapa 6, con dispositivo falso |
| RTMP y `ffmpeg.exe` | `ffmpegManager.ts`, `RtmpStreamer.ts` | §8, con y sin binario |
| Medio faltante | paths en `show.media` y en el id de un ítem de proyecto | error tipado, show igual abre |
| Biblioteca grande | `loadShows` lee de a tandas | Bench de Etapa 3, no un golden commiteado |
| Zip-slip en backups | `yauzl` hoy, crate `zip` después | un path `..` en el zip no escribe fuera del destino |
| Corte de luz a mitad de save | `writeFile` de Electron no es replace atómico en todos los casos | §5 |
| OneDrive / Dropbox con el archivo abierto | `EPERM` en `safeStoreSet`; `ReplaceFileW` puede devolver 1176 o 1177 | reintento de §5, fallback a `MoveFileExW` y, si no alcanza, `StoreError::SharingViolation`. Un contenido escrito por otro proceso es `StoreError::Conflict` (M3) |
| Dos `.show` que solo cambian mayúsculas, o el mismo nombre en NFC y en NFD | En NTFS la mayúscula es el mismo archivo; NFC y NFD son dos archivos. Los dos casos son colisión con error tipado, no un merge al mismo id | §5 |

## 16. Qué valida QA en cada etapa

### Etapa 1 — fundaciones

PRs de ARCHITECTURE §15. QA exige:

- CI de §13 verde en los dos OS, con la allowlist de §11.
- Fixtures de show y de biblioteca en `crates/ih-model/tests/fixtures/`.
- `semantic_eq`, `float_roundtrip`, flatten, `extra_keeps_order_after_remove` y el paquete `ih-serde-regression`.
- `ih-store` abre la carpeta y no modifica el hash. Path con `ñ` y path largo en Windows y en Ubuntu.
- Escritura atómica de §5 para `.show`, projects, media y settings, incluido el crash, `StoreError::SharingViolation` y el fallback de `ReplaceFileW` ante 1176 y 1177.
- Cero `unsafe`. El build de Electron sigue igual.

No se mide RAM ni arranque como condición de merge.

### Etapa 2 — núcleo

- Actor de §4, incluyendo `oneshot`, `Lagged`, el `proptest` de versión y `try_send`.
- Undo/redo restaura y no pierde `extra`.
- `ih-bible` sobre `bible-mini.fsb`.
- Importadores en orden: txt, ChordPro, OpenLP SQLite, ProPresenter protobuf, EasyWorship SQLite. Arnés diferencial y fuzz corto.
- `ih-cli` sin ventana.
- Cola FIFO por ruta: `saves_same_path_are_ordered`, `consecutive_saves_no_self_conflict` (tres `ShowSave`, cero `Conflict`), `retried_save_does_not_override_newer` y `rename_with_pending_save_no_resurrect`. Conflicto por cambio externo al guardar (M3). El watcher puede no estar.

### Etapa 3 — render y salida

- `DisplaySource` falso: unplug, replug, `x` negativo, lista vacía, regla del 50 % solo al mostrar.
- Ningún frame en `Event`.
- Primer bench formal de arranque y de RAM del motor, con el protocolo de §12, comparado contra la tabla de Electron de arriba. Todavía no se exige el umbral de 300 MB / 1,5 s de la app con UI.
- Si hay un color sólido en una salida, se puede colgar el spike de FFmpeg de §8.

### Etapa 4 — medios y audio

- Tests con `ffmpeg` y sin `ffmpeg`.
- Spike de §13 de ARCHITECTURE en Windows, y la decisión escrita en el PR (proceso, enlace o GStreamer).
- Playlist, medio faltante, audio que no llena la cola de comandos.
- Path con `ñ` y path largo en el medio.

### Etapa 5 — UI

- El prototipo de multi-monitor y DPI mixto de §10, con el reporte de las dos pantallas.
- `ih-ui` no es dependencia de `ih-core`. El hilo de UI solo usa `try_send`.
- GPUI, si gana, queda con `rev` de git fijado. Slint, si gana, con versión de crates.io. Los dos pasan por `cargo deny` el día que entran.

### Etapa 6 — red e integraciones

- Remote, stage y controller sobre los hechos chicos del broadcast. Un cliente lento no recibe el snapshot de otro.
- OSC, MIDI y LTC con backend falso en CI; dispositivo real, manual.
- NDI, DeckLink y OMT según §9. Con SDK, manual.
- Sync: no pisar un archivo cambiado en otro lado (M3) antes de subir.

### Etapa 7 — paridad

Checklist. Cada ítem es pasa o no pasa, con el comando o el paso manual.

- [ ] Abre la carpeta de datos de FreeShow (`Shows/`, `Bibles/`, `Config/`, userData) sin borrar ni reescribir ids al leer.
- [ ] Round-trip de `.show`, `.fsb`, `projects.json`, `settings.json`, `media.json` con `semantic_eq`, claves desconocidas vivas, enteros `u64`/`i64` exactos (sin `.0`) y `f64` con `float_roundtrip`. Tres `ShowSave` seguidos del mismo show, cero `StoreError::Conflict`. Un `ShowSave` con `version` igual o más vieja que la ya aceptada recibe `StoreError::Superseded`. Un reintento tras `TrySendError::Full` no pisa un save más nuevo.
- [ ] Escritura atómica: matar el proceso a mitad de un save deja el archivo anterior entero, en Windows y en Linux.
- [ ] Undo y redo de un renombre y de un edit de texto.
- [ ] Importa txt, ChordPro, OpenLP SQLite, ProPresenter protobuf y EasyWorship SQLite. El diferencial contra el TS está verde.
- [ ] Biblia: un versículo por referencia y una búsqueda simple.
- [ ] Proyecto con show, video (path que no existe) y sección. Avanzar y retroceder slide.
- [ ] Dos salidas, una con `x` negativo. Desconectar un monitor marca `displaced` y no salta al primario. Reconectar restaura.
- [ ] DPI mixto 100 % / 150 % o 175 % en Windows, sin reescribir los bounds guardados.
- [ ] Sin DLL de NDI y sin DLL de DeckLink la app arranca y la feature queda inactiva.
- [ ] Sin `ffmpeg` el medio falla con error tipado y el show sigue. Con `ffmpeg` LGPL/GPL hay frame en el slot, no en el actor.
- [ ] Remote y stage reciben hechos chicos. El snapshot de uno no inunda al otro.
- [ ] Cambio externo de un `.show` abierto no se pisa al guardar (`StoreError::Conflict`). Tres `ShowSave` seguidos propios no son `Conflict`. Un `ShowRename` con un save pendiente sube la `version`. El pendiente es `StoreError::Superseded`. No existe el archivo viejo y el `name` interno del `.show` nuevo es el nombre nuevo.
- [ ] `cargo deny` verde con la allowlist de §11. Cero `unsafe` fuera de `*-sys`.
- [ ] Arranque en frío de la UI principal menor a 1,5 s, medido como §12, en la máquina de referencia que fije el PR de release.
- [ ] RAM en el escenario de referencia (biblioteca chica, una salida, sin video 4K) menor a 300 MB PSS o el equivalente de working set que ese PR defina por escrito, al lado de una corrida nueva de Electron con el mismo escenario.
- [ ] Instalador Windows. El updater no entra en este checklist hasta que el PR de `ih-app` lo tenga.
- [ ] `LICENSE` y los créditos a FreeShow / ChurchApps siguen en el repo y en Acerca de.

Un ítem sin correr es no pasa de la etapa, no un «pendiente» mudo.
