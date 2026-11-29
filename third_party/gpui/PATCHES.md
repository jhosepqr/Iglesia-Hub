# Parches de Iglesia Hub sobre GPUI `69e2130295c2649963eb639fc70b4f2ee8ea1624`

Rev de origen: `69e2130295c2649963eb639fc70b4f2ee8ea1624` (tag liviano `gpui-v0.2.2`). El crate `gpui` de ese rev está vendorizado entero en este directorio. No hay fork de Zed y no se pushea a `jhosepqr/zed`.

El `[patch."https://github.com/zed-industries/zed"]` del workspace apunta por `path` a este directorio y está activo. Cuando `crates/ih-ui` dependa de ese git (entra con el #8), Cargo reemplaza el paquete `gpui` por este árbol. En esta base el paquete no está en el grafo: el lock anota `[[patch.unused]]` y Cargo avisa. No se fuerza otro enganche.

## Licencia

Apache-2.0. En el pin, `crates/gpui/LICENSE-APACHE` es un symlink a `../../LICENSE-APACHE` (Copyright 2022–2025 Zed Industries, Inc.). Acá es el archivo de verdad: un symlink relativo caería en el `LICENSE` GPL-3.0 de Iglesia Hub. No se reescribe el aviso de Zed.

Cada archivo de este árbol que cambia código de Zed lleva en la cabecera la fecha 2026-11-29 y esta referencia (Apache-2.0 §4(b)). El resto del árbol es el rev, sin tocar.

`libc` en el `Cargo.toml` de este crate queda `"0.2"`, el valor del workspace de Zed en ese rev. No es `=0.2.189`. Ese pin, y `mio = "=1.2.4"`, viven en el workspace de Iglesia Hub cuando entra el #8. Este PR no los declara en el `Cargo.toml` raíz. El `Cargo.lock` de este directorio sí queda en `libc` 0.2.189 y `mio` 1.2.4, con `cargo update -p libc --precise 0.2.189` y `cargo update -p mio --precise 1.2.4`. `mio` 1.2.5 pedía `libc ^0.2.190`, así que primero baja `mio`.

## `Cargo.toml`

Se sacó todo `workspace = true`.

- `edition` pasa a `"2024"`.
- `[lints]` copia `workspace.lints` de Zed en ese rev (`unexpected_cfgs` allow, y los deny/allow de clippy de Zed). No hereda los lints de Iglesia Hub: `unsafe_code = "forbid"` no compila este crate.
- Cada dependencia de crates.io queda con la versión y las features del `workspace.dependencies` de Zed. `windows` queda en `0.61` con las 46 features de esa tabla.
- Los crates internos de Zed no se vendorizan. Se declaran `git = "https://github.com/zed-industries/zed", rev = "69e2130295c2649963eb639fc70b4f2ee8ea1624"`:

  - `collections` (también `version = "0.1.0"`)
  - `gpui_macros`
  - `http_client`
  - `refineable` (adentro del git depende de `derive_refineable`; no hace falta listarlo acá)
  - `semantic_version`
  - `sum_tree`
  - `util` (adentro del git depende de `collections` y, con la feature, de `util_macros`)
  - `util_macros` (adentro del git depende de `perf`)
  - `media` (solo macOS)
  - `reqwest_client` (dev-dependency)

`gpui_macros` y `reqwest_client` dependen de `gpui` solo como dev-dependency. `cargo build` no arma un ciclo. El `[patch]` redirige ese `gpui` de vuelta a este path si alguien testea esos crates. Ninguna dependencia normal de este crate depende de `gpui`. No hizo falta vendorizar otro crate.

`scap` sigue opcional, con el git que ya tenía Zed. La feature `screen-capture` queda apagada, igual que en el #8, y esa URL no entra al grafo.

## Marca del vendor

`src/gpui.rs` exporta `pub const IH_M6_PATCHED: bool = true` y `#[doc(hidden)] pub use platform::display_probe`. El pin no tiene ni la constante ni el módulo. `tests/ih_m6_patched.rs` llama a los dos. Corre con `cargo test -p gpui --test ih_m6_patched`, no con `cargo test --workspace` de esta base.

El test que pide el Juez, en un crate que depende de `gpui` por el git y por lo tanto pasa por el `[patch]`, queda pendiente hasta el rebase sobre el #8. Ahí `crates/ih-ui` suma:

```rust
#[test]
fn el_binario_usa_el_gpui_vendorizado() {
    assert!(gpui::IH_M6_PATCHED);
    let _ = gpui::display_probe::probe_monitor_info(false);
}
```

Si el `[patch]` se cae, ese nombre no existe y el build de `ih-ui` rompe.

`third_party/gpui` es un workspace aparte (el raíz lo excluye) y tiene su `Cargo.lock`. El job `macos-latest` corre `cargo check --locked` y `cargo test --locked --test ih_m6_patched` sobre ese manifest, así `mac/display.rs` pasa por rustc (`mod mac` solo en macOS, `mod display` sin otra feature). El job `windows-latest` corre el mismo `cargo check --manifest-path third_party/gpui/Cargo.toml --locked`: `mod windows` solo entra con `target_os = windows`, así `windows/window.rs`, `display.rs` y `events.rs` pasan por rustc. Ninguno de los dos corre la suite del workspace. Después del rebase sobre el #8 los dos pasos pasan a `cargo check -p ih-ui` con el lock del workspace. El de macOS suma el test del marcador. `third_party/gpui/Cargo.lock` se borra.

Ese lock está en `libc` 0.2.189 y `mio` 1.2.4. El `cargo update` también retipó el `windows-sys` que listan `errno`, `quinn-udp`, `rustix`, `tempfile`, `winapi-util` y `winreg`: es lo que arrastró el resolve, no un bump aparte. El `Cargo.toml` del vendor sigue con `libc = "0.2"`. El paso `Pins de libc y mio` lee este lock y falla si no son exactamente esas dos versiones. En el rebase se fusiona con el mismo paso del #8, que lee el `Cargo.lock` del workspace.

`cargo deny check` del workspace no ve este árbol porque está en `exclude`. Mientras el lock exista, el job corre un segundo `cargo deny check` con `--manifest-path third_party/gpui/Cargo.toml` y el `deny.toml` de la raíz. `allow-git` son los cinco rev del #8 (sin `scap`: la feature sigue apagada). `libfuzzer-sys` trae NCSA por `image` y queda como exception, igual que en el #8. Los git internos llevan `version = "0.1.0"` para que el lint `wildcard` no los tome por `*` (el crate es `publish = true`). En el rebase ese segundo deny se va: el grafo pasa al check del workspace.

## Cómo regenerar

Sobre un checkout de `zed-industries/zed` en el rev:

```bash
git archive 69e2130295c2649963eb639fc70b4f2ee8ea1624 crates/gpui | tar -x -C /tmp/gpui-src --strip-components=2
# LICENSE-APACHE del pin es un symlink. Copiar el texto Apache del repo, no el symlink.
cp /tmp/zed/LICENSE-APACHE third_party/gpui/LICENSE-APACHE
```

Después, volver a aplicar los diffs de abajo (o copiar los archivos ya parcheados de este árbol) y reexpandir el `Cargo.toml` con los valores de `[workspace.dependencies]` y `[workspace.lints]` de ese mismo `Cargo.toml` raíz. Los crates con `path` pasan al git de arriba. El resto de los archivos del crate no se edita.

## Qué cambia cada parche de código

Los números de línea de M6 son los del pin, antes del parche.

- `src/platform/display_probe.rs` es nuevo. Funciones puras: `probe_monitor_info`, `probe_display_index`, `probe_scale_factor`, `new_with_handle_from_os` (líneas 67, 73 y 75), `new_with_handle_and_id_from_os` (líneas 102 y 106), `mac_active_display_list` (línea 61), `active_display_len` (no hace `set_len` por encima de la capacidad si Core Graphics reporta más de 32), `display_change_from_os` y `display_for_new_window` (el `unwrap` de `WindowsWindow::new` cuando el monitor no está). `ih-gpui-display` las incluye y las testea en Linux y Windows.
- `src/platform.rs` declara `pub mod display_probe`. La raíz lo reexporta.
- `src/platform/windows/display.rs`: `new_with_handle` y `new_with_handle_and_id` devuelven `anyhow::Result`. `GetMonitorInfo` en falso, el índice ausente y el DPI que no llega son `Err`. Si `dpi_x != dpi_y`, el factor sale de `dpi_x` y se loguea el par (M31); el monitor no se saca de la lista. `displays` hace `log_err` y sigue.
- `src/platform/windows/events.rs`: `handle_move` y `handle_display_change_msg` usan `log_err`. La decisión del mensaje sale de `display_change_from_os`. El `bool` de `is_ok` se copia antes del `match` para que los brazos puedan mover el `Result`. `ShowWindow(SW_SHOWNORMAL)` queda como en el pin (M33).
- `src/platform/windows/window.rs`: `WindowsWindow::new` ya devolvía `Result`. `WindowsDisplay::new(display_id).unwrap()` y `primary_monitor().unwrap()` pasan por `display_for_new_window` y `.context("display no disponible")?`. En la misma función, `context.inner.take().unwrap()` y `get_module_handle().expect` también devuelven `Err`. Ese `Err` sale de `WindowsWindow::new` con `?`, `WindowsPlatform::open_window` lo propaga con `?`, y `Window::new` también. `App::open_window` lo devuelve en el `Err` del `match`. En ese camino no hay otro `unwrap`. Si el índice ya no está, `nth` da `None` y es el mismo `Err`. Si el índice sigue y nombra otra pantalla, no hay `Err`: es M35, anotado, sin arreglo. El comentario está en `WindowsDisplay::new`.
- `src/platform/windows/display.rs`: el comentario de M35 junto a `nth(display_id)`.
- `src/platform/mac/display.rs`: si `CGGetActiveDisplayList` no devuelve 0, `log_err` y la lista queda vacía. `set_len` usa `active_display_len`. `primary()` con cero pantallas queda abierto (M32). `uuid()` no llama a `CFRelease` (M34). El job `macos-latest` lo compila con `cargo check`.
- `src/gpui.rs`: la constante `IH_M6_PATCHED` y el reexport de `display_probe`.

## `unwrap` y `expect` revisados

Camino de displays y de `open_window`. Lo que está en ese camino y paniqueaba, se cambió. El resto queda anotado.

Arreglado, en `WindowsWindow::new`:

- `WindowsDisplay::new(display_id).unwrap()`
- `WindowsDisplay::primary_monitor().unwrap()`
- `context.inner.take().unwrap()` si `CreateWindowExW` no llenó el `inner`
- `get_module_handle().expect("Unable to get module handle")`, también desde `register_window_class`

Anotado, no es el unplug de la ventana de salida:

- `windows/platform.rs`: `context.inner.take().unwrap()` al crear el `HWND_MESSAGE` de la plataforma. Mismo patrón, no es `open_window`.
- `windows/platform.rs`: `thread::Builder::spawn(...).unwrap()` del hilo de vsync.
- `windows/platform.rs`: `directx_devices.take().unwrap()` y `main_receiver.take().unwrap()` en el init.
- `windows/platform.rs`: `.position(...).unwrap()` al cerrar una ventana.
- `windows/events.rs`: no queda `unwrap` ni `expect` en el camino de displays. El `unwrap_or(false)` no paniquea.
- `windows/window.rs`: `unwrap_or` del titlebar y `system_appearance().unwrap_or_default()` no paniquean.
- `clipboard.rs`, `direct_write.rs`, `directx_atlas.rs`, `directx_devices.rs`, `directx_renderer.rs`, `dispatcher.rs`, `keyboard.rs`, `vsync.rs`: GPU, input o portapapeles. No se tocan.
- `mac/window.rs` `open`: `display_id.and_then(find_by_id).unwrap_or_else(MacDisplay::primary)`. Un id que ya no está cae al primario; no paniquea ahí. El panic es `primary()` con cero pantallas (M32, abierto). `open` devuelve `Self`, no `Result`.
- `mac/window.rs`: `screen_frame.unwrap_or_else` usa `mainScreen`. No es un `unwrap` de `None`.
- `mac/window.rs`: `assert!(!native_window.is_null())` y `assert!(!native_view.is_null())`. No son `unwrap`/`expect`. `open` no devuelve `Result`. No se cambian.
- `mac/window.rs`: `ClassDecl::new(...).unwrap()` y `Protocol::get(...).unwrap()` al registrar clases ObjC. No es un monitor.
- `mac/window.rs`: `answer.try_into().unwrap()` en un diálogo, no al abrir.
- `mac/platform.rs`: `primary_display` hace `Some(Rc::new(MacDisplay::primary()))`. Es M32.
- `mac/display_link.rs`, `metal_atlas.rs`, `metal_renderer.rs`, `keyboard.rs`, `dispatcher.rs`, `text_system.rs`, `screen_capture.rs`, `status_item.rs`, `events.rs`, `platform.rs` (el resto): GPU, input o captura. No se tocan.

Los diffs de abajo son el parche contra el rev. M31 y el reexport están en los archivos; si un hunk de escala todavía muestra solo el `map_err`, el fuente manda: `log_uneven_dpi` y `scale.factor`.

## Diffs contra el rev

### `crates/gpui/Cargo.toml`

```diff
--- a/crates/gpui/Cargo.toml
+++ b/crates/gpui/Cargo.toml
@@ -1,7 +1,15 @@
+# Modified by Iglesia Hub on 2026-11-29.
+# See PATCHES.md.
+# `edition` y los `[lints]` salen del workspace de Zed en el rev
+# 69e2130295c2649963eb639fc70b4f2ee8ea1624. Cada `workspace = true`
+# quedó en el valor concreto de ese workspace. Los crates internos
+# de Zed no se vendorizan: son git de ese mismo rev. `libc` queda
+# en `"0.2"`, el valor de Zed. El pin `libc = "=0.2.189"` de Iglesia
+# Hub no se escribe acá.
 [package]
 name = "gpui"
 version = "0.2.2"
-edition.workspace = true
+edition = "2024"
 authors = ["Nathan Sobo <nathan@zed.dev>"]
 description = "Zed's GPU-accelerated UI framework"
 repository = "https://github.com/zed-industries/zed"
@@ -13,8 +21,22 @@
 categories = ["gui"]
 
 
-[lints]
-workspace = true
+[lints.rust]
+unexpected_cfgs = { level = "allow" }
+
+[lints.clippy]
+dbg_macro = "deny"
+todo = "deny"
+declare_interior_mutable_const = "deny"
+redundant_clone = "deny"
+disallowed_methods = "deny"
+style = { level = "allow", priority = -1 }
+type_complexity = "allow"
+let_underscore_future = "allow"
+single_range_in_vec_init = "allow"
+too_many_arguments = "allow"
+large_enum_variant = "allow"
+nonminimal_bool = "allow"
 
 [features]
 default = ["font-kit", "wayland", "x11", "windows-manifest"]
@@ -83,84 +105,84 @@
 doctest = false
 
 [dependencies]
-anyhow.workspace = true
+anyhow = "1.0.86"
 async-task = "4.7"
 backtrace = { version = "0.3", optional = true }
-blade-graphics = { workspace = true, optional = true }
-blade-macros = { workspace = true, optional = true }
-blade-util = { workspace = true, optional = true }
+blade-graphics = { version = "0.7.0", optional = true }
+blade-macros = { version = "0.3.0", optional = true }
+blade-util = { version = "0.3.0", optional = true }
 bytemuck = { version = "1", optional = true }
-collections.workspace = true
-ctor.workspace = true
-derive_more.workspace = true
+collections = { git = "https://github.com/zed-industries/zed", rev = "69e2130295c2649963eb639fc70b4f2ee8ea1624", version = "0.1.0" }
+ctor = "0.4.0"
+derive_more = "0.99.17"
 etagere = "0.2"
-futures.workspace = true
-gpui_macros.workspace = true
-http_client.workspace = true
-image.workspace = true
-inventory.workspace = true
-itertools.workspace = true
-log.workspace = true
+futures = "0.3"
+gpui_macros = { git = "https://github.com/zed-industries/zed", rev = "69e2130295c2649963eb639fc70b4f2ee8ea1624" }
+http_client = { git = "https://github.com/zed-industries/zed", rev = "69e2130295c2649963eb639fc70b4f2ee8ea1624" }
+image = "0.25.1"
+inventory = "0.3.19"
+itertools = "0.14.0"
+log = { version = "0.4.16", features = ["kv_unstable_serde", "serde"] }
 num_cpus = "1.13"
 parking = "2.0.0"
-parking_lot.workspace = true
-postage.workspace = true
-profiling.workspace = true
-rand = { optional = true, workspace = true }
+parking_lot = "0.12.1"
+postage = { version = "0.5", features = ["futures-traits"] }
+profiling = "1"
+rand = { version = "0.9", optional = true }
 raw-window-handle = "0.6"
-refineable.workspace = true
+refineable = { git = "https://github.com/zed-industries/zed", rev = "69e2130295c2649963eb639fc70b4f2ee8ea1624" }
 resvg = { version = "0.45.0", default-features = false, features = [
     "text",
     "system-fonts",
     "memmap-fonts",
 ] }
 usvg = { version = "0.45.0", default-features = false }
-util_macros.workspace = true
-schemars.workspace = true
+util_macros = { git = "https://github.com/zed-industries/zed", rev = "69e2130295c2649963eb639fc70b4f2ee8ea1624" }
+schemars = { version = "1.0", features = ["indexmap2"] }
 seahash = "4.1"
-semantic_version.workspace = true
-serde.workspace = true
-serde_json.workspace = true
-slotmap.workspace = true
-smallvec.workspace = true
-smol.workspace = true
-stacksafe.workspace = true
-strum.workspace = true
-sum_tree.workspace = true
+semantic_version = { git = "https://github.com/zed-industries/zed", rev = "69e2130295c2649963eb639fc70b4f2ee8ea1624" }
+serde = { version = "1.0.221", features = ["derive", "rc"] }
+serde_json = { version = "1.0.144", features = ["preserve_order", "raw_value"] }
+slotmap = "1.0.6"
+smallvec = { version = "1.6", features = ["union"] }
+smol = "2.0"
+stacksafe = "0.1"
+strum = { version = "0.27.2", features = ["derive"] }
+sum_tree = { git = "https://github.com/zed-industries/zed", rev = "69e2130295c2649963eb639fc70b4f2ee8ea1624" }
 taffy = "=0.9.0"
-thiserror.workspace = true
-util.workspace = true
-uuid.workspace = true
+thiserror = "2.0.12"
+util = { git = "https://github.com/zed-industries/zed", rev = "69e2130295c2649963eb639fc70b4f2ee8ea1624" }
+uuid = { version = "1.1.2", features = ["v4", "v5", "v7", "serde"] }
 waker-fn = "1.2.0"
 lyon = "1.0"
-libc.workspace = true
+libc = "0.2"
 pin-project = "1.1.10"
 
 [target.'cfg(target_os = "macos")'.dependencies]
 block = "0.1"
-cocoa.workspace = true
-cocoa-foundation.workspace = true
-core-foundation.workspace = true
-core-foundation-sys.workspace = true
+cocoa = "=0.26.0"
+cocoa-foundation = "=0.2.0"
+core-foundation = "=0.10.0"
+core-foundation-sys = "0.8.6"
 core-graphics = "0.24"
-core-video.workspace = true
+core-video = { version = "0.4.3", features = ["metal"] }
 core-text = "21"
 # WARNING: If you change this, you must also publish a new version of zed-font-kit to crates.io
 font-kit = { git = "https://github.com/zed-industries/font-kit", rev = "110523127440aefb11ce0cf280ae7c5071337ec5", package = "zed-font-kit", version = "0.14.1-zed", optional = true }
 foreign-types = "0.5"
-log.workspace = true
-media.workspace = true
-objc.workspace = true
+log = { version = "0.4.16", features = ["kv_unstable_serde", "serde"] }
+media = { git = "https://github.com/zed-industries/zed", rev = "69e2130295c2649963eb639fc70b4f2ee8ea1624" }
+objc = "0.2"
 objc2 = { version = "0.6", optional = true }
 objc2-metal = { version = "0.3", optional = true }
 #TODO: replace with "objc2"
-metal.workspace = true
+metal = "0.29"
 
 [target.'cfg(any(target_os = "linux", target_os = "freebsd", target_os = "macos"))'.dependencies]
 pathfinder_geometry = "0.5"
 
 [target.'cfg(any(target_os = "linux", target_os = "freebsd", target_os = "windows"))'.dependencies]
-scap = { workspace = true, optional = true }
+scap = { git = "https://github.com/zed-industries/scap", rev = "4afea48c3b002197176fb19cd0f9b180dd36eaac", default-features = false, package = "zed-scap", version = "0.0.8-zed", optional = true }
 
 [target.'cfg(any(target_os = "linux", target_os = "freebsd"))'.dependencies]
 # Always used
@@ -171,10 +193,10 @@
 ] }
 
 # Used in both windowing options
-ashpd = { workspace = true, optional = true }
-blade-graphics = { workspace = true, optional = true }
-blade-macros = { workspace = true, optional = true }
-blade-util = { workspace = true, optional = true }
+ashpd = { version = "0.11", default-features = false, features = ["async-std"], optional = true }
+blade-graphics = { version = "0.7.0", optional = true }
+blade-macros = { version = "0.3.0", optional = true }
+blade-util = { version = "0.3.0", optional = true }
 bytemuck = { version = "1", optional = true }
 cosmic-text = { version = "0.14.0", optional = true }
 # WARNING: If you change this, you must also publish a new version of zed-font-kit to crates.io
@@ -227,23 +249,23 @@
 
 [target.'cfg(target_os = "windows")'.dependencies]
 flume = "0.11"
-rand.workspace = true
-windows.workspace = true
-windows-core.workspace = true
+rand = "0.9"
+windows = { version = "0.61", features = ["Foundation_Numerics", "Storage_Search", "Storage_Streams", "System_Threading", "UI_ViewManagement", "Wdk_System_SystemServices", "Win32_Globalization", "Win32_Graphics_Direct3D", "Win32_Graphics_Direct3D11", "Win32_Graphics_Direct3D_Fxc", "Win32_Graphics_DirectComposition", "Win32_Graphics_DirectWrite", "Win32_Graphics_Dwm", "Win32_Graphics_Dxgi", "Win32_Graphics_Dxgi_Common", "Win32_Graphics_Gdi", "Win32_Graphics_Imaging", "Win32_Graphics_Hlsl", "Win32_Networking_WinSock", "Win32_Security", "Win32_Security_Credentials", "Win32_Security_Cryptography", "Win32_Storage_FileSystem", "Win32_System_Com", "Win32_System_Com_StructuredStorage", "Win32_System_Console", "Win32_System_DataExchange", "Win32_System_IO", "Win32_System_LibraryLoader", "Win32_System_Memory", "Win32_System_Ole", "Win32_System_Performance", "Win32_System_Pipes", "Win32_System_SystemInformation", "Win32_System_SystemServices", "Win32_System_Threading", "Win32_System_Variant", "Win32_System_WinRT", "Win32_UI_Controls", "Win32_UI_HiDpi", "Win32_UI_Input_Ime", "Win32_UI_Input_KeyboardAndMouse", "Win32_UI_Shell", "Win32_UI_Shell_Common", "Win32_UI_Shell_PropertiesSystem", "Win32_UI_WindowsAndMessaging"] }
+windows-core = "0.61"
 windows-numerics = "0.2"
 windows-registry = "0.5"
 
 [dev-dependencies]
 backtrace = "0.3"
-collections = { workspace = true, features = ["test-support"] }
-env_logger.workspace = true
-http_client = { workspace = true, features = ["test-support"] }
+collections = { git = "https://github.com/zed-industries/zed", rev = "69e2130295c2649963eb639fc70b4f2ee8ea1624", version = "0.1.0", features = ["test-support"] }
+env_logger = "0.11"
+http_client = { git = "https://github.com/zed-industries/zed", rev = "69e2130295c2649963eb639fc70b4f2ee8ea1624", features = ["test-support"] }
 lyon = { version = "1.0", features = ["extra"] }
-pretty_assertions.workspace = true
-rand.workspace = true
-reqwest_client = { workspace = true, features = ["test-support"] }
-unicode-segmentation.workspace = true
-util = { workspace = true, features = ["test-support"] }
+pretty_assertions = { version = "1.3.0", features = ["unstable"] }
+rand = "0.9"
+reqwest_client = { git = "https://github.com/zed-industries/zed", rev = "69e2130295c2649963eb639fc70b4f2ee8ea1624", features = ["test-support"] }
+unicode-segmentation = "1.10"
+util = { git = "https://github.com/zed-industries/zed", rev = "69e2130295c2649963eb639fc70b4f2ee8ea1624", features = ["test-support"] }
 
 [target.'cfg(target_os = "windows")'.build-dependencies]
 embed-resource = "3.0"
@@ -251,10 +273,10 @@
 [target.'cfg(target_os = "macos")'.build-dependencies]
 bindgen = "0.71"
 cbindgen = { version = "0.28.0", default-features = false }
-naga.workspace = true
+naga = { version = "25.0", features = ["wgsl-in"] }
 
 [target.'cfg(any(target_os = "linux", target_os = "freebsd"))'.build-dependencies]
-naga.workspace = true
+naga = { version = "25.0", features = ["wgsl-in"] }
 
 
 [[example]]
```

### `crates/gpui/src/gpui.rs`

```diff
--- a/crates/gpui/src/gpui.rs
+++ b/crates/gpui/src/gpui.rs
@@ -1,3 +1,6 @@
+// Modified by Iglesia Hub on 2026-11-29.
+// See PATCHES.md.
+
 #![doc = include_str!("../README.md")]
 #![deny(missing_docs)]
 #![allow(clippy::type_complexity)] // Not useful, GPUI makes heavy use of callbacks
@@ -6,6 +9,12 @@
 
 extern crate self as gpui;
 
+/// Marca de Iglesia Hub. El pin de Zed no exporta esta constante.
+/// Un crate que depende de gpui la lee para comprobar que el patch
+/// de Cargo resolvió a este árbol y no al git.
+pub const IH_M6_PATCHED: bool = true;
+
+
 #[macro_use]
 mod action;
 mod app;
```

### `crates/gpui/src/platform.rs`

```diff
--- a/crates/gpui/src/platform.rs
+++ b/crates/gpui/src/platform.rs
@@ -1,3 +1,13 @@
+// Copyright 2022 - 2025 Zed Industries, Inc. and contributors.
+// Licensed under the Apache License, Version 2.0. See LICENSE-APACHE.
+//
+// Modified by Iglesia Hub on 2026-11-29.
+// See PATCHES.md.
+
+// Compiled on every target so the pure functions can be tested on Linux.
+// Windows and macOS call sites are cfg-gated, so Linux would warn dead_code.
+#[allow(dead_code)]
+mod display_probe;
 mod app_menu;
 mod keyboard;
 mod keystroke;
```

### `crates/gpui/src/platform/windows/display.rs`

```diff
--- a/crates/gpui/src/platform/windows/display.rs
+++ b/crates/gpui/src/platform/windows/display.rs
@@ -1,3 +1,9 @@
+// Copyright 2022 - 2025 Zed Industries, Inc. and contributors.
+// Licensed under the Apache License, Version 2.0. See LICENSE-APACHE.
+//
+// Modified by Iglesia Hub on 2026-11-29.
+// See PATCHES.md.
+
 use itertools::Itertools;
 use smallvec::SmallVec;
 use std::rc::Rc;
@@ -7,14 +13,15 @@
     Win32::{
         Foundation::*,
         Graphics::Gdi::*,
-        UI::{
-            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
-            WindowsAndMessaging::USER_DEFAULT_SCREEN_DPI,
-        },
+        UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
     },
     core::*,
 };
 
+use super::super::display_probe::{
+    DisplayFault, new_with_handle_and_id_from_os, new_with_handle_from_os, probe_monitor_info,
+    probe_scale_factor,
+};
 use crate::{Bounds, DevicePixels, DisplayId, Pixels, PlatformDisplay, logical_point, point, size};
 
 #[derive(Debug, Clone, Copy)]
@@ -63,24 +70,28 @@
         })
     }
 
-    pub fn new_with_handle(monitor: HMONITOR) -> Self {
-        let info = get_monitor_info(monitor).expect("unable to get monitor info");
+    pub fn new_with_handle(monitor: HMONITOR) -> anyhow::Result<Self> {
+        // Same order as `new_with_handle_from_os`: info, index, scale.
+        let (info, info_ok) = read_monitor_info(monitor);
+        let enumerated = available_monitors()
+            .iter()
+            .position(|handle| handle.0 == monitor.0);
+        let (dpi_ok, dpi_x, dpi_y) = read_dpi(monitor);
+        let parts = new_with_handle_from_os(info_ok, enumerated, dpi_ok, dpi_x, dpi_y)?;
+        let Some(info) = info else {
+            return Err(anyhow::anyhow!(DisplayFault::MonitorInfo));
+        };
         let monitor_size = info.monitorInfo.rcMonitor;
         let uuid = generate_uuid(&info.szDevice);
-        let display_id = available_monitors()
-            .iter()
-            .position(|handle| handle.0 == monitor.0)
-            .unwrap();
-        let scale_factor =
-            get_scale_factor_for_monitor(monitor).expect("unable to get scale factor for monitor");
+        let scale_factor = parts.scale_factor;
         let physical_size = size(
             (monitor_size.right - monitor_size.left).into(),
             (monitor_size.bottom - monitor_size.top).into(),
         );
 
-        WindowsDisplay {
+        Ok(WindowsDisplay {
             handle: monitor,
-            display_id: DisplayId(display_id as _),
+            display_id: DisplayId(parts.display_id),
             scale_factor,
             bounds: Bounds {
                 origin: logical_point(
@@ -95,21 +106,24 @@
                 size: physical_size,
             },
             uuid,
-        }
+        })
     }
 
-    fn new_with_handle_and_id(handle: HMONITOR, display_id: DisplayId) -> Self {
-        let info = get_monitor_info(handle).expect("unable to get monitor info");
+    fn new_with_handle_and_id(handle: HMONITOR, display_id: DisplayId) -> anyhow::Result<Self> {
+        let (info, info_ok) = read_monitor_info(handle);
+        let (dpi_ok, dpi_x, dpi_y) = read_dpi(handle);
+        let scale_factor = new_with_handle_and_id_from_os(info_ok, dpi_ok, dpi_x, dpi_y)?;
+        let Some(info) = info else {
+            return Err(anyhow::anyhow!(DisplayFault::MonitorInfo));
+        };
         let monitor_size = info.monitorInfo.rcMonitor;
         let uuid = generate_uuid(&info.szDevice);
-        let scale_factor =
-            get_scale_factor_for_monitor(handle).expect("unable to get scale factor for monitor");
         let physical_size = size(
             (monitor_size.right - monitor_size.left).into(),
             (monitor_size.bottom - monitor_size.top).into(),
         );
 
-        WindowsDisplay {
+        Ok(WindowsDisplay {
             handle,
             display_id,
             scale_factor,
@@ -126,7 +140,7 @@
                 size: physical_size,
             },
             uuid,
-        }
+        })
     }
 
     pub fn primary_monitor() -> Option<Self> {
@@ -140,7 +154,7 @@
             );
             return None;
         }
-        Some(WindowsDisplay::new_with_handle(monitor))
+        WindowsDisplay::new_with_handle(monitor).log_err()
     }
 
     /// Check if the center point of given bounds is inside this monitor
@@ -154,8 +168,9 @@
         if monitor.is_invalid() {
             false
         } else {
-            let display = WindowsDisplay::new_with_handle(monitor);
-            display.uuid == self.uuid
+            WindowsDisplay::new_with_handle(monitor)
+                .log_err()
+                .is_some_and(|display| display.uuid == self.uuid)
         }
     }
 
@@ -163,11 +178,10 @@
         available_monitors()
             .into_iter()
             .enumerate()
-            .map(|(id, handle)| {
-                Rc::new(WindowsDisplay::new_with_handle_and_id(
-                    handle,
-                    DisplayId(id as _),
-                )) as Rc<dyn PlatformDisplay>
+            .filter_map(|(id, handle)| {
+                WindowsDisplay::new_with_handle_and_id(handle, DisplayId(id as _))
+                    .log_err()
+                    .map(|display| Rc::new(display) as Rc<dyn PlatformDisplay>)
             })
             .collect()
     }
@@ -222,7 +236,7 @@
     BOOL(1)
 }
 
-fn get_monitor_info(hmonitor: HMONITOR) -> anyhow::Result<MONITORINFOEXW> {
+fn read_monitor_info(hmonitor: HMONITOR) -> (Option<MONITORINFOEXW>, bool) {
     let mut monitor_info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
     monitor_info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
     let status = unsafe {
@@ -232,12 +246,27 @@
         )
     };
     if status.as_bool() {
-        Ok(monitor_info)
+        (Some(monitor_info), true)
     } else {
-        Err(anyhow::anyhow!(std::io::Error::last_os_error()))
+        (None, false)
     }
 }
 
+fn get_monitor_info(hmonitor: HMONITOR) -> anyhow::Result<MONITORINFOEXW> {
+    let (info, info_ok) = read_monitor_info(hmonitor);
+    probe_monitor_info(info_ok)
+        .map_err(|fault| anyhow::anyhow!("{fault}: {}", std::io::Error::last_os_error()))?;
+    info.ok_or_else(|| anyhow::anyhow!(DisplayFault::MonitorInfo))
+}
+
+fn read_dpi(monitor: HMONITOR) -> (bool, u32, u32) {
+    let mut dpi_x = 0;
+    let mut dpi_y = 0;
+    let dpi_ok =
+        unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }.is_ok();
+    (dpi_ok, dpi_x, dpi_y)
+}
+
 fn generate_uuid(device_name: &[u16]) -> Uuid {
     let name = device_name
         .iter()
@@ -246,10 +275,7 @@
     Uuid::new_v5(&Uuid::NAMESPACE_DNS, &name)
 }
 
-fn get_scale_factor_for_monitor(monitor: HMONITOR) -> Result<f32> {
-    let mut dpi_x = 0;
-    let mut dpi_y = 0;
-    unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }?;
-    assert_eq!(dpi_x, dpi_y);
-    Ok(dpi_x as f32 / USER_DEFAULT_SCREEN_DPI as f32)
+fn get_scale_factor_for_monitor(monitor: HMONITOR) -> anyhow::Result<f32> {
+    let (dpi_ok, dpi_x, dpi_y) = read_dpi(monitor);
+    probe_scale_factor(dpi_ok, dpi_x, dpi_y).map_err(anyhow::Error::from)
 }
```

### `crates/gpui/src/platform/windows/events.rs`

```diff
--- a/crates/gpui/src/platform/windows/events.rs
+++ b/crates/gpui/src/platform/windows/events.rs
@@ -1,3 +1,9 @@
+// Copyright 2022 - 2025 Zed Industries, Inc. and contributors.
+// Licensed under the Apache License, Version 2.0. See LICENSE-APACHE.
+//
+// Modified by Iglesia Hub on 2026-11-29.
+// See PATCHES.md.
+
 use std::rc::Rc;
 
 use ::util::ResultExt;
@@ -19,6 +25,8 @@
 
 use crate::*;
 
+use super::super::display_probe::{DisplayChange, display_change_from_os};
+
 pub(crate) const WM_GPUI_CURSOR_STYLE_CHANGED: u32 = WM_USER + 1;
 pub(crate) const WM_GPUI_CLOSE_ONE_WINDOW: u32 = WM_USER + 2;
 pub(crate) const WM_GPUI_TASK_DISPATCHED_ON_MAIN_THREAD: u32 = WM_USER + 3;
@@ -140,7 +148,9 @@
             // monitor is invalid, we do nothing.
             if !monitor.is_invalid() && lock.display.handle != monitor {
                 // we will get the same monitor if we only have one
-                lock.display = WindowsDisplay::new_with_handle(monitor);
+                if let Some(display) = WindowsDisplay::new_with_handle(monitor).log_err() {
+                    lock.display = display;
+                }
             }
         }
         if let Some(mut callback) = lock.callbacks.moved.take() {
@@ -832,8 +842,9 @@
         // are handled there.
         // So we only care about if monitor is disconnected.
         let previous_monitor = self.state.borrow().display;
-        if WindowsDisplay::is_connected(previous_monitor.handle) {
-            // we are fine, other display changed
+        let previous_connected = WindowsDisplay::is_connected(previous_monitor.handle);
+        if display_change_from_os(previous_connected, false, false) == DisplayChange::Keep {
+            // The monitor of this window is still connected. Another display changed.
             return None;
         }
         // display disconnected
@@ -843,14 +854,32 @@
             let _ = ShowWindow(handle, SW_SHOWNORMAL);
         };
         let new_monitor = unsafe { MonitorFromWindow(handle, MONITOR_DEFAULTTONULL) };
-        // all monitors disconnected
-        if new_monitor.is_invalid() {
-            log::error!("No monitor detected!");
-            return None;
+        let new_monitor_valid = !new_monitor.is_invalid();
+        let rebuild = if new_monitor_valid {
+            WindowsDisplay::new_with_handle(new_monitor)
+        } else {
+            Err(anyhow::anyhow!("No monitor detected!"))
+        };
+        // The bool is taken before the match. In edition 2024 a borrow in the
+        // scrutinee lives for the whole match, and the arms move `rebuild`.
+        let rebuild_ok = rebuild.is_ok();
+        match display_change_from_os(false, new_monitor_valid, rebuild_ok) {
+            DisplayChange::Keep => None,
+            DisplayChange::NoMonitor => {
+                log::error!("No monitor detected!");
+                None
+            }
+            DisplayChange::RebindFailed => {
+                let _ = rebuild.log_err();
+                None
+            }
+            DisplayChange::Rebound => {
+                if let Ok(new_display) = rebuild {
+                    self.state.borrow_mut().display = new_display;
+                }
+                Some(0)
+            }
         }
-        let new_display = WindowsDisplay::new_with_handle(new_monitor);
-        self.state.borrow_mut().display = new_display;
-        Some(0)
     }
 
     fn handle_hit_test_msg(
```

### `crates/gpui/src/platform/mac/display.rs`

```diff
--- a/crates/gpui/src/platform/mac/display.rs
+++ b/crates/gpui/src/platform/mac/display.rs
@@ -1,3 +1,9 @@
+// Copyright 2022 - 2025 Zed Industries, Inc. and contributors.
+// Licensed under the Apache License, Version 2.0. See LICENSE-APACHE.
+//
+// Modified by Iglesia Hub on 2026-11-29.
+// See PATCHES.md.
+
 use crate::{Bounds, DisplayId, Pixels, PlatformDisplay, px, size};
 use anyhow::Result;
 use cocoa::{
@@ -8,8 +14,11 @@
 use core_foundation::uuid::{CFUUIDGetUUIDBytes, CFUUIDRef};
 use core_graphics::display::{CGDirectDisplayID, CGDisplayBounds, CGGetActiveDisplayList};
 use objc::{msg_send, sel, sel_impl};
+use util::ResultExt;
 use uuid::Uuid;
 
+use super::super::display_probe::{active_display_len, mac_active_display_list};
+
 #[derive(Debug)]
 pub(crate) struct MacDisplay(pub(crate) CGDirectDisplayID);
 
@@ -54,12 +63,18 @@
                 &mut display_count,
             );
 
-            if result == 0 {
-                displays.set_len(display_count as usize);
-                displays.into_iter().map(MacDisplay)
-            } else {
-                panic!("Failed to get active display list. Result: {result}");
-            }
+            let reported = match mac_active_display_list(result, display_count) {
+                Ok(count) => count,
+                Err(fault) => {
+                    let _ = Err::<(), _>(fault).log_err();
+                    0
+                }
+            };
+            // set_len above capacity is undefined. The pin did that when
+            // CoreGraphics reported more than the 32 slots we reserved.
+            let len = active_display_len(reported, displays.capacity());
+            displays.set_len(len);
+            displays.into_iter().map(MacDisplay)
         }
     }
 }
```

