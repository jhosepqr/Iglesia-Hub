// Copyright 2022 - 2025 Zed Industries, Inc. and contributors.
// Copyright 2026 Iglesia Hub.
// Licensed under the Apache License, Version 2.0. See LICENSE-APACHE.
//
// Added by Iglesia Hub on 2026-11-29.
// See PATCHES.md.

// Decisiones del camino de displays. Reciben el resultado de la llamada al
// sistema y no lo llaman. Un `Err` se loguea en el call site con
// `ResultExt::log_err` y el proceso sigue.

/// 96. Es `USER_DEFAULT_SCREEN_DPI` de Win32.
pub const USER_DEFAULT_SCREEN_DPI: u32 = 96;

/// Fallo del camino de displays. El call site lo loguea y sigue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayFault {
    /// `GetMonitorInfo` devolvió FALSE.
    MonitorInfo,
    /// El `HMONITOR` no está en `EnumDisplayMonitors`.
    MonitorNotEnumerated,
    /// `GetDpiForMonitor` falló.
    ScaleFactorUnavailable,
    /// `CGGetActiveDisplayList` no devolvió 0.
    ActiveDisplayList {
        /// Código que devolvió la llamada.
        code: i32,
    },
}

impl std::fmt::Display for DisplayFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DisplayFault::MonitorInfo => f.write_str("unable to get monitor info"),
            DisplayFault::MonitorNotEnumerated => {
                f.write_str("monitor disconnected before it could be enumerated")
            }
            DisplayFault::ScaleFactorUnavailable => {
                f.write_str("unable to get scale factor for monitor")
            }
            DisplayFault::ActiveDisplayList { code } => {
                write!(f, "Failed to get active display list. Result: {code}")
            }
        }
    }
}

impl std::error::Error for DisplayFault {}

/// Decisión de `handle_display_change_msg`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayChange {
    /// El monitor de la ventana sigue conectado.
    Keep,
    /// `MonitorFromWindow` no devolvió un monitor.
    NoMonitor,
    /// Había un monitor nuevo y `new_with_handle` falló.
    RebindFailed,
    /// Había un monitor nuevo y se pudo armar.
    Rebound,
}

/// Factor de escala. Si el DPI no es cuadrado, `factor` sale de `dpi_x`
/// y `non_square` trae el par para que el call site lo loguee. El monitor
/// sigue en la lista (M31).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScaleFactor {
    /// `dpi_x / 96`.
    pub factor: f32,
    /// `Some((dpi_x, dpi_y))` cuando no son iguales.
    pub non_square: Option<(u32, u32)>,
}

/// Partes para armar un `WindowsDisplay`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayParts {
    /// Índice en la enumeración.
    pub display_id: u32,
    /// `dpi_x / 96`.
    pub scale_factor: f32,
    /// `Some((dpi_x, dpi_y))` cuando no son iguales.
    pub non_square: Option<(u32, u32)>,
}

/// `BOOL` de `GetMonitorInfo`. `false` es el unplug.
pub fn probe_monitor_info(get_monitor_info_ok: bool) -> Result<(), DisplayFault> {
    if get_monitor_info_ok {
        Ok(())
    } else {
        Err(DisplayFault::MonitorInfo)
    }
}

/// Índice en la enumeración. `None` es el `unwrap` de un monitor que ya no está.
pub fn probe_display_index(position: Option<usize>) -> Result<u32, DisplayFault> {
    let Some(position) = position else {
        return Err(DisplayFault::MonitorNotEnumerated);
    };
    u32::try_from(position).map_err(|_| DisplayFault::MonitorNotEnumerated)
}

/// Par `dpi_x` / `dpi_y` de `GetDpiForMonitor`.
///
/// `dpi_call_ok == false` es el fallo de la llamada. Con la llamada bien y
/// los dos valores distintos, el pin paniqueaba en el `assert_eq!`. Acá el
/// factor sale de `dpi_x` y el par queda en `non_square` para el log (M31).
pub fn probe_scale_factor(
    dpi_call_ok: bool,
    dpi_x: u32,
    dpi_y: u32,
) -> Result<ScaleFactor, DisplayFault> {
    if !dpi_call_ok {
        return Err(DisplayFault::ScaleFactorUnavailable);
    }
    let non_square = (dpi_x != dpi_y).then_some((dpi_x, dpi_y));
    Ok(ScaleFactor {
        factor: dpi_x as f32 / USER_DEFAULT_SCREEN_DPI as f32,
        non_square,
    })
}

