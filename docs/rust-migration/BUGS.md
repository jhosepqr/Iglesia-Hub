# Bugs y decisiones chicas que no bloquean la Etapa 0

Salen de la revisión de [UI.md](./UI.md) en el PR #3. No cambian el contrato del actor. Cada ítem nombra cuándo hay que cerrarlo.

## M1. La consola quieta no puede pedir un cuadro por frame

`request_animation_frame` en cada cuadro mantiene despierta la UI aunque no cambie nada. La notebook de referencia es un i5 con Iris Xe. En producto, la vista se despierta cuando cambia el `generation` del slot de frame o de medidor, o con un tick del motor.

El prototipo `crates/ih-ui` ya no pide un cuadro por frame. El medidor es su propia vista y se avisa a `METER_HZ` (1 Hz) solo si hay señal y la barra se mueve al menos un píxel. Ese 1 Hz es el gate de CI. En la Etapa 3 vuelve a por lo menos 15 a 20 Hz, ideal 30 (M21). GPUI marca sucios a los ancestros de la vista que se avisa (`mark_view_dirty`), así que la raíz es un contenedor fino: el header, el escenario y los faders quedan cacheados y no contienen al medidor. El cuadro de toda la ventana se pide solo mientras hay un fundido.

Criterio de la Etapa 3, junto con la meta de RAM del plan (menos de 300 MB). El spike de GPUI puede seguir pidiendo el cuadro siguiente: el video de prueba tiene que moverse, y esa rama no es el binario de producto.

## M2. Quién es dueño del event loop de las salidas

GPUI se queda con el loop de la plataforma en el hilo principal. Si `ih-output` abre ventanas con winit en ese mismo hilo, en Windows el proceso se cuelga. Hay que decidirlo antes de `rust/3-*`.

Las dos opciones que quedan abiertas:

- Las salidas son ventanas de GPUI, y `ih-output` no crea un event loop propio.
- `ih-output` abre sus ventanas en otro hilo, con `EventLoopBuilderExtWindows::with_any_thread`.

Mezclar los dos loops en el hilo principal no es una opción.

## M3. Tope del buffer de eventos anterior al snapshot

`UI.md` §3.3 acumula los eventos que llegan antes del primer snapshot, y también los que llegan mientras el oneshot sigue abierto. Ese buffer tiene el tope de la capacidad del broadcast (el ejemplo de ARCHITECTURE es 64).

Si el buffer se llena, se descarta y se trata como `RecvError::Lagged`: se tira el estado derivado y se pide otro snapshot. Un solo snapshot en vuelo. Sin el tope, un productor rápido de hechos chicos puede crecer el buffer sin límite mientras la UI espera el oneshot. El test es `pre_snapshot_buffer_is_bounded`. El spike todavía hace `buffered.push` sin tope.

## M4. `EngineError::Busy` no es el archivo bloqueado

`EngineError::Busy` es la cola de comandos llena (`TrySendError::Full` adentro del handle; afuera solo `EngineError`). En un comando discreto lo muestra el banner «Motor ocupado. No se aplicó. Tocá de nuevo.». En `ShowSave` agenda un reintento con backoff del estado más nuevo (`UI.md` §3.5).

`StoreError::SharingViolation` es el archivo bloqueado (ARCHITECTURE §12, `FILE_SHARE_DELETE` y el reintento del rename). La UI lo muestra como «El archivo está en uso.». `Conflict` es otro banner. `Superseded` es un estado normal, no un error.

## M5. Sin GPU, el aviso tiene que ser legible

En el commit `392ce7fe`, QA abrió `ih-app` en esta VM sin un ICD de Vulkan usable. El proceso se caía con `NoSupportedDeviceFound` (`blade-graphics` 0.7.1, `vulkan/init.rs`). Desde `39ceccd6` el spike atrapa ese fallo, muestra un aviso y sale con código 1. En Windows el aviso es un `MessageBox`. El camino de Direct3D 11 de la notebook se confirma en la Parte C de [WINDOWS-CHECKLIST.md](./WINDOWS-CHECKLIST.md): si no abre, el cuadro se lee y el proceso no queda colgado. Esa parte todavía no se corrió.

