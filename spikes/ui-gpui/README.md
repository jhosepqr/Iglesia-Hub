# Spike de consola GPUI

Prototipo de la Etapa 0. No es el crate `ih-ui` de producto: ese aparece recién en la Etapa 1, bajo `/crates`. Este árbol vive en `spikes/ui-gpui/` para no mezclarse con el workspace definitivo.

La ventana muestra el layout de la consola (preview, programa, tarjetas y audio) contra un actor en memoria. Los comandos salen con `try_send`. El snapshot y las respuestas puntuales vuelven por `oneshot`. Los hechos chicos viajan por `broadcast`, un incremento de versión por evento. Los frames y los medidores no pasan por el actor: el compositor los pisa en un `ArcSwap` y la UI los lee en cada cuadro.

## Cómo correrlo

Desde esta carpeta, con Rust `1.100.1` (lo fija `rust-toolchain.toml`, no el canal `stable`):

```bash
cargo run -p ih-app
cargo run -p ih-app -- --self-test
```

`--self-test` no abre ventana. Sirve en CI, donde no hay un monitor confiable.

GPUI está fijado al tag `gpui-v0.2.2`, commit `69e2130295c2649963eb639fc70b4f2ee8ea1624`. En Linux y FreeBSD el crate prende `font-kit`, `wayland` y `x11`. En Windows prende `font-kit` y `windows-manifest`, y deja afuera `wayland` y `x11`: esas features arrastran crates de Unix y no hacen falta para el backend de Windows.

Política del lock, no un accidente: `libc` queda en 0.2.189 y `mio` en 1.2.4. `libc` 0.2.190 sacó `ENOATTR` en Linux y el árbol de ese commit de GPUI (`xattr` 0.2.3, `nix`) todavía lo nombra. `mio` 1.2.5 pide `libc ^0.2.190`, así que el lock no sube de 1.2.4. `Cargo.lock` no conserva comentarios: el workflow de Windows corre `cargo update -p mio --precise 1.2.4` y `cargo update -p libc --precise 0.2.189`, y falla si eso modifica el lock. Un `cargo update` suelto que suba esas dos cajas rompe el build de Linux.

## Qué no prueba esto

Compilar en `windows-latest` no abre dos monitores, no cambia el DPI y no pone una salida en pantalla completa. Eso queda para una PC con Windows. El detalle está en `docs/rust-migration/UI.md`.