/// `WindowsDisplay::new_with_handle`: info, índice, escala. El primero que falla corta.
pub fn new_with_handle_from_os(
    get_monitor_info_ok: bool,
    enumerated_index: Option<usize>,
    dpi_call_ok: bool,
    dpi_x: u32,
    dpi_y: u32,
) -> Result<DisplayParts, DisplayFault> {
    probe_monitor_info(get_monitor_info_ok)?;
    let display_id = probe_display_index(enumerated_index)?;
    let scale = probe_scale_factor(dpi_call_ok, dpi_x, dpi_y)?;
    Ok(DisplayParts {
        display_id,
        scale_factor: scale.factor,
        non_square: scale.non_square,
    })
}

/// `WindowsDisplay::new_with_handle_and_id`, el camino de `App::displays()`.
/// El id ya viene de la enumeración. Devuelve el factor de escala.
pub fn new_with_handle_and_id_from_os(
    get_monitor_info_ok: bool,
    dpi_call_ok: bool,
    dpi_x: u32,
    dpi_y: u32,
) -> Result<ScaleFactor, DisplayFault> {
    probe_monitor_info(get_monitor_info_ok)?;
    probe_scale_factor(dpi_call_ok, dpi_x, dpi_y)
}

/// Código de `CGGetActiveDisplayList`. 0 es éxito y devuelve el conteo informado.
pub fn mac_active_display_list(cg_result: i32, reported_count: u32) -> Result<u32, DisplayFault> {
    if cg_result == 0 {
        Ok(reported_count)
    } else {
        Err(DisplayFault::ActiveDisplayList { code: cg_result })
    }
}

/// Largo que se puede pasar a `Vec::set_len` sin pasar la capacidad.
pub fn active_display_len(reported_count: u32, capacity: usize) -> usize {
    match usize::try_from(reported_count) {
        Ok(reported) => reported.min(capacity),
        Err(_) => capacity,
    }
}

/// Monitor para `WindowsWindow::new`. `None` es un id que ya no está, o un
/// primario que no se pudo armar. El call site lo pasa a `Err` con
/// `context`: abrir la ventana no hace `unwrap`.
pub fn display_for_new_window<T>(found: Option<T>) -> Result<T, DisplayFault> {
    found.ok_or(DisplayFault::MonitorNotEnumerated)
}

