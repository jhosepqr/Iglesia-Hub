#![cfg(any(
    target_os = "linux",
    target_os = "freebsd",
    windows,
    target_os = "macos"
))]

use gpui::display_probe::{DisplayFault, probe_monitor_info};

#[test]
fn el_binario_usa_el_gpui_vendorizado() {
    assert!(std::hint::black_box(gpui::IH_M6_PATCHED));
    assert_eq!(probe_monitor_info(false), Err(DisplayFault::MonitorInfo));
}
