# Parches de Iglesia Hub sobre GPUI `69e2130295c2649963eb639fc70b4f2ee8ea1624`

Rev de upstream: `69e2130295c2649963eb639fc70b4f2ee8ea1624` (tag liviano `gpui-v0.2.2`). No se movió.

Licencia del crate: Apache-2.0. `crates/gpui/LICENSE-APACHE` en ese rev es un symlink a `../../LICENSE-APACHE` (Copyright 2022–2025 Zed Industries, Inc.). Acá el texto está copiado en `third_party/gpui/LICENSE-APACHE`. Un symlink relativo desde esta carpeta caería en el `LICENSE` GPL-3.0 de Iglesia Hub. En el fork de Zed hay que dejar el symlink, o reemplazarlo por este mismo texto. No se reescribe el aviso de copyright de Zed.

Cada archivo de este árbol que cambia código de Zed lleva en la cabecera la fecha 2026-11-29 y esta referencia, como pide la Apache-2.0 §4(b).

## Por qué no está el crate entero

`gpui` no compila solo. Su `Cargo.toml` hereda `edition`, lints y dependencias del workspace de Zed. En ese rev el workspace declara 197 crates por `path`. Los que `gpui` nombra con `workspace = true` y son de ese árbol, no de crates.io, incluyen `collections`, `gpui_macros`, `http_client`, `refineable`, `semantic_version`, `sum_tree`, `util`, `util_macros`, `media` (macOS) y `reqwest_client` (dev). Esos a su vez heredan el workspace. Vendorear el cierre y reescribir cada `Cargo.toml` arrastra el workspace. No se hizo.

El fork `https://github.com/jhosepqr/zed` existe (creado en esta corrida, padre `zed-industries/zed`). La rama `ih-m6` sobre el rev pin no se pudo pushear desde este entorno: la credencial de git del agente tiene `push: false` en ese repo, y la API disponible para crear ramas solo resuelve `refs/heads/<nombre>`, no un SHA. Queda para Antony, que es el dueño de la cuenta:

```bash
git clone https://github.com/jhosepqr/zed
cd zed
git checkout -b ih-m6 69e2130295c2649963eb639fc70b4f2ee8ea1624
# desde el checkout de Iglesia Hub:
cp third_party/gpui/src/platform.rs crates/gpui/src/platform.rs
cp third_party/gpui/src/platform/display_probe.rs crates/gpui/src/platform/display_probe.rs
cp third_party/gpui/src/platform/windows/display.rs crates/gpui/src/platform/windows/display.rs
cp third_party/gpui/src/platform/windows/events.rs crates/gpui/src/platform/windows/events.rs
cp third_party/gpui/src/platform/mac/display.rs crates/gpui/src/platform/mac/display.rs
cp third_party/gpui/PATCHES.md crates/gpui/PATCHES.md
git add crates/gpui
git commit -m "gpui: M6, displays sin panic"
git push -u origin ih-m6
```

No hace falta otro fork. No se reemplaza `crates/gpui/LICENSE-APACHE` si sigue siendo el symlink al Apache-2.0 de Zed.

`libc` en el `Cargo.toml` de Zed, en este rev, es `libc = "0.2"`, no `=0.2.189`. Este parche no lo toca. En Iglesia Hub los pins `libc = "=0.2.189"` y `mio = "=1.2.4"` entran con el #8 y este PR no los declara ni los mueve. El lock de este PR no cambia la versión de `libc` ni agrega `mio`.

## Cómo se engancha después del rebase

`gpui` todavía no está en el workspace de `rust-migration`. El bloque comentado del `Cargo.toml` raíz es el `[patch]`. Cuando el #8 y el #10 estén debajo, `crates/ih-ui` depende de `https://github.com/zed-industries/zed` en este rev. Ahí se descomenta, con el rev del commit de `ih-m6` (no el pin pelado: el pin no tiene el parche):

```toml
[patch."https://github.com/zed-industries/zed"]
gpui = { git = "https://github.com/jhosepqr/zed", rev = "<commit de ih-m6>" }
```

`deny.toml` en el #8 ya permite el git de `zed-industries/zed` con este rev. Hay que sumar la URL del fork, con el rev de `ih-m6`, al `allow-git`. `required-git-spec = "rev"` sigue igual. Este PR no abre ese `allow-git`: en la base está vacío y `gpui` no está en el grafo.

## Archivo nuevo

`src/platform/display_probe.rs` no existe en el pin. Lo compila `mod display_probe` en `platform.rs` (en todos los targets; en Linux el módulo lleva `#[allow(dead_code)]` porque windows y mac están detrás de `cfg`). `ih-gpui-display` lo incluye y lo testea, así que `cargo test --workspace` corre las mismas funciones en `ubuntu-latest` y `windows-latest` sin compilar GPUI.

Funciones:

- `probe_monitor_info` — `BOOL` de `GetMonitorInfo`
- `probe_display_index` — índice de `EnumDisplayMonitors`, o `None`
- `probe_scale_factor` — par `dpi_x`/`dpi_y`, o el fallo de `GetDpiForMonitor`
- `new_with_handle_from_os` — líneas 67, 73 y 75
- `new_with_handle_and_id_from_os` — líneas 102 y 106
- `mac_active_display_list` — código de `CGGetActiveDisplayList`
- `active_display_len` — no hace `set_len` por encima de la capacidad
- `display_change_from_os` — decisión de `handle_display_change_msg`

## Diffs contra el rev

Los paths son los del árbol de Zed. El texto nuevo es el de este directorio, con el mismo path relativo bajo `src/`.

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

