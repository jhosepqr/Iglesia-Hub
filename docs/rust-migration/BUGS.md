# Bugs y decisiones chicas que no bloquean la Etapa 0

Salen de la revisión de [UI.md](./UI.md) en el PR #3. No cambian el contrato del actor. Cada ítem nombra cuándo hay que cerrarlo.

## M1. La consola quieta no puede pedir un cuadro por frame

`request_animation_frame` en cada cuadro mantiene despierta la UI aunque no cambie nada. La notebook de referencia es un i5 con Iris Xe. En producto, la vista se despierta cuando cambia el `generation` del slot de frame o de medidor, o con un tick del motor.

El prototipo `crates/ih-ui` ya no pide un cuadro por frame. El medidor es su propia vista y se avisa a `METER_HZ` (1 Hz) solo si hay señal y la barra se mueve al menos un píxel. Ese 1 Hz es el gate de CI. En la Etapa 3 vuelve a por lo menos 15 a 20 Hz, ideal 30 (M21). GPUI marca sucios a los ancestros de la vista que se avisa (`mark_view_dirty`), así que la raíz es un contenedor fino: el header, el escenario y los faders quedan cacheados y no contienen al medidor. El cuadro de toda la ventana se pide solo mientras hay un fundido.

Criterio de la Etapa 3, junto con la meta de RAM del plan (menos de 300 MB). El spike de video sigue pidiendo el cuadro siguiente: el video de prueba tiene que moverse, y esa rama no es el binario de producto.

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

## M6. Panic del pin de GPUI en el camino de los displays

Sale de la review del PR #9. El Juez lo dejó como condición bloqueante abierta de la Etapa 3. Bloquea el primer PR de la Etapa 3 que abra la ventana de salida. Se destraba con el crate `gpui` vendorizado y un test por cada panic.

Con la opción A de [UI.md](./UI.md) §8, consola y proyector comparten el hilo de UI. Un panic ahí se lleva los dos. En el pin `69e2130295c2649963eb639fc70b4f2ee8ea1624` estos puntos pasan a `Result` y `log_err`. El `[patch."https://github.com/zed-industries/zed"]` apunta por `path` a `third_party/gpui` y está activo. Cada test simula el unplug y verifica que la consola sigue viva.

Los números se releyeron en ese rev y coinciden. El parche está en `third_party/gpui` (Apache-2.0, `PATCHES.md`). Las decisiones puras están en `src/platform/display_probe.rs`. `ih-gpui-display` las incluye y `cargo test --workspace` las corre en `ubuntu-latest` y en `windows-latest`.

M6 queda cerrado. `ubuntu-latest` y `windows-latest` corren `cargo test --workspace`, que incluye `ih-gpui-display` y el marcador de `ih-ui`. `macos-latest` y el paso `gpui en Windows` corren `cargo check -p ih-ui --locked` con el lock de la raíz (`third_party/gpui/Cargo.lock` no existe) y el mismo marcador. `cargo tree -p ih-ui -i gpui` tiene que mostrar `third_party/gpui`.

- `crates/gpui/src/platform/windows/display.rs:67`, `WindowsDisplay::new_with_handle`, `expect` si `GetMonitorInfo` falla. `handle_display_change_msg` la llama (`windows/events.rs:851`). La misma función hace `unwrap` en la línea 73 y otro `expect` en la 75; el parche los pasa junto con el `expect` de la 67. Test: `new_with_handle_sobrevive_si_get_monitor_info_falla` (el `BOOL` en falso, el índice ausente y el DPI que no llega). El mensaje de la ventana usa `display_change_from_os`: test `handle_display_change_sobrevive_con_monitor_invalido`. En `windows-latest`, `get_monitor_info_con_hmonitor_invalido_no_paniquea` llama a `GetMonitorInfoW` con un `HMONITOR` nulo y mete ese `BOOL` en la misma función. No llama al método `handle_display_change_msg` de GPUI: ese tipo no está en este workspace.
- `crates/gpui/src/platform/windows/display.rs:253`, `get_scale_factor_for_monitor`, `assert_eq!(dpi_x, dpi_y)`. M31: el factor sale de `dpi_x`, el call site loguea el par y el monitor sigue en la lista. Test: `scale_factor_sobrevive_si_el_dpi_no_es_cuadrado`.
- `crates/gpui/src/platform/mac/display.rs:61`, `MacDisplay::all`, `panic!` si `CGGetActiveDisplayList` no devuelve 0. Test: `mac_all_sobrevive_si_cg_get_active_display_list_falla`.
- Los `expect` de `App::displays()`, que entra por `new_with_handle_and_id`: línea 102 y línea 106. Un test por cada `expect`: `displays_sobrevive_si_get_monitor_info_falla` y `displays_sobrevive_si_el_scale_factor_falla`.
- `windows/window.rs`, `WindowsWindow::new`: `WindowsDisplay::new(display_id).unwrap()` y `primary_monitor().unwrap()` al abrir la ventana. Los dos pasan por `display_for_new_window` y salen con `context("display no disponible")`. Test: `abrir_ventana_sin_monitor_no_paniquea`. En la misma función, `context.inner.take().unwrap()` y `get_module_handle().expect` también pasan a `Err`.

