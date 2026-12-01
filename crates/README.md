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

`libc` 0.2.189 y `mio` 1.2.4 están pinneados con `=` en el workspace. `ih-ui` los declara directo, junto con el `rev` de GPUI `69e2130295c2649963eb639fc70b4f2ee8ea1624` en `crates/ih-ui/Cargo.toml`. Esos tres se mueven juntos. El job de Rust lee `Cargo.lock` y falla si `libc` o `mio` no son exactamente esas versiones.

## Probar un proyecto desde la terminal

```bash
cargo run --locked -p ih-cli -- "/ruta/FreeShow" open culto next next snapshot
```

Usa como `culto` la clave del proyecto en `Config/projects.json`. La CLI imprime el proyecto, el ítem, el id de la diapositiva y su texto. `prev` retrocede y `snapshot` vuelve a imprimir el estado actual. Los ítems multimedia aparecen por su tipo y su ruta. La CLI lee los archivos de FreeShow y el actor opera sobre el proyecto ya cargado en memoria.

El fixture incluido permite probar el proyecto `default`:

```bash
cargo run --locked -p ih-cli -- qa-fixtures/freeshow-real/FreeShow open default next snapshot
```

## Editar títulos y letras, consultar Biblias e importar letras

```bash
cargo run --locked -p ih-cli -- "/ruta/FreeShow" edit ID rename "Título nuevo" undo redo save
cargo run --locked -p ih-cli -- "/ruta/FreeShow" edit ID text ID_SLIDE 0 0 0 "Letra corregida" save
cargo run --locked -p ih-cli -- "/ruta/FreeShow" bible ID verse "Génesis" 1 3
cargo run --locked -p ih-cli -- "/ruta/FreeShow" bible ID search "sea la luz"
cargo run --locked -p ih-cli -- "/ruta/FreeShow" import-txt ID "Título" letra.txt "/ruta/FreeShow/Shows/letra.show"
cargo run --locked -p ih-cli -- "/ruta/FreeShow" import-chordpro ID "Título" cancion.cho "/ruta/FreeShow/Shows/cancion.show"
```

Para editar, usa el id interno del show. En `text`, los tres índices indican ítem, línea y fragmento desde cero. En una línea con acordes se conserva la longitud UTF-16 para mantener sus posiciones. Solo `save` escribe. El guardado compara el archivo con el original y usa un temporal en el mismo directorio. El archivo auxiliar `.show.ih-lock` coordina los guardados de Iglesia Hub. La edición requiere un `.show` con JSON estricto. Para consultar una Biblia, usa el identificador que devuelve `ih-store` en su listado.

Los importadores generan un `.show` nuevo y conservan cualquier archivo existente en la ruta de salida. TXT admite estrofas separadas por líneas vacías y etiquetas entre corchetes. ChordPro admite acordes en línea, título y las secciones básicas de verso, coro y puente.

## Paquete portable de prueba para Windows x64

Desde Windows, con Visual Studio Build Tools, Python y el toolchain de `rust-toolchain.toml`:

```powershell
cargo build --release --locked --target x86_64-pc-windows-msvc --target-dir target/portable-build -p ih-ui -p ih-cli
python scripts/rust/package_windows.py --bin-dir target/portable-build/x86_64-pc-windows-msvc/release --output target/Iglesia-Hub-Windows-x64.zip --revision $(git rev-parse HEAD)
./.github/scripts/smoke-windows-portable.ps1 -Archive target/Iglesia-Hub-Windows-x64.zip
```

El workflow de Windows repite la compilación y ejecuta ambos binarios extraídos antes de subir el ZIP como artefacto de prueba. Las instrucciones para usarlo van dentro del ZIP.

Un archivo OpenLyrics o una canción de la base SQLite de OpenLP también se pueden convertir en un `.show` nuevo:

```bash
cargo run --locked -p ih-cli -- "/ruta/FreeShow" import-openlyrics ID canto.xml "/ruta/FreeShow/Shows/canto.show"
cargo run --locked -p ih-cli -- "/ruta/FreeShow" import-openlp ID songs.sqlite ID_CANCION "/ruta/FreeShow/Shows/canto.show"
```

La base de OpenLP se abre en solo lectura. La importación conserva el orden y las repeticiones de versos, los saltos de línea y los acordes OpenLyrics.

Para recuperar letras de ProPresenter 4–6, usa **Importar letra** en la consola
o ejecuta el importador de la CLI. Se conservan el texto, el orden base y las
marcas de diapositivas deshabilitadas. Los arreglos de texto se guardan como
layouts adicionales en el `.show`. Tras cargar la presentación, usa **Orden de la previa** para elegir un arreglo.

```bash
cargo run --locked -p ih-cli -- "/ruta/FreeShow" import-propresenter ID "Título" canto.pro4 "/ruta/FreeShow/Shows/canto.show"
```

Para EasyWorship, `import-easyworship` lee una letra desde `SongsWords.db` o
`SongWords.db` en solo lectura. Indica el `song_id` de la tabla `word` y
el título que quieres usar. Se conservan los saltos de línea y los
separadores de diapositivas RTF. Añade `Songs.db` después de la ruta de
salida para importar también el título, el autor, los derechos, la referencia
CCLI y las notas. El título indicado en la línea de comandos sirve si falta
el título en la base.

```bash
cargo run --locked -p ih-cli -- "/ruta/FreeShow" import-easyworship ID "Título" SongsWords.db 17 "/ruta/FreeShow/Shows/canto.show"
```

Para conocer los IDs, lista las canciones desde la CLI. Con `Songs.db`,
cada línea incluye también el título que se encuentre para ese ID.

```bash
cargo run --locked -p ih-cli -- "/ruta/FreeShow" list-easyworship SongsWords.db Songs.db
```
