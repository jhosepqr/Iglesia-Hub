//! Spike mínimo. `--self-test` no abre ventana: en CI no hay monitor.
//! Slint 1.19.1, features `backend-winit` + `renderer-software`.
//!
//! `forbid(unsafe_code)` no entra: el macro `slint!` de 1.19.1 emite
//! `allow(unsafe_code)` alrededor de `ItemTreeVTable_static`. El Rust
//! escrito a mano en este archivo no tiene `unsafe`.
#![deny(unsafe_code)]

slint::slint! {
    #[edition = "1.19"]
    export component MainWindow inherits Window {
        title: "Iglesia Hub — spike Slint";
        width: 960px;
        height: 640px;
        background: #12141a;

        VerticalLayout {
            padding: 24px;
            spacing: 16px;

            Text {
                text: "Iglesia Hub";
                color: #f2f3f5;
                font-size: 28px;
                font-weight: 700;
            }

            HorizontalLayout {
                spacing: 16px;

                Rectangle {
                    background: #1c1f27;
                    border-color: #d4a24c;
                    border-width: 2px;
                    border-radius: 12px;
                    height: 280px;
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
                    height: 280px;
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
        // No crea ventana: windows-latest no tiene un escritorio confiable.
        println!("slint-self-test ok");
        return;
    }
    let window = MainWindow::new().expect("abrir la ventana");
    window.run().expect("correr el loop de Slint");
}
