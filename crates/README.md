# Crates

Workspace Cargo en la raíz del repo (`members = ["crates/*"]`). Electron no lo usa.

Desde la raíz, con el toolchain de `rust-toolchain.toml` (rustup lo elige solo):

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny --locked check
```

`cargo deny` es la 0.22.2 (la de CI). `--locked` es flag global y va antes de `check`, igual que en el workflow. La config está en `deny.toml`, en la raíz.

Clippy pedantic está en `allow` en el workspace: es opcional. El gate de CI es `-D warnings`. Para ver pedantic en local, agregar `-W clippy::pedantic` al comando de clippy.

## Pins

Subir rustc es un PR propio: se cambian juntos `rust-toolchain.toml`, el `rust-version` del workspace, el input `toolchain` del job de fmt/clippy/test y el `rust-version` del job `cargo deny` en `.github/workflows/rust.yml`. Ese PR entra con clippy verde (`-D warnings`).

`libc` 0.2.189 y `mio` 1.2.4 están pinneados con `=` en el workspace. `ih-ui` e `ih-video-spike` los declaran directo, junto con el `rev` de GPUI `69e2130295c2649963eb639fc70b4f2ee8ea1624` en `crates/ih-ui/Cargo.toml` y en `crates/ih-video-spike/Cargo.toml`. Esos tres se mueven juntos. El job de Rust lee `Cargo.lock` y falla si `libc` o `mio` no son exactamente esas versiones.
