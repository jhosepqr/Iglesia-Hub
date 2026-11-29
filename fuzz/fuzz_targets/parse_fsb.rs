//! `parse_fsb` no paniquea con entrada arbitraria.
//!
//! No se reparsea el body para pedir igualdad. `importFSB` hace
//! `bible[1] || bible`: `[[1,2],[3,4]]` deja el body en `[3,4]`, y un
//! segundo `parse_fsb` devolvería `4`.

#![no_main]

use ih_model::parse_fsb;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(file) = parse_fsb(data) {
        let _ = serde_json::to_value(&file.body);
        let _ = file.id.as_deref();
    }
});
