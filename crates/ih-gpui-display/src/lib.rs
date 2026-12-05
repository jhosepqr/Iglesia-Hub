//! Las funciones viven en `third_party/gpui` (Apache-2.0) y este crate las
//! testea. `cargo test --workspace` las corre en Linux y en Windows.
include!("../../../third_party/gpui/src/platform/display_probe.rs");

/// En `windows-latest` llama a `GetMonitorInfoW` con un `HMONITOR` nulo y
/// mete el `BOOL` en la misma función que usa `new_with_handle`. No llama a
/// `handle_display_change_msg`: ese método está en el árbol de GPUI, que no
/// es miembro de este workspace. La firma es la de Win32, sin crate `windows`
/// ni `libc`, para no mover el lock de `libc`.
#[cfg(all(windows, test))]
mod win32_unplug {
    use super::{DisplayChange, DisplayFault, display_change_from_os, new_with_handle_from_os};
    use std::ffi::c_void;
    use std::mem::size_of;

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetMonitorInfoW(hmonitor: *mut c_void, lpmi: *mut MonitorInfo) -> i32;
    }

    #[test]
    fn get_monitor_info_con_hmonitor_invalido_no_paniquea() {
        let mut info = MonitorInfo {
            cb_size: size_of::<MonitorInfo>() as u32,
            rc_monitor: Rect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            rc_work: Rect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dw_flags: 0,
        };
        let status = unsafe { GetMonitorInfoW(std::ptr::null_mut(), &mut info) };
        let info_ok = status != 0;
        let rebuilt =
            std::panic::catch_unwind(|| new_with_handle_from_os(info_ok, None, true, 96, 96));
        let rebuilt = rebuilt.expect("HMONITOR inválido no puede paniquear");
        assert!(!info_ok);
        assert_eq!(rebuilt, Err(DisplayFault::MonitorInfo));

        let decision = std::panic::catch_unwind(|| display_change_from_os(false, info_ok, false));
        let decision = decision.expect("el mensaje de display no puede paniquear");
        assert_eq!(decision, DisplayChange::NoMonitor);
    }
}
