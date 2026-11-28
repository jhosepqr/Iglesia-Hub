//! Spike mínimo. Sin flags abre la ventana. `--self-test` no la abre: en CI no hay monitor.
//!
//! Slint 1.19.1. Un build lleva `renderer-software` y el otro `renderer-femtovg`.
//! `#[edition = "1.19"]` es la versión del markup de Slint, no la edition de Rust.
//!
//! `forbid(unsafe_code)` no entra: el macro `slint!` emite `allow(unsafe_code)`
//! alrededor de `ItemTreeVTable_static`. El `unsafe` escrito a mano es solo
//! `MessageBoxW`, para avisar si la GPU no abre y salir con código 1.
#![deny(unsafe_code)]

#[cfg(all(feature = "software", feature = "gpu"))]
compile_error!("un build lleva un solo renderer: software o gpu");
#[cfg(not(any(feature = "software", feature = "gpu")))]
compile_error!("falta el feature software o gpu");

#[cfg(all(feature = "gpu", not(feature = "software")))]
const RENDERER: &str = "femtovg";
#[cfg(all(feature = "software", not(feature = "gpu")))]
const RENDERER: &str = "software";

use std::any::Any;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use slint::ComponentHandle;

slint::slint! {
    #[edition = "1.19"]
    export component MainWindow inherits Window {
        in property <string> window-title;
        in property <string> probe;
        callback request-fullscreen();
        title: window-title;
        width: 960px;
        height: 640px;
        background: #12141a;

        VerticalLayout {
            padding: 24px;
            spacing: 12px;

            Text {
                text: "Iglesia Hub";
                color: #f2f3f5;
                font-size: 28px;
                font-weight: 700;
            }

            Text {
                text: probe;
                wrap: word-wrap;
                color: #f2f3f5;
                font-size: 18px;
            }

            TouchArea {
                height: 56px;
                Rectangle {
                    background: #262a33;
                    border-radius: 8px;
                    Text {
                        text: "Pantalla completa";
                        color: #f2f3f5;
                        font-size: 18px;
                        horizontal-alignment: center;
                        vertical-alignment: center;
                    }
                }
                clicked => { root.request-fullscreen(); }
            }

            HorizontalLayout {
                spacing: 16px;

                Rectangle {
                    background: #1c1f27;
                    border-color: #d4a24c;
                    border-width: 2px;
                    border-radius: 12px;
                    height: 220px;
                    VerticalLayout {
                        padding: 16px;
                        Text { text: "PREVIEW"; color: #d4a24c; font-size: 12px; }
                        Text { text: "vacío"; color: #f2f3f5; font-size: 22px; }
                    }
                }

                Rectangle {
                    background: #1c1f27;
                    border-color: #c4453c;
                    border-width: 2px;
                    border-radius: 12px;
                    height: 220px;
                    VerticalLayout {
                        padding: 16px;
                        Text { text: "PROGRAMA"; color: #c4453c; font-size: 12px; }
                        Text { text: "vacío"; color: #f2f3f5; font-size: 22px; }
                    }
                }
            }

            Text {
                text: "Spike de compilación. No habla con el motor.";
                color: #a8aeb8;
                font-size: 14px;
            }
        }
    }
}

fn main() {
    if std::env::args().any(|arg| arg == "--self-test") {
        println!("slint-self-test ok");
        return;
    }
    if std::env::var_os("IH_SPIKE_GPU_FAIL").is_some() {
        report_gpu_failure("inicialización forzada para la verificación del workflow");
    }
    std::panic::set_hook(Box::new(|info| {
        report_gpu_failure(&info.to_string());
    }));
    if let Err(payload) = std::panic::catch_unwind(open_window) {
        report_gpu_failure(&panic_payload(&payload));
    }
}

fn open_window() {
    let ui = match MainWindow::new() {
        Ok(ui) => ui,
        Err(error) => report_gpu_failure(&error.to_string()),
    };
    ui.set_window_title(format!("Iglesia Hub — Slint · {RENDERER}").into());
    refresh(&ui);
    ui.on_request_fullscreen({
        let weak = ui.as_weak();
        move || {
            if let Some(ui) = weak.upgrade() {
                let window = ui.window();
                window.set_fullscreen(!window.is_fullscreen());
                refresh(&ui);
            }
        }
    });
    let weak = ui.as_weak();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(200),
        move || {
            if let Some(ui) = weak.upgrade() {
                refresh(&ui);
            }
        },
    );
    if let Err(error) = ui.run() {
        report_gpu_failure(&error.to_string());
    }
}

fn refresh(ui: &MainWindow) {
    let window = ui.window();
    let mut scale = window.scale_factor();
    if !scale.is_finite() || scale <= 0.0 {
        scale = 1.0;
    }
    let physical = window.size();
    let logical = physical.to_logical(scale);
    let dpi = scale * 96.0;
    ui.set_probe(
        format!(
            "Toolkit: Slint\nRenderer: {RENDERER}\nEscala: {scale:.2}    DPI: {dpi:.0}\nLógicos: {logical_w:.0} × {logical_h:.0} px\nFísicos: {physical_w} × {physical_h} px",
            logical_w = logical.width,
            logical_h = logical.height,
            physical_w = physical.width,
            physical_h = physical.height,
        )
        .into(),
    );
}

fn gpu_failure_message(detail: &str) -> String {
    format!(
        "No se pudo abrir la GPU.\n\nToolkit: Slint\nRenderer: {RENDERER}\n\n{detail}\n\nSi ves este aviso, la app no se colgó: cerrá el cuadro. El código de salida es 1."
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
        assert!(text.contains("Toolkit: Slint"));
        assert!(text.contains(super::RENDERER));
        assert!(text.contains("detalle"));
        assert!(text.contains("código de salida es 1"));
    }
}
