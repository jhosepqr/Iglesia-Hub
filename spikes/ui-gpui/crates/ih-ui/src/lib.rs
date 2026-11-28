//! Consola del spike. El hilo de GPUI solo hace `try_send`.
//! El `broadcast` y los `oneshot` se esperan en el hilo puente de `ih-core`.
#![forbid(unsafe_code)]

mod console;

pub use console::run;