## N8. En la Etapa 2 el rename no reencamina el save

`UI.md` §3.1 y §3.5 copian ARCHITECTURE §12 en `11727d3`: `ShowRename` reencamina un `ShowSave` pendiente a la ruta nueva, o ese save sale `Superseded`, y el corte de `version` es por ruta.

Lo acordado para la Etapa 2 es otro. El rename sube la `version`. El pendiente sale `Superseded` sin reencaminar. El corte de versión va por `ShowId`, no por ruta. Si el corte queda por ruta, después del rename la ruta nueva arranca sin historial y un save viejo reintentado entra.

`rust/2-core-shows` no implementa el reencaminado al pie de la letra. Cuando se corrija ARCHITECTURE, las frases de `UI.md` cambian en el mismo PR. Hasta entonces el texto de `UI.md` sigue a `11727d3` y esta nota es la que manda para la Etapa 2.

## M6. Pánicos de GPUI al consultar pantallas

Sale de la revisión del PR #9. Con la opción A de [UI.md](./UI.md) §8, consola y proyector comparten el hilo de UI. Un panic ahí se lleva los dos. El patch usa `Result` y registra los errores en el camino de las pantallas. Los números de línea son del pin `69e2130295c2649963eb639fc70b4f2ee8ea1624`.

- `crates/gpui/src/platform/windows/display.rs:67`, `WindowsDisplay::new_with_handle`, `expect` si `GetMonitorInfo` falla. `handle_display_change_msg` la llama (`windows/events.rs:851`). La misma función hace `unwrap` en la línea 73 y otro `expect` en la 75; el parche los pasa junto con el `expect` de la 67. Test: `new_with_handle_sobrevive_si_get_monitor_info_falla` (el `BOOL` en falso, el índice ausente y el DPI que no llega). El mensaje de la ventana usa `display_change_from_os`: test `handle_display_change_sobrevive_con_monitor_invalido`. En `windows-latest`, `get_monitor_info_con_hmonitor_invalido_no_paniquea` llama a `GetMonitorInfoW` con un `HMONITOR` nulo y mete ese `BOOL` en la misma función. No llama al método `handle_display_change_msg` de GPUI: ese tipo no está en este workspace.
- `crates/gpui/src/platform/windows/display.rs:253`, `get_scale_factor_for_monitor`, `assert_eq!(dpi_x, dpi_y)`. M45: el factor sale de `dpi_x`, el call site loguea el par y el monitor sigue en la lista. Test: `scale_factor_sobrevive_si_el_dpi_no_es_cuadrado`.
- `crates/gpui/src/platform/mac/display.rs:61`, `MacDisplay::all`, `panic!` si `CGGetActiveDisplayList` no devuelve 0. Test: `mac_all_sobrevive_si_cg_get_active_display_list_falla`.
- Los `expect` de `App::displays()`, que entra por `new_with_handle_and_id`: línea 102 y línea 106. Un test por cada `expect`: `displays_sobrevive_si_get_monitor_info_falla` y `displays_sobrevive_si_el_scale_factor_falla`.
- `windows/window.rs`, `WindowsWindow::new`: `WindowsDisplay::new(display_id).unwrap()` y `primary_monitor().unwrap()` al abrir la ventana. Los dos pasan por `display_for_new_window` y salen con `context("display no disponible")`. Test: `abrir_ventana_sin_monitor_no_paniquea`. En la misma función, `context.inner.take().unwrap()` y `get_module_handle().expect` también pasan a `Err`.

El workspace usa el GPUI vendorizado por `[patch]`. El test `el_binario_usa_el_gpui_vendorizado` de `ih-ui` verifica el marcador y la respuesta ante un monitor inválido en Ubuntu, Windows y macOS. `ih-gpui-display` prueba las transiciones sin abrir ventanas y en Windows también llama a `GetMonitorInfoW` con un handle inválido. [Detalle del parche](../../third_party/gpui/PATCHES.md).

