// Copyright 2026 Iglesia Hub.
// Licensed under the Apache License, Version 2.0. See LICENSE-APACHE.
//
// Added by Iglesia Hub on 2026-11-29.
// See PATCHES.md.

/// El pin de Zed no exporta `IH_M6_PATCHED`. Si este test linkea, la
/// librería es este árbol.
#[test]
fn el_crate_exporta_ih_m6_patched() {
    assert!(gpui::IH_M6_PATCHED);
}
