//! Prototipo de la consola nativa de Iglesia Hub.
//!
//! [`state`] decide previa, programa y diapositiva. No usa GPUI: `cargo test -p ih-ui`
//! corre en CI sin display. La ventana, cuando está, solo pinta ese estado.

#![forbid(unsafe_code)]

pub mod mock;
pub mod size;
pub mod state;

#[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "windows"))]
mod view;

/// Abre la consola. En un sistema sin este pin de GPUI, avisa y sale.
///
/// El tamaño sale de `--size 1600x900` o de `IH_UI_SIZE`. El argumento gana.
/// `--empty` abre una ventana vacía. `--muted` abre la consola con los tres
/// canales muteados. `--pulse` abre una ventana vacía que se avisa a la
/// frecuencia del medidor.
pub fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let env = std::env::var("IH_UI_SIZE").ok();
    let window = match size::resolve_window_size(&args, env.as_deref()) {
        Ok(window) => window,
        Err(message) => {
            // BUGS.md M16: en Windows no hay consola y este aviso no se ve.
            eprintln!("ih-ui: {message}");
            std::process::exit(1);
        }
    };
    let mode = match size::resolve_window_mode(&args) {
        Ok(mode) => mode,
        Err(message) => {
            eprintln!("ih-ui: {message}");
            std::process::exit(1);
        }
    };
    remember_panics();
    #[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "windows"))]
    view::run(window, mode);
    #[cfg(not(any(target_os = "linux", target_os = "freebsd", target_os = "windows")))]
    {
        let _ = (window, mode);
        eprintln!("ih-ui: este prototipo no abre ventana en este sistema.");
        std::process::exit(1);
    }
}

/// El `[patch]` tiene que ganar. `assert!` sobre la constante lo niega
/// clippy (`assertions_on_constants`) con `-D warnings`.
#[cfg(any(
    target_os = "linux",
    target_os = "freebsd",
    target_os = "windows",
    target_os = "macos"
))]
#[test]
fn el_binario_usa_el_gpui_vendorizado() {
    if !gpui::IH_M6_PATCHED {
        panic!("ih-ui no está linkeando el gpui vendorizado");
    }
    let _ = gpui::display_probe::probe_monitor_info(false);
}

// BUGS.md M16: pisa el log con `fs::write` y no llama al hook anterior.
fn remember_panics() {
    let path = std::env::temp_dir().join("ih-ui-panic.log");
    let _ = std::fs::remove_file(&path);
    std::panic::set_hook(Box::new(move |info| {
        let _ = std::fs::write(&path, format!("{info}"));
        eprintln!("ih-ui: {info}");
    }));
}
