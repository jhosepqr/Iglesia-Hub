# Spike mínimo de Slint

No es la consola. Es una ventana con preview y programa para ver si Slint 1.19.1 compila en `windows-latest`. rustc es 1.100.1 y la edition es 2024 (`rust-toolchain.toml` y `Cargo.toml`), el mismo pin que el spike de GPUI.

El crate publicado declara `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`. Este spike elige GPL-3.0-only, la misma licencia del programa.

Hay dos builds, uno por feature. No se prenden juntos.

- `software`: `backend-winit` y `renderer-software`. El zip es `iglesia-hub-slint-software`.
- `gpu`: `backend-winit` y `renderer-femtovg`. El zip es `iglesia-hub-slint-gpu`.

Sin flags abre la ventana y muestra el toolkit, el renderer, la escala, el DPI y el tamaño en px lógicos y físicos. El botón «Pantalla completa» entra y sale.

```bash
cargo run --no-default-features --features software
cargo run --no-default-features --features gpu
cargo run --no-default-features --features software -- --self-test
```

`--self-test` no crea la ventana. En CI no hay un escritorio confiable. Si la ventana no puede abrir, el proceso muestra un cuadro y sale con código 1. El workflow lo verifica con `IH_SPIKE_GPU_FAIL=1` y `IH_SPIKE_NO_DIALOG=1`. Los zip quedan 90 días.

El macro `slint!` de esta versión emite `unsafe` adentro de la expansión (`ItemTreeVTable_static`) y lo cubre con `allow(unsafe_code)`. Por eso el crate usa `deny(unsafe_code)` y no `forbid`: un `forbid` no deja que el macro baje el lint. El `main` escrito a mano tiene un solo `unsafe`: `MessageBoxW`. El markup declara `#[edition = "1.19"]`, que es la versión del lenguaje de Slint y no la edition de Rust.
