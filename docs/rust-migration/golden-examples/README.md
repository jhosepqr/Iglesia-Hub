# Ejemplos ilustrativos (Etapa 0)

Estos archivos **no** son la suite de golden files. Los fixtures reales se commitean en la Etapa 1, en `crates/ih-model/tests/fixtures/`, con los nombres de [ARCHITECTURE.md](../ARCHITECTURE.md) §16. La fila de cada formato (parser TypeScript, escritor, crate) es la tabla §6 de ese archivo. Acá hay muestras chicas, generadas en este repo, para leer [TESTING.md](../TESTING.md) con un archivo al lado.

| Ejemplo de Etapa 0 | Fixture que le corresponde en §16 |
| --- | --- |
| `txt/verso.txt` | `song.txt` |
| `chordpro/acentos.cho` | `chordpro-mini.cho` |
| `show/minimal.show` | base de `show-unicode.show` / `show-song.show` |
| `show/trailing-after-closer.show` | `show-truncated.show` (el camino `parse_show_compat`) |
| `serde/roundtrip-input.json` | `show-unknown.show` y el entero `2^53+1` |
| `openlp/canto.xml` | no es el gate de `rust/2-import-openlp` (ese es SQLite). Es el otro camino de `openlp.ts`. |
| `propresenter/minimo.pro4` | no es el gate de protobuf. Es el XML viejo de `convertToSlides`. |
| `bible/zefania-rv1909-gn1.xml` | entrada de `ih-import`; el `.fsb` de salida se parece a `bible-mini.fsb` |

Origen y licencia:

| Archivo | Qué es | Licencia |
| --- | --- | --- |
| `txt/verso.txt` | Letra original, UTF-8, LF. Acentos, emoji y una palabra hebrea (`שלום`) para RTL. | Texto generado. Sin copyright de terceros. |
| `txt/con-bom-crlf.txt` | El mismo tipo de letra, con BOM UTF-8 (`EF BB BF`) y finales CRLF. | Texto generado. |
| `chordpro/acentos.cho` | ChordPro mínimo, CRLF, acordes entre corchetes, acentos, emoji y hebreo. | Texto generado. |
| `openlp/canto.xml` | OpenLyrics 0.8 mínimo, el árbol que lee `XMLtoObject` en `src/frontend/converters/openlp.ts`. | Texto generado. |
| `propresenter/minimo.pro4` | ProPresenter 4 de juguete: un `RVDisplaySlide` y el texto en RTF base64, que es lo que `collectItemTexts` prefiere. El RTF en claro está en `minimo.pro4.rtf.txt` (ASCII a propósito: el decoder base64/RTF no es un passthrough de texto plano). | Generado. No es un archivo de Renewed Vision. |
| `show/minimal.show` | Show FreeShow compacto, el formato de `JSON.stringify([id, show])` que escribe `saveShow`. Termina en la secuencia `}}]`. | Generado. |
| `show/trailing-after-closer.show` | El mismo JSON más basura después de `}}]`. `parseJSON` corta en esa secuencia y vuelve a parsear. | Generado. |
| `bible/zefania-rv1909-gn1.xml` | Zefania con **un** versículo de Reina-Valera 1909: «En el principio crió Dios los cielos y la tierra.» | Dominio público (RV1909). No usar RV1960, NVI, DHH ni otras versiones con copyright. |
| `serde/roundtrip-input.json` | Objeto con orden de claves `b` luego `a`, un decimal y `big` = 2^53+1. Ese entero no entra en un `f64`: el test de `float_roundtrip` espera el redondeo de JavaScript, no el entero exacto. Sirve también para el test que documenta por qué `flatten` + `arbitrary_precision` falla. | Generado. |

EasyWorship no tiene ejemplo acá: en este código entra como SQLite (`.db`), no como un XML chico. El `.mdb` que nombra el director no es el canal `easyworship` (eso es MediaShout). El fixture binario se genera en la Etapa 1.

No hay letras de canciones publicadas, ni biblias completas, ni dumps de ProPresenter, OpenLP, EasyWorship o VideoPsalm de usuarios.
