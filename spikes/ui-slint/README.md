# Spike mínimo de Slint

No es la consola. Es una ventana con preview y programa para ver si Slint 1.19.1 compila en `windows-latest`. El toolchain está fijado en `1.100.1` (`rust-toolchain.toml`), el mismo pin que el spike de GPUI.

El crate publicado declara `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`. Este spike elige GPL-3.0-only, la misma licencia del programa.

Features: `backend-winit` y `renderer-software`. No es el renderer por GPU.

```bash
cargo run -p ih-slint-spike
cargo run -p ih-slint-spike -- --self-test
```

`--self-test` no crea la ventana. En CI no hay un escritorio confiable.

El macro `slint!` de esta versión emite `unsafe` adentro de la expansión (`ItemTreeVTable_static`) y lo cubre con `allow(unsafe_code)`. Por eso el crate usa `deny(unsafe_code)` y no `forbid`: un `forbid` no deja que el macro baje el lint. El `main` escrito a mano no tiene `unsafe`. El markup declara `#[edition = "1.19"]`.
