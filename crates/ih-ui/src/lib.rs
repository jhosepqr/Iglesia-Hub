//! Prototipo de la consola nativa de Iglesia Hub.
//!
//! [`state`] decide previa, programa y diapositiva. No usa GPUI: `cargo test -p ih-ui`
//! corre en CI sin display. La ventana, cuando está, solo pinta ese estado.

#![forbid(unsafe_code)]

pub mod mock;
pub mod state;

#[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "windows"))]
mod view;

/// Abre la consola. En un sistema sin este pin de GPUI, avisa y sale.
pub fn run() {
    #[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "windows"))]
    view::run();
    #[cfg(not(any(target_os = "linux", target_os = "freebsd", target_os = "windows")))]
    {
        eprintln!("ih-ui: este prototipo no abre ventana en este sistema.");
        std::process::exit(1);
    }
}
