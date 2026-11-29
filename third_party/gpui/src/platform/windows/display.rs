// Copyright 2022 - 2025 Zed Industries, Inc. and contributors.
// Licensed under the Apache License, Version 2.0. See LICENSE-APACHE.
//
// Modified by Iglesia Hub on 2026-11-29.
// See PATCHES.md.

use itertools::Itertools;
use smallvec::SmallVec;
use std::rc::Rc;
use util::ResultExt;
use uuid::Uuid;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
    },
    core::*,
};

use super::super::display_probe::{
    DisplayFault, new_with_handle_and_id_from_os, new_with_handle_from_os, probe_monitor_info,
    probe_scale_factor,
};
use crate::{Bounds, DevicePixels, DisplayId, Pixels, PlatformDisplay, logical_point, point, size};

#[derive(Debug, Clone, Copy)]
pub(crate) struct WindowsDisplay {
    pub handle: HMONITOR,
    pub display_id: DisplayId,
    scale_factor: f32,
    bounds: Bounds<Pixels>,
    physical_bounds: Bounds<DevicePixels>,
    uuid: Uuid,
}

// The `HMONITOR` is thread-safe.
unsafe impl Send for WindowsDisplay {}
unsafe impl Sync for WindowsDisplay {}

impl WindowsDisplay {
    pub(crate) fn new(display_id: DisplayId) -> Option<Self> {
        // M35: este id es el índice de `EnumDisplayMonitors`, no un id
        // estable. Si se desconecta un monitor, el mismo índice puede
        // nombrar otra pantalla. La Etapa 3 lo resuelve por uuid.
        let screen = available_monitors().into_iter().nth(display_id.0 as _)?;
        let info = get_monitor_info(screen).log_err()?;
        let monitor_size = info.monitorInfo.rcMonitor;
        let uuid = generate_uuid(&info.szDevice);
        let scale_factor = get_scale_factor_for_monitor(screen).log_err()?;
        let physical_size = size(
            (monitor_size.right - monitor_size.left).into(),
            (monitor_size.bottom - monitor_size.top).into(),
        );

        Some(WindowsDisplay {
            handle: screen,
            display_id,
            scale_factor,
            bounds: Bounds {
                origin: logical_point(
                    monitor_size.left as f32,
                    monitor_size.top as f32,
                    scale_factor,
                ),
                size: physical_size.to_pixels(scale_factor),
            },
            physical_bounds: Bounds {
                origin: point(monitor_size.left.into(), monitor_size.top.into()),
                size: physical_size,
            },
            uuid,
        })
    }

    pub fn new_with_handle(monitor: HMONITOR) -> anyhow::Result<Self> {
        // Same order as `new_with_handle_from_os`: info, index, scale.
        let (info, info_ok) = read_monitor_info(monitor);
        let enumerated = available_monitors()
            .iter()
            .position(|handle| handle.0 == monitor.0);
        let (dpi_ok, dpi_x, dpi_y) = read_dpi(monitor);
        let parts = new_with_handle_from_os(info_ok, enumerated, dpi_ok, dpi_x, dpi_y)?;
        log_uneven_dpi(parts.non_square);
        let Some(info) = info else {
            return Err(anyhow::anyhow!(DisplayFault::MonitorInfo));
        };
        let monitor_size = info.monitorInfo.rcMonitor;
        let uuid = generate_uuid(&info.szDevice);
        let scale_factor = parts.scale_factor;
        let physical_size = size(
            (monitor_size.right - monitor_size.left).into(),
            (monitor_size.bottom - monitor_size.top).into(),
        );

        Ok(WindowsDisplay {
            handle: monitor,
            display_id: DisplayId(parts.display_id),
            scale_factor,
            bounds: Bounds {
                origin: logical_point(
                    monitor_size.left as f32,
                    monitor_size.top as f32,
                    scale_factor,
                ),
                size: physical_size.to_pixels(scale_factor),
            },
            physical_bounds: Bounds {
                origin: point(monitor_size.left.into(), monitor_size.top.into()),
                size: physical_size,
            },
            uuid,
        })
    }

    fn new_with_handle_and_id(handle: HMONITOR, display_id: DisplayId) -> anyhow::Result<Self> {
        let (info, info_ok) = read_monitor_info(handle);
        let (dpi_ok, dpi_x, dpi_y) = read_dpi(handle);
        let scale = new_with_handle_and_id_from_os(info_ok, dpi_ok, dpi_x, dpi_y)?;
        log_uneven_dpi(scale.non_square);
        let scale_factor = scale.factor;
        let Some(info) = info else {
            return Err(anyhow::anyhow!(DisplayFault::MonitorInfo));
        };
        let monitor_size = info.monitorInfo.rcMonitor;
        let uuid = generate_uuid(&info.szDevice);
        let physical_size = size(
            (monitor_size.right - monitor_size.left).into(),
            (monitor_size.bottom - monitor_size.top).into(),
        );

        Ok(WindowsDisplay {
            handle,
            display_id,
            scale_factor,
            bounds: Bounds {
                origin: logical_point(
                    monitor_size.left as f32,
                    monitor_size.top as f32,
                    scale_factor,
                ),
                size: physical_size.to_pixels(scale_factor),
            },
            physical_bounds: Bounds {
                origin: point(monitor_size.left.into(), monitor_size.top.into()),
                size: physical_size,
            },
            uuid,
        })
    }