No hay fork. `third_party/gpui` es el crate completo de ese rev, con el `Cargo.toml` normalizado (sin `workspace = true`) y estos parches. Las deps internas de Zed (`collections`, `gpui_macros`, `http_client`, `refineable`, `semantic_version`, `sum_tree`, `util`, `util_macros`, `media`, `reqwest_client`) quedan como git del mismo rev; no se vendorizan. `gpui_macros` y `reqwest_client` dependen de `gpui` solo como dev-dependency, así que `cargo build` no se cicla. El detalle y cómo regenerar el árbol están en `third_party/gpui/PATCHES.md`. `libc = "=0.2.189"` y `mio = "=1.2.4"` no se mueven. En el vendor, `libc` queda en `"0.2"`, el valor de Zed.

`gpui::IH_M6_PATCHED` la exporta solo este vendor. `crates/ih-ui` la lee en `el_binario_usa_el_gpui_vendorizado`. No es `assert!` sobre la constante: clippy `assertions_on_constants` lo niega con `-D warnings`. El test hace `if !gpui::IH_M6_PATCHED { panic!(...) }` y llama a `probe_monitor_info(false)`. Corre en los tres sistemas. `display_probe` está reexportado en la raíz con `#[doc(hidden)]`. El pin no tiene ese módulo: si el `[patch]` se cae, ese test no compila.

`third_party/gpui/tests/ih_m6_patched.rs` usa el mismo `panic!`. No entra en `cargo test --workspace` porque el vendor está en `exclude`.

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

## M23. Panic sin GPU en `ih-ui`

En `rust/1-ui-layout` (PR #8, `50cb8e6a`), `crates/ih-ui/src/view.rs` hace `expect` si `open_window` falla. Sin GPU el `App` de GPUI no abre la ventana y el hilo paniquea. Los `expect` están en la línea 77 (`WindowMode::Empty`, «abrir la ventana vacía»), la 81 (`Pulse`, «abrir la ventana de pulso») y la 88 (`Console` y `Muted`, «abrir la ventana de la consola»). El encargo los ubicó en 76, 80 y 87: 76 y 80 son el `open_window` de la línea anterior, y 87 cierra el closure de la consola.

El crate está en esta rama. Este rebase no cambia el `expect`. La propuesta sigue siendo que el `Err` de `open_window` se loguee (el aviso de M5, o `log_err`) y el proceso salga con código 1, sin panic. Un test puede pasarle un `Err` ya armado a esa función, sin GPU.

## M30. Panic sin GPU al abrir la ventana de video

En `rust/spike-video-gpui` (PR #10, `56adfc4d`), `crates/ih-video-spike/src/view.rs:194` hace `expect("abrir la ventana de video")` sobre `open_window`. Es el mismo corte que M23, en el spike de video. El crate está en esta rama. Este rebase no cambia el `expect`. La propuesta es la de M23: loguear el error y salir sin panic.

## M31. DPI no cuadrado no saca el monitor de la lista

En el pin, `assert_eq!(dpi_x, dpi_y)` paniqueaba. La primera versión del parche devolvía `Err` y `displays()` se salteaba ese monitor. `MDT_EFFECTIVE_DPI` documenta que los dos valores vienen iguales, así que el caso es teórico. El factor ahora sale de `dpi_x`, `get_scale_factor_for_monitor` y los dos constructores loguean el par, y el monitor queda. El test `scale_factor_sobrevive_si_el_dpi_no_es_cuadrado` afirma escala 1.5 para 144×120.

## M32. `MacDisplay::primary()` con cero pantallas

`objectAtIndex(screens, 0)` sobre un array vacío (Mac dormida, clamshell sin monitor) tira `NSRangeException` y aborta. Es el mismo corte que M6. La devolución tiene que ser `Option`. No entra en este PR: `platform.rs:593` arma `Some(Rc::new(primary()))` y `window.rs:630` hace `unwrap_or_else(MacDisplay::primary)` y después usa `display.bounds()` (línea 657). El job `macos-latest` ahora compila el archivo, pero el cambio de firma toca esos dos callers. Queda abierto.

## M33. `ShowWindow(SW_SHOWNORMAL)` en el unplug

En `windows/events.rs`, al desconectarse una pantalla el pin llama `ShowWindow` con `SW_SHOWNORMAL`. La ventana vuelve a tamaño normal. Una salida a pantalla completa sale de fullscreen en vivo. No es de M6. Para la Etapa 3, la salida tiene que volver a fullscreen en la pantalla que quede. El comentario está al lado de la llamada. No se cambia el comportamiento.

## M34. Leak de `CFUUID` en `MacDisplay::uuid`

`CGDisplayCreateUUIDFromDisplayID` sigue la regla Create y el `uuid()` de `mac/display.rs` no llama a `CFRelease`. Se llama en cada enumeración. Queda abierto. El job `macos-latest` ahora compila el archivo, pero el `CFRelease` pide un cast que no se adivina: no se cambia el leak en este PR.

## M35. En Windows `DisplayId` es el índice de enumeración

`WindowsDisplay::new(display_id)` hace `available_monitors().nth(display_id.0)`. Ese id es el índice de `EnumDisplayMonitors`, no un id estable. Si se desconecta un monitor, los índices se corren y el mismo id apunta a otra pantalla. La salida puede terminar en el monitor del operador sin error. Mac no tiene este corte: `CGDirectDisplayID` es estable.

No se arregla en este PR. En la Etapa 3 hay que guardar el `uuid` del display elegido y resolverlo por uuid al abrir y al reconectar, no por índice. El `unwrap` de cuando el índice ya no existe es otro corte, y ese sí pasa a `Err` en `WindowsWindow::new`.
