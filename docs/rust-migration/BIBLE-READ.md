# Lectura de Biblias locales

Port de solo lectura sobre el formato .fsb de FreeShow. Las rutas se reciben del llamador. La lectura no crea carpetas ni modifica archivos.

| Función de FreeShow | Comportamiento |
| --- | --- |
| [`getDataFolderPath`, `src/electron/utils/files.ts:397`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/electron/utils/files.ts#L397) | Resolver `Bibles` bajo la raíz de datos. |
| [`loadScripture`, `src/electron/IPC/responsesMain.ts:311`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/electron/IPC/responsesMain.ts#L311) | Abrir `[id, Bible]`, probar `Documents/Bibles` si falla la lectura principal y migrar `value` a texto vacío, nulo o ausente si el primer versículo trae un `value` no vacío. |
| [`readBiblesFolder`, `src/electron/IPC/responsesMain.ts:338`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/electron/IPC/responsesMain.ts#L338) | Listar por nombre de archivo sin el sufijo `.fsb`, independientemente de su capitalización. |
| [`Bible`, `src/types/Bible.ts:1`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/types/Bible.ts#L1) | Navegar por número de libro, capítulo y versículo. |
| [`getVerseIdParts`, `src/frontend/components/drawer/bible/scripture.ts:1431`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/frontend/components/drawer/bible/scripture.ts#L1431) | Interpretar fracciones, subversículos y último número de un rango. |
| [`joinRange`, `scripture.ts:421`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/frontend/components/drawer/bible/scripture.ts#L421) | Ordenar y agrupar versículos consecutivos o solapados. |
| [`buildFullReferenceRange`, `scripture.ts:532`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/frontend/components/drawer/bible/scripture.ts#L532) | Combinar selecciones de varios capítulos. |
| [`getReferenceText`, `scripture.ts:1974`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/frontend/components/drawer/bible/scripture.ts#L1974) | Etiquetar la referencia con el nombre del libro. |
| [`saveScripture`, `src/electron/data/save.ts:66`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/electron/data/save.ts#L66) | Comparar en tests los bytes de `JSON.stringify([id, value])`. |

`BibleLibrary::new` recibe la raíz de datos y Documents. El catálogo mira solo la carpeta actual. La búsqueda de una Biblia por nombre prueba la carpeta histórica si falla la lectura actual. El lector acepta variantes de mayúsculas en la extensión y conserva la grafía del nombre base. Si falta `name`, usa ese nombre base como título. `open` y `open_file` aceptan un ID esperado que reemplaza en memoria al ID de la tupla. [loadFile](../../src/electron/utils/files.ts#L447-L458).

`Scripture::search("1 Álamos 1:1-3+7 ; 3:2")` busca por nombre, nombre personalizado o abreviatura. Los pasajes devuelven los versículos en el orden del archivo. Las etiquetas usan `:` como separador. Los subversículos presentes en el archivo son seleccionables. Si el archivo solo trae el versículo entero, el lector devuelve ese texto para una selección de subversículo.

Los fixtures contienen texto inventado. Se generaron con `JSON.stringify` y se comparan byte a byte con el formateador JS de `ih-model`, antes de proyectar el campo histórico `value` al texto de lectura.

Las etiquetas conservan la selección aunque los rangos prearmados o los decimales lleguen desordenados. La diferencia con FreeShow está en [M54](BUGS.md#m54-freeshow-puede-omitir-versículos-al-ordenar-etiquetas-de-referencia).
