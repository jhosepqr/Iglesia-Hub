// Copyright 2026 Iglesia Hub.
// Licensed under the Apache License, Version 2.0. See LICENSE-APACHE.
//
// Added by Iglesia Hub on 2026-11-29.
// See PATCHES.md.

/// El pin de Zed no exporta `IH_M6_PATCHED` ni `display_probe`. Si este
/// test linkea, la librería es este árbol.
#[test]
fn el_crate_exporta_ih_m6_patched() {
    // `assert!` sobre la constante lo niega clippy (`assertions_on_constants`).
    if !gpui::IH_M6_PATCHED {
        panic!("este crate no exporta IH_M6_PATCHED");
    }
    assert_eq!(
        gpui::display_probe::probe_monitor_info(false),
        Err(gpui::display_probe::DisplayFault::MonitorInfo)
    );
}
