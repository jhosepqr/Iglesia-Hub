//! Punto de entrada del spike. No es el `ih-app` de producto.
//!
//! El `unsafe` de este archivo es solo `MessageBoxW`: si Direct3D no abre,
//! el proceso muestra ese cuadro y sale con código 1. No deja un panic.
#![deny(unsafe_code)]

use std::any::Any;
use std::sync::atomic::{AtomicBool, Ordering};

fn main() {
    if std::env::args().any(|arg| arg == "--self-test") {
        if let Err(error) = ih_core::self_test() {
            eprintln!("self-test: {error}");
            std::process::exit(1);
        }
        println!("self-test ok");
        return;
    }
    if std::env::var_os("IH_SPIKE_GPU_FAIL").is_some() {
        report_gpu_failure("inicialización forzada para la verificación del workflow");
    }
    std::panic::set_hook(Box::new(|info| {
        report_gpu_failure(&info.to_string());
    }));
    if let Err(payload) = std::panic::catch_unwind(ih_ui::run) {
        report_gpu_failure(&panic_payload(&payload));
    }
}

#[cfg(windows)]
const RENDERER: &str = "D3D11";
#[cfg(not(windows))]
const RENDERER: &str = "Vulkan (blade)";

fn gpu_failure_message(detail: &str) -> String {
    format!(
        "No se pudo abrir la GPU.\n\nToolkit: GPUI\nRenderer: {RENDERER}\n\n{detail}\n\nSi ves este aviso, la app no se colgó: cerrá el cuadro. El código de salida es 1."
    )
}

fn report_gpu_failure(detail: &str) -> ! {
    static REPORTED: AtomicBool = AtomicBool::new(false);
    if REPORTED.swap(true, Ordering::SeqCst) {
        std::process::exit(1);
    }
    let message = gpu_failure_message(detail);
    eprintln!("{message}");
    if std::env::var_os("IH_SPIKE_NO_DIALOG").is_none() {
        show_dialog(&message);
    }
    std::process::exit(1);
}

fn panic_payload(payload: &(dyn Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "panic sin mensaje".into()
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn show_dialog(text: &str) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    fn wide(text: &str) -> Vec<u16> {
        OsStr::new(text)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    let text = wide(text);
    let caption = wide("Iglesia Hub");
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(
        hwnd: *mut std::ffi::c_void,
        text: *const u16,
        caption: *const u16,
        kind: u32,
    ) -> i32;
}

#[cfg(windows)]
const MB_OK: u32 = 0x0000_0000;
#[cfg(windows)]
const MB_ICONERROR: u32 = 0x0000_0010;
#[cfg(windows)]
const MB_SETFOREGROUND: u32 = 0x0001_0000;

#[cfg(not(windows))]
fn show_dialog(text: &str) {
    let _ = std::process::Command::new("zenity")
        .args(["--error", "--title=Iglesia Hub", "--text", text])
        .status();
}

#[cfg(test)]
mod tests {
    #[test]
    fn gpu_failure_message_names_the_toolkit() {
        let text = super::gpu_failure_message("detalle");
        assert!(text.contains("No se pudo abrir la GPU"));
        assert!(text.contains("Toolkit: GPUI"));
        assert!(text.contains(super::RENDERER));
        assert!(text.contains("detalle"));
        assert!(text.contains("código de salida es 1"));
    }
}