## Menores del review de `5ef7341` (`ih-model`)

No se arreglan en este PR. Quedan anotados para no perderlos.

### M7. `map_json_error` clasifica por el texto del mensaje

`NotTuple` y el surrogate suelto se reconocen por el texto de serde_json (`ih-model-not-tuple`, `surrogate`, `unexpected end of hex escape`). Un bump de serde_json puede cambiar la variante en silencio. Los tests de `parse_cases` cubren el texto de esta versión. No se clavó la versión con `=` ni `~`.

### M8. `write_show` mapea un error del serializer a `ParseError::Syntax`

La variante es la de parseo. Una `Serialize` o `Io` describiría mejor el caso. No se cambia.

### M9. Un archivo de solo NBSP es `Empty`

`prepare` usa `char::is_whitespace`, así que un archivo que solo tiene NBSP (`U+00A0`) es `ParseError::Empty` y no `Syntax`. Trivial. No se cambia.

### M10. `to_value` no arma `34000e0040000`

`serde_json::to_value` de un show con `timestamps.created: 34000e0040000` falla con `number out of range`. `semantic_eq` no se puede calcular. Es el arnés de tests, no el camino de producto.

Reproducción del camino de producto, sin `arbitrary_precision`:

- Campo tipado `u64`: `parse_show` de `["id",{"timestamps":{"created":34000e0040000}}]` abre, avisa `RawFallback` y `write_show` devuelve los mismos bytes.
- `extra` y un `Value` (`{"zz":34000e0040000}`, `slides.s.future`, `quickAccess.n`): el show abre, el subárbol queda en crudo, avisa `NumberOutOfRange` en esa ruta y `write_show` devuelve el token byte a byte. FreeShow lo leería como Infinity y al guardar escribiría `null`.

El test `raw_exponent_past_f64_can_be_compared` afirma ese error de `to_value`. El show, en el camino de producto, abre.

### M11. `1e400` en un `f64` es error de sintaxis

Un `volume: 1e400` da `ParseError::Syntax` con `number out of range`. JavaScript lo lee como `Infinity`. Es raro. `ih-model` no lo recupera. El test `number_out_of_range_stays_syntax` afirma que sigue siendo sintaxis.

### M12. `Index<&str>` de `JsonValue` devuelve `null` en un objeto

`Index<&str>` sobre `JsonValue`, a través de `promote`, devuelve `null` en `zz["a"]` cuando el valor es un objeto, un array o un `Raw`. El código de producto tiene que usar `get()`. Lo marcaron QA y el Revisor.

### M18. `blending` en `OpenAny` no avisa un tipo distinto

`left`, `right`, `rotate`, `opacity` y `offset` son `OpenAny` para que un entero de FreeShow no salga con `.0`. Un `"opacity":"50"` entra como string y el parse no emite `TypeMismatch`. El test `blending_string_no_avisa_el_tipo` afirma ese comportamiento. La alternativa, si se quiere el aviso sin perder la grafía, es un `Lenient<JsNumber>`.

### M19. Un `.show` renombrado a `.fsb` no es una biblia

`[id, {show}]` entra por la tupla. Los campos de `Bible` son opcionales y el resto va a `extra`, así que el valor queda `Valid` y `books` no está. `parse_bible` emite un `Diagnostic` `TypeMismatch` («parece un .show abierto como .fsb: no tiene books», o «falta books» si no hay claves de show) y no rechaza el archivo. El JSON escrito no cambia: no se inventa `books`. El test `show_renombrado_a_fsb_avisa` lo cubre. Un `ParseError` duro queda afuera: un tipo inesperado no tira el archivo.

### M20. La clave duplicada se recupera por el texto `duplicate field`

`Lenient` decide el last-wins con `message.contains("duplicate field")`. Si serde cambia ese texto, la recuperación deja de entrar y el objeto cae a `Raw` sin un fallo de compilación. El test `libro_con_clave_duplicada_sigue_tipado` lo atrapa en esta versión. Es el mismo estilo que M7: se clasifica por el mensaje.