    pub fn primary_monitor() -> Option<Self> {
        // https://devblogs.microsoft.com/oldnewthing/20070809-00/?p=25643
        const POINT_ZERO: POINT = POINT { x: 0, y: 0 };
        let monitor = unsafe { MonitorFromPoint(POINT_ZERO, MONITOR_DEFAULTTOPRIMARY) };
        if monitor.is_invalid() {
            log::error!(
                "can not find the primary monitor: {}",
                std::io::Error::last_os_error()
            );
            return None;
        }
        WindowsDisplay::new_with_handle(monitor).log_err()
    }

    /// Check if the center point of given bounds is inside this monitor
    pub fn check_given_bounds(&self, bounds: Bounds<Pixels>) -> bool {
        let center = bounds.center();
        let center = POINT {
            x: (center.x.0 * self.scale_factor) as i32,
            y: (center.y.0 * self.scale_factor) as i32,
        };
        let monitor = unsafe { MonitorFromPoint(center, MONITOR_DEFAULTTONULL) };
        if monitor.is_invalid() {
            false
        } else {
            WindowsDisplay::new_with_handle(monitor)
                .log_err()
                .is_some_and(|display| display.uuid == self.uuid)
        }
    }

    pub fn displays() -> Vec<Rc<dyn PlatformDisplay>> {
        available_monitors()
            .into_iter()
            .enumerate()
            .filter_map(|(id, handle)| {
                WindowsDisplay::new_with_handle_and_id(handle, DisplayId(id as _))
                    .log_err()
                    .map(|display| Rc::new(display) as Rc<dyn PlatformDisplay>)
            })
            .collect()
    }

    /// Check if this monitor is still online
    pub fn is_connected(hmonitor: HMONITOR) -> bool {
        available_monitors().iter().contains(&hmonitor)
    }

    pub fn physical_bounds(&self) -> Bounds<DevicePixels> {
        self.physical_bounds
    }
}

impl PlatformDisplay for WindowsDisplay {
    fn id(&self) -> DisplayId {
        self.display_id
    }

    fn uuid(&self) -> anyhow::Result<Uuid> {
        Ok(self.uuid)
    }

    fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }
}

fn available_monitors() -> SmallVec<[HMONITOR; 4]> {
    let mut monitors: SmallVec<[HMONITOR; 4]> = SmallVec::new();
    unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(monitor_enum_proc),
            LPARAM(&mut monitors as *mut _ as _),
        )
        .ok()
        .log_err();
    }
    monitors
}

unsafe extern "system" fn monitor_enum_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _place: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let monitors = data.0 as *mut SmallVec<[HMONITOR; 4]>;
    unsafe { (*monitors).push(hmonitor) };
    BOOL(1)
}

fn read_monitor_info(hmonitor: HMONITOR) -> (Option<MONITORINFOEXW>, bool) {
    let mut monitor_info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
    monitor_info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    let status = unsafe {
        GetMonitorInfoW(
            hmonitor,
            &mut monitor_info as *mut MONITORINFOEXW as *mut MONITORINFO,
        )
    };
    if status.as_bool() {
        (Some(monitor_info), true)
    } else {
        (None, false)
    }
}

fn get_monitor_info(hmonitor: HMONITOR) -> anyhow::Result<MONITORINFOEXW> {
    let (info, info_ok) = read_monitor_info(hmonitor);
    probe_monitor_info(info_ok)
        .map_err(|fault| anyhow::anyhow!("{fault}: {}", std::io::Error::last_os_error()))?;
    info.ok_or_else(|| anyhow::anyhow!(DisplayFault::MonitorInfo))
}

fn read_dpi(monitor: HMONITOR) -> (bool, u32, u32) {
    let mut dpi_x = 0;
    let mut dpi_y = 0;
    let dpi_ok =
        unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }.is_ok();
    (dpi_ok, dpi_x, dpi_y)
}

fn generate_uuid(device_name: &[u16]) -> Uuid {
    let name = device_name
        .iter()
        .flat_map(|&a| a.to_be_bytes())
        .collect_vec();
    Uuid::new_v5(&Uuid::NAMESPACE_DNS, &name)
}

fn log_uneven_dpi(non_square: Option<(u32, u32)>) {
    if let Some((dpi_x, dpi_y)) = non_square {
        log::warn!("monitor dpi is not square ({dpi_x}, {dpi_y}); using dpi_x");
    }
}

fn get_scale_factor_for_monitor(monitor: HMONITOR) -> anyhow::Result<f32> {
    let (dpi_ok, dpi_x, dpi_y) = read_dpi(monitor);
    let scale = probe_scale_factor(dpi_ok, dpi_x, dpi_y).map_err(anyhow::Error::from)?;
    log_uneven_dpi(scale.non_square);
    Ok(scale.factor)
}
