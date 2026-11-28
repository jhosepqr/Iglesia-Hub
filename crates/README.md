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

`libc` y `mio` no están pinneados: no están en el grafo. Cuando entre GPUI, el mismo PR fija su `rev` de git y fija esas dos versiones. Un `=` solo en `[workspace.dependencies]` no alcanza si ningún miembro las declara: son transitivas y `cargo update` puede mover el lock. En ese PR el crate de UI las declara como dependencia directa (`libc.workspace = true`, `mio.workspace = true`, requisito `=`), o el CI lee `Cargo.lock` y falla si no son exactamente esas versiones. Esos pins se mueven juntos con el `rev` de GPUI.
