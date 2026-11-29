//! Consola nativa de Iglesia Hub.
//!
//! [`library`] arma el índice de `ih-store` y la carga por id. [`state`]
//! decide previa, programa y diapositiva. Ninguno usa GPUI: `cargo test -p ih-ui`
//! corre en CI sin display. La ventana, cuando está, solo pinta ese estado.

#![forbid(unsafe_code)]

pub mod library;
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
/// frecuencia del medidor. `--data` o `IH_UI_DATA` eligen la carpeta; si no
/// hay ninguno, se usa el fixture del repo cuando está.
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
    let data = match size::resolve_data_arg(&args, std::env::var("IH_UI_DATA").ok().as_deref()) {
        Ok(path) => path.map(camino::Utf8PathBuf::from),
        Err(message) => {
            eprintln!("ih-ui: {message}");
            std::process::exit(1);
        }
    };
    remember_panics();
    #[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "windows"))]
    view::run(window, mode, data);
    #[cfg(not(any(target_os = "linux", target_os = "freebsd", target_os = "windows")))]
    {
        let _ = (window, mode, data);
        eprintln!("ih-ui: este prototipo no abre ventana en este sistema.");
        std::process::exit(1);
    }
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