## M13. Las capas de un fundido encadenado no se descartan

`mix` en `crates/ih-ui/src/state.rs` deja toda capa con opacidad mayor a cero. Cada corte a mitad de fundido guarda la anterior a `x·(1−t)`, y solo se aplasta si pasan 300 ms sin otro corte. Cortes cada 16 ms hacen crecer la lista sin tope, y cada capa pinta una diapositiva entera.

Cuando se conecte el motor, tirar las capas con opacidad menor a 1/255 y dejar como máximo tres.

## M14. `playback()` del mock no es el layout activo

`Show::playback` en `crates/ih-ui/src/mock.rs` usa el primer layout que tiene diapositivas, no `settings.activeLayout`. `filter_map` se traga una referencia rota y corre los índices. Recorre slides por cada id del layout, en cada cuadro.

Alcanza para el mock. No se copia. Cuando entre el motor, el orden sale de `ih-model`.

## M15. Una línea vacía de letra no es una línea que sobra

`Slide::plain_lines` tira las líneas vacías. En FreeShow una línea vacía es un renglón en blanco a propósito, y sacarla cambia el texto. El mock puede seguir así. El texto que venga del motor tiene que conservar ese renglón.

## M16. En Windows un tamaño mal escrito no se ve

El binario lleva `windows_subsystem = "windows"`. Un `IH_UI_SIZE` mal formado sale con código 1 por `eprintln`, y no hay consola. El hook de pánico (`remember_panics` en `crates/ih-ui/src/lib.rs`) pisa el log con `fs::write` y reemplaza el hook anterior.

Hay que mostrar el error de tamaño en un `MessageBox` o en el log. El hook tiene que abrir el archivo con `OpenOptions::append` y llamar al hook anterior (`take_hook`).

## M17. Con factor mayor que 1, `prepare_us` mezcla dos mediciones

En `crates/ih-video-spike/src/view.rs`, `prepare_new` llama a `build_image` para el frame entero. Si `upload_factor` es mayor que 1, `image_at_factor` llama a `build_image` otra vez para el escalado. Las dos empujan a `prepare_us`, y el p50/p95 mezcla las dos poblaciones. Con factor 1 hay una sola llamada: es lo que midieron las corridas de Windows (`prepare_p50_us` 0, `prepare_p95_us` 1).

