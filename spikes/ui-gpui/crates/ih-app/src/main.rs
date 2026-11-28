//! Punto de entrada del spike. No es el `ih-app` de producto.
#![forbid(unsafe_code)]

fn main() {
    if std::env::args().any(|arg| arg == "--self-test") {
        if let Err(error) = ih_core::self_test() {
            eprintln!("self-test: {error}");
            std::process::exit(1);
        }
        println!("self-test ok");
        return;
    }
    ih_ui::run();
}