/// Qué hace `handle_display_change_msg` con el resultado del sistema.
///
/// Si el monitor anterior sigue, no mira el resto: es el retorno temprano
/// de `windows/events.rs`.
pub fn display_change_from_os(
    previous_still_connected: bool,
    new_monitor_valid: bool,
    rebuild_ok: bool,
) -> DisplayChange {
    if previous_still_connected {
        return DisplayChange::Keep;
    }
    if !new_monitor_valid {
        return DisplayChange::NoMonitor;
    }
    if rebuild_ok {
        DisplayChange::Rebound
    } else {
        DisplayChange::RebindFailed
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DisplayChange, DisplayFault, DisplayParts, ScaleFactor, active_display_len,
        display_change_from_os, display_for_new_window, mac_active_display_list,
        new_with_handle_and_id_from_os, new_with_handle_from_os, probe_display_index,
        probe_scale_factor,
    };

    fn survives<T>(body: impl FnOnce() -> T + std::panic::UnwindSafe) -> T {
        match std::panic::catch_unwind(body) {
            Ok(value) => value,
            Err(_) => panic!("el unplug paniqueó el hilo de UI"),
        }
    }

    /// Línea 67 del pin, `GetMonitorInfo` en falso. La misma función cubre el
    /// `unwrap` de la 73 y el `expect` de la 75.
    #[test]
    fn new_with_handle_sobrevive_si_get_monitor_info_falla() {
        let unplug = survives(|| new_with_handle_from_os(false, Some(0), true, 96, 96));
        assert_eq!(unplug, Err(DisplayFault::MonitorInfo));

        let missing = survives(|| new_with_handle_from_os(true, None, true, 96, 96));
        assert_eq!(missing, Err(DisplayFault::MonitorNotEnumerated));

        let no_dpi = survives(|| new_with_handle_from_os(true, Some(1), false, 0, 0));
        assert_eq!(no_dpi, Err(DisplayFault::ScaleFactorUnavailable));

        let again = survives(|| new_with_handle_from_os(true, Some(1), true, 96, 96));
        assert_eq!(
            again,
            Ok(DisplayParts {
                display_id: 1,
                scale_factor: 1.0,
                non_square: None,
            })
        );
    }

    #[test]
    fn indice_fuera_de_u32_no_paniquea() {
        let too_big = u64::from(u32::MAX) + 1;
        let Ok(index) = usize::try_from(too_big) else {
            return;
        };
        let result = survives(|| probe_display_index(Some(index)));
        assert_eq!(result, Err(DisplayFault::MonitorNotEnumerated));
    }

    /// Línea 253 del pin, `assert_eq!(dpi_x, dpi_y)`. M31: el monitor queda,
    /// el factor sale de `dpi_x` y el par viaja para el log.
    #[test]
    fn scale_factor_sobrevive_si_el_dpi_no_es_cuadrado() {
        let uneven = survives(|| probe_scale_factor(true, 144, 120));
        assert_eq!(
            uneven,
            Ok(ScaleFactor {
                factor: 1.5,
                non_square: Some((144, 120)),
            })
        );

        let through_handle = survives(|| new_with_handle_from_os(true, Some(0), true, 144, 120));
        assert_eq!(
            through_handle,
            Ok(DisplayParts {
                display_id: 0,
                scale_factor: 1.5,
                non_square: Some((144, 120)),
            })
        );

        let square = survives(|| probe_scale_factor(true, 144, 144));
        assert_eq!(
            square,
            Ok(ScaleFactor {
                factor: 1.5,
                non_square: None,
            })
        );
        let fallback = survives(|| probe_scale_factor(false, 144, 120));
        assert_eq!(fallback, Err(DisplayFault::ScaleFactorUnavailable));
    }

    /// Línea 61 de `mac/display.rs`. La función corre en Linux y en Windows.
    /// El archivo lo compila el job `macos-latest`.
    #[test]
    fn mac_all_sobrevive_si_cg_get_active_display_list_falla() {
        let failed = survives(|| mac_active_display_list(1001, 4));
        assert_eq!(failed, Err(DisplayFault::ActiveDisplayList { code: 1001 }));

        let ok = survives(|| mac_active_display_list(0, 2));
        assert_eq!(ok, Ok(2));
        assert_eq!(active_display_len(2, 32), 2);
        assert_eq!(active_display_len(100, 32), 32);
        assert_eq!(active_display_len(0, 32), 0);
    }

    /// Línea 102, el `expect` de `GetMonitorInfo` en `new_with_handle_and_id`.
    #[test]
    fn displays_sobrevive_si_get_monitor_info_falla() {
        let unplug = survives(|| new_with_handle_and_id_from_os(false, true, 96, 96));
        assert_eq!(unplug, Err(DisplayFault::MonitorInfo));

        let again = survives(|| new_with_handle_and_id_from_os(true, true, 96, 96));
        assert_eq!(
            again,
            Ok(ScaleFactor {
                factor: 1.0,
                non_square: None,
            })
        );
    }

    /// Línea 106, el `expect` del factor de escala. La info del monitor sí llegó.
    #[test]
    fn displays_sobrevive_si_el_scale_factor_falla() {
        let no_dpi = survives(|| new_with_handle_and_id_from_os(true, false, 0, 0));
        assert_eq!(no_dpi, Err(DisplayFault::ScaleFactorUnavailable));

        let again = survives(|| new_with_handle_and_id_from_os(true, true, 192, 192));
        assert_eq!(
            again,
            Ok(ScaleFactor {
                factor: 2.0,
                non_square: None,
            })
        );
    }

    /// `WindowsWindow::new` hacía `unwrap` si `new(display_id)` o
    /// `primary_monitor()` devolvían `None`.
    #[test]
    fn abrir_ventana_sin_monitor_no_paniquea() {
        let missing = survives(|| display_for_new_window::<u32>(None));
        assert_eq!(missing, Err(DisplayFault::MonitorNotEnumerated));

        let found = survives(|| display_for_new_window(Some(2)));
        assert_eq!(found, Ok(2));
    }

    /// `handle_display_change_msg` con un monitor que ya no está.
    #[test]
    fn handle_display_change_sobrevive_con_monitor_invalido() {
        let keep = survives(|| display_change_from_os(true, false, false));
        assert_eq!(keep, DisplayChange::Keep);

        let gone = survives(|| display_change_from_os(false, false, false));
        assert_eq!(gone, DisplayChange::NoMonitor);

        let failed = survives(|| display_change_from_os(false, true, false));
        assert_eq!(failed, DisplayChange::RebindFailed);

        let rebound = survives(|| display_change_from_os(false, true, true));
        assert_eq!(rebound, DisplayChange::Rebound);

        let still = survives(|| display_change_from_os(true, true, true));
        assert_eq!(still, DisplayChange::Keep);
    }
}