Lo dejó el Revisor en el OK sobre `2f3d864a` (https://github.com/jhosepqr/Iglesia-Hub/pull/10#pullrequestreview-6101458158). No bloquea ese OK. No se cambia el código. Si más adelante hace falta el percentil con factor distinto de 1, se mide solo el `build_image` del job que se pinta.

## M21. METER_HZ provisorio por WARP

`METER_HZ` en `crates/ih-ui/src/state.rs` está en 1. Esos 1 Hz son solo el gate de CI: en `windows-latest` WARP rasteriza en CPU, y una ventana vacía a 30 Hz ya costaba 51,6 % de un núcleo.

Antes de cerrar la Etapa 3, el medidor vuelve a por lo menos 15 a 20 Hz (ideal 30) y se valida en la Iris Xe con la misma tabla de (a) a (d). Si ahí también sale caro, se ataca con redibujo parcial o entendiendo el costo por cuadro de GPUI, no bajando la frecuencia.

### M22. Fuzz de `.fsb` y de la biblioteca

QA pidió un target para el parseo de `.fsb` y de la biblioteca (proyectos, ajustes, temas, escenario, overlays, templates, eventos). Quedó cubierto en `rust/1-store-read`.

- `crates/ih-model/tests/library_bytes.rs` corre en `cargo test`. Son 64 casos de bytes arbitrarios (0 a 2048) por parser, más los fixtures de `tests/fixtures/`. `ParseError` es una entrada inválida. Si el parse es `Ok`, escribir y volver a leer no paniquea, y `semantic_eq` cierra cuando los dos `to_value` cierran. Los dos `Err` de `to_value` también cierran (M10). Un solo lado `Err` falla el caso.
- `parse_fsb` entra en ese test y en `fuzz/fuzz_targets/parse_fsb.rs`. No se pide igualdad al reparsear el body: `importFSB` hace `bible[1] || bible`, así que `[[1,2],[3,4]]` deja el body en `[3,4]` y un segundo parse devolvería `4`. El test `un_array_anidado_no_se_reparsea_como_fsb` afirma ese corte.
- `fuzz/fuzz_targets/parse_library.rs` hace el mismo round-trip con libFuzzer. `fuzz/` es un workspace aparte: pide nightly y no entra en los cuatro jobs ni en `cargo deny` del producto. En CI corre el proptest.

### M24. Dos `name` no vacíos: el índice se queda con el primero

`parseJSON` (`src/electron/utils/files.ts:1373-1390`, `main`) hace `JSON.parse` en `files.ts:1377`. Una clave repetida se queda con el último valor: si la raíz trae `"name": "Primero"` y después `"name": "Segundo"`, FreeShow muestra `Segundo`. El índice de `ih-store` corta en el primer `name` string no vacío y se queda con `Primero`. `load_show` / `load_bible` sí usan el parser completo, que es last-wins.

Un `name` `""` no entra en este caso: no corta, y se sigue hasta un `name` con texto. Si el único `name` está vacío, el índice usa el tallo del archivo.

No se cambia el corte del primer `name` no vacío en este PR.

### M25. La sigma final no entra en la clave de colisión

`collision_key` hace NFC y después `to_lowercase` del nombre entero. `to_lowercase` aplica la sigma final según el contexto: `ΟΔΟΣ.show` baja a `οδοσ.show` (después sigue `.show`, así que la sigma no es final) y `οδος.show` se queda con `ς`. No colisionan. En NTFS la comparación es en mayúsculas y sí serían el mismo archivo. `shows_named("οδος")` cae en el mismo caso.

No se toca en este PR. La propuesta del Revisor: un case fold simple por carácter (`c.to_lowercase()` de a uno, o mapear `ς` → `σ` después de bajar), o armar la clave del tallo y de la extensión por separado.

### M26. `windows_extended_path` no entiende `\\.\`

Un root `\\.\C:\...` entra por la rama UNC y sale `\\?\UNC\.\C:\...`, que no existe. Nadie lo va a tipear, pero `dunce` puede devolver ese prefijo.

No se toca en este PR. La propuesta del Revisor: tratar `\\.\` como `\\?\`, o devolver `None` y usar el path tal cual.

### M27. NTFS con distinción de mayúsculas por carpeta

En Windows, `lowercase_open_is_this_file` trata un `*.SHOW` o un `*.FSB` como el mismo archivo que `<tallo>.show` / `<tallo>.fsb` porque NTFS no distingue mayúsculas y `readdir` devuelve un solo nombre. `fsutil file setCaseSensitiveInfo` (lo usa WSL) hace que esa carpeta sí distinga. Ahí el índice diría que el archivo es legible y FreeShow no lo abriría: `loadShowsCache` (`files.ts:1229`), `loadShowsAsync` (`files.ts:1311`) y `loadScripture` (`responsesMain.ts:313`) reabren la extensión en minúsculas.

No se toca en este PR. La propuesta del Revisor: comparar por `GetFileInformationByHandle` (volume serial + file index) vía `windows-sys`, si eso no mueve `libc`. `file_index` de `std` sigue siendo nightly.

### M28. Un show listado puede fallar al cargar

`open_root` corta en el primer `name` no vacío de la raíz. Un `.show` truncado después de ese nombre entra al índice sin error y `load_show` falla recién ahí. Lo mismo si el resto del JSON es inválido, o si el `name` tenía un surrogate suelto: el índice conserva el id (y en ese caso usa el tallo, con `NameFallback`) y el parser completo rechaza el archivo.

Es el costo de no armar el árbol al abrir. La UI tiene que mostrar el error de `load_show` y no asumir que listado es cargable. Quedó en el doc de `list_shows`, `load_show` y `open_root`. Que FreeShow sí abra ese surrogate suelto es M29.

### M29. Un surrogate suelto que FreeShow acepta

FreeShow escribe con `JSON.stringify`. Desde ES2019 ese llamado deja un surrogate suelto como `\ud800` y `JSON.parse` lo vuelve a leer. Pasa, por ejemplo, con un título cortado por `substring` en medio de un emoji. serde_json, y con él `ih-model`, rechaza ese archivo: el show carga en FreeShow y acá `load_show` devuelve `ShowLoad`.

No viene de este delta. Es el parser de #6/#7. No se toca en este PR. La opción más directa: reemplazar el surrogate por U+FFFD en un preproceso de compat, con un Diagnostic.

### M30. Un doble clic al abrir un show puede devolver Busy

`ih-core` admite una lectura de show en curso. Si un doble clic envía el segundo `OpenShow` mientras sigue en curso la primera lectura, el motor devuelve `EngineError::Busy` para ese segundo intento aunque quede espacio en la cola. La primera lectura sigue en curso y puede completar. Al conectar la UI, comprobar el doble clic y evitar que la respuesta de la segunda petición sustituya el resultado de la primera.

### M31. IDs de show repetidos

Cuando la carga de FreeShow encuentra un ID repetido, genera otro con `uid()` y reescribe el segundo archivo con ese ID. Iglesia Hub conserva los archivos y devuelve `StoreError::DuplicateShowId` si se intenta abrir el show por ese ID. El guardado mantiene esa restricción para evitar elegir un archivo ambiguo. [FreeShow](../../src/electron/utils/files.ts#L1237)

### M36. Los tests de guardado usan la caché real del usuario por defecto

Los locks persisten después de cerrar la sesión. Al correr las pruebas, configurar una caché temporal para ese proceso (`XDG_CACHE_HOME` en Linux, `LOCALAPPDATA` en Windows). En macOS corresponde aislar el perfil de pruebas porque la caché proviene de su directorio de usuario. Queda pendiente aislarlo automáticamente también al invocar `cargo test` de forma directa.

### M37. Sin carpeta de caché falla el guardado

Si `dirs::cache_dir()` no devuelve una ruta, una escritura devuelve `SaveError::CacheUnavailable`. La lectura y el guardado sin cambios siguen disponibles. La ubicación alternativa para el lock requiere una decisión explícita.

### M38. Los locks locales no coordinan dos máquinas

Dos instancias que usan una carpeta de red compartida tienen locks en sus propias cachés. Solo el chequeo de conflicto detecta las escrituras externas observadas antes del reemplazo. La cola ordena a los escritores del mismo motor. Para editar la misma carpeta, cerrar FreeShow y usar un único escritor.

### M39. Falta purgar los backups automáticos

Los ZIP automáticos se siguen acumulando en `Backups`. Falta portar `pruneAutoBackups`, que usa antigüedad, un mínimo de copias y una fecha de protección. [backup.ts:116](../../src/electron/data/backup.ts#L116)

## Menores de la segunda revisión del PR #22

[Revisión sobre `06fed501`](https://github.com/jhosepqr/Iglesia-Hub/pull/22#pullrequestreview-6199506195).

### M40. Un guardado posterior a `RenameAliases` puede separar las copias

Si falla el borrado durante el fallback de link y unlink, `self.path` y la caché siguen apuntando al origen. Un `SaveShow` posterior puede reescribir solo ese archivo y dejar dos copias distintas con el mismo ID. Tras reiniciar, Programa ya no puede abrirlas. La revisión propone borrar el origen si coinciden los bytes y, si difieren, invalidar la entrada editable hasta un `ReloadShow`.

### M41. El renombrado en FAT o exFAT en Linux falla de forma segura

En volúmenes sin `RENAME_NOREPLACE` ni hard links, el renombrado no puede completarse y conserva el origen. Falta documentar la limitación explícitamente en `PARIDAD.md`.

### M42. Los duplicados idénticos se pueden abrir, pero el guardado necesita resolverlos

Programa y `OpenShow` aceptan dos copias con bytes idénticos. La escritura aplica la regla estricta de M31 y devuelve `DuplicateShowId`. Falta que el mensaje indique que hay que conservar una sola copia del show.

### M43. El borrador en Programa pierde los avisos de compatibilidad

La ruta de lectura desde el borrador devuelve `compat: None`. Falta conservar los avisos de la lectura original en `PublishedShow`.

## Menores del parche de pantallas del PR #12

### M44. Panic sin GPU al abrir la ventana de video

El spike del PR #10 todavía llama a `expect("abrir la ventana de video")` después de `open_window` en `crates/ih-video-spike/src/view.rs:194`. Queda pendiente registrar el error y salir sin panic.

### M45. DPI no cuadrado no saca el monitor de la lista

En el pin, `assert_eq!(dpi_x, dpi_y)` paniqueaba. La primera versión del parche devolvía `Err` y `displays()` se salteaba ese monitor. `MDT_EFFECTIVE_DPI` documenta que los dos valores vienen iguales, así que el caso es teórico. El factor ahora sale de `dpi_x`, `get_scale_factor_for_monitor` y los dos constructores loguean el par, y el monitor queda. El test `scale_factor_sobrevive_si_el_dpi_no_es_cuadrado` afirma escala 1.5 para 144×120.

### M46. `MacDisplay::primary()` con cero pantallas

`objectAtIndex(screens, 0)` sobre un array vacío (Mac dormida, clamshell sin monitor) tira `NSRangeException` y aborta. Es el mismo corte que M6. La devolución tiene que ser `Option`. No entra en este PR: `platform.rs:593` arma `Some(Rc::new(primary()))` y `window.rs:630` hace `unwrap_or_else(MacDisplay::primary)` y después usa `display.bounds()` (línea 657). El job de GPUI en macOS compila el archivo, pero el cambio de firma toca esos dos callers. Queda abierto.

### M47. `ShowWindow(SW_SHOWNORMAL)` en el unplug

En `windows/events.rs`, al desconectarse una pantalla el pin llama `ShowWindow` con `SW_SHOWNORMAL`. La ventana vuelve a tamaño normal. Una salida a pantalla completa sale de fullscreen en vivo. No es de M6. Para la Etapa 3, la salida tiene que volver a fullscreen en la pantalla que quede. El comentario está al lado de la llamada. No se cambia el comportamiento.

### M48. Leak de `CFUUID` en `MacDisplay::uuid`

`CGDisplayCreateUUIDFromDisplayID` sigue la regla Create y el `uuid()` de `mac/display.rs` no llama a `CFRelease`. Se llama en cada enumeración. Queda abierto. El job de GPUI en macOS compila el archivo, pero el `CFRelease` pide un cast que no se adivina: no se cambia el leak en este PR.

### M49. En Windows `DisplayId` es el índice de enumeración

`WindowsDisplay::new(display_id)` hace `available_monitors().nth(display_id.0)`. Ese id es el índice de `EnumDisplayMonitors`, no un id estable. Si se desconecta un monitor, los índices se corren y el mismo id apunta a otra pantalla. La salida puede terminar en el monitor del operador sin error. Mac no tiene este corte: `CGDirectDisplayID` es estable.

No se arregla en este PR. En la Etapa 3 hay que guardar el `uuid` del display elegido y resolverlo por uuid al abrir y al reconectar, no por índice. El `unwrap` de cuando el índice ya no existe es otro corte, y ese sí pasa a `Err` en `WindowsWindow::new`.

## Menores de la revisión del PR #23

[Revisión sobre `91552b9e`](https://github.com/jhosepqr/Iglesia-Hub/pull/23#pullrequestreview-6199728544).

### M50. Los comentarios de GPUI conservan la numeración anterior

El código del vendor todavía cita M31, M33 y M35 para los casos que hoy son M45, M47 y M49. `third_party/gpui/PATCHES.md` documenta la correspondencia.

### M51. El CI no usa los tests ni el lock propios del vendor

`third_party/gpui` está excluido del workspace. El CI no ejecuta sus tests `ih_m6_patched.rs` ni `action_macros.rs` y resuelve con el lock raíz. El test que comprueba el patch activo está en `crates/ih-ui/tests/gpui_patch.rs`.

### M52. El árbol de Cargo de Windows informa la ruta sin validarla

El paso de Windows imprime `cargo tree -p ih-ui -i gpui` y pasa aunque GPUI resuelva desde otra ruta. El test del marcador de `ih-ui` detecta la pérdida del patch.

### M53. API pública de biblioteca en `ih-core` (resuelto)

En `7ccfbe24`, `ih_core::spawn` recibe un `ih_store::DataRoot` ya abierto y el único comando público de lectura por ID abre shows. Faltan la apertura por ruta, el catálogo de shows y Biblias con ID opcional, nombre, ruta y avisos, y la carga de Biblias por ID. El motor tampoco expone un resultado de lectura `Stale` que permita reabrir la carpeta y reintentar el mismo ID una vez. El #15 pasa por `ih-store` para cubrir esos puntos.

El PR #26 añade la apertura por ruta, el catálogo y las cargas por ID con `Stale`. La conexión con la grilla, el reintento y el banner de la consola quedan para el PR de UI posterior.

## Menores del lector de Biblias

### M54. FreeShow puede omitir versículos al ordenar etiquetas de referencia

La etiqueta de Rust conserva la selección completa cuando FreeShow pierde versículos al ordenar rangos prearmados o decimales. [Ejemplos y diferencia intencional](PARIDAD.md#m54-etiquetas-con-rangos-prearmados-o-decimales).

### M55. Un versículo mal formado puede impedir abrir toda la Biblia

El lector de `ih-bible` devuelve `BibleError::InvalidField` cuando un versículo carece de un número válido o contiene `text` o un `value` usado en la migración de un tipo que no es string. FreeShow deja pasar esos valores. Falta una lectura parcial que conserve los versículos válidos con un diagnóstico del origen. Un texto vacío, nulo o ausente sí se puede leer.

### M56. Nombres de catálogo externos en Windows

El lector independiente `BibleLibrary::open` no valida `:` ni los nombres reservados de Windows. La API del motor carga por ID desde el índice. Falta limitar también los nombres externos del lector independiente al catálogo válido.

### M57. Buscar un libro con otra normalización Unicode

`Book::matches` compara las minúsculas sin normalizar NFC/NFD. Un nombre pegado en forma descompuesta puede quedar sin resultados aunque corresponda al mismo libro.

### M58. Nombres de Biblia no representables en UTF-8

El catálogo independiente de `ih-bible` omite los nombres que `file_stem().to_str()` no puede representar. Falta un aviso que identifique la entrada omitida.

### M59. Sintaxis y extremos de `VerseId`

`VerseId::from_str` valida el token completo. `getVerseIdParts` de FreeShow acepta coincidencias parciales. Para `1-2.5` Rust conserva el extremo `2.5`, mientras FreeShow toma `2`.

### M60. El primer `value` numérico no activa la migración

Un número truthy en el primer `value` activa la conversión de FreeShow. Rust activa la migración con un string no vacío y conserva la restricción de tipos de M55.

### M61. El fallback histórico del lector independiente puede ocultar corrupción

`BibleLibrary::open` prueba `Documents/Bibles` si falla el archivo actual, incluidos sus errores de parseo. Si abre la copia antigua, el lector no reporta el error primero. FreeShow hace el mismo fallback. El motor de biblioteca usa su índice y deja fuera esa ruta histórica.

### M62. Avisos que pertenecen a la carpeta

El catálogo del motor publica avisos con cada show o Biblia. Los diagnósticos de sección de `ih-store` (por ejemplo, una carpeta que perdió permisos) y las rutas ajenas a UTF-8 quedan fuera de ese contrato. Las secciones inexistentes se tratan como vacías.
