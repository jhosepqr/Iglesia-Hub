# API de biblioteca de solo lectura

| Función de FreeShow | Responsabilidad del port |
| --- | --- |
| [`loadScripture`, `responsesMain.ts:311–336`](../../src/electron/IPC/responsesMain.ts#L311-L336) | Cargar una Biblia por identidad de catálogo. |
| [`readBiblesFolder`, `responsesMain.ts:338–344`](../../src/electron/IPC/responsesMain.ts#L338-L344) | Enumerar Biblias locales. |
| [`loadFile`, `files.ts:447–459`](../../src/electron/utils/files.ts#L447-L459) | Leer el sobre JSON. La línea 456 sustituye su ID por el esperado en FreeShow. |
| [`dataFolderNames` y `getDataFolderPath`, `files.ts:356–401`](../../src/electron/utils/files.ts#L356-L401) | Resolver las secciones Shows, Bibles y Config desde una raíz de datos. |
| [`loadShows`, `files.ts:1193`](../../src/electron/utils/files.ts#L1193) y [`loadShowsAsync`, `files.ts:1265`](../../src/electron/utils/files.ts#L1265) | Enumerar shows y cargar su contenido fuera del hilo de la interfaz. |


`open_root` valida la ruta y requiere un runtime Tokio activo. La generación empieza en cero. El primer `ListLibrary` escanea en un worker y devuelve la generación uno, mediante su respuesta y `Change::LibraryListed`. Cada escaneo exitoso publica una generación nueva. El motor de solo lectura deja intactos los temporales y la carpeta de datos.

Los comandos `OpenShow` y `OpenBible` reciben el ID y la generación del catálogo. Comparten una sola carga en vuelo. Si el archivo desaparece o cambia de ID, la respuesta es `Stale`. El llamador decide cuándo actualizar el catálogo. [Diferencias con FreeShow](PARIDAD.md#biblioteca-de-solo-lectura-de-ih-core).

El arranque histórico con `spawn(DataRoot)` conserva la cola de guardado y comienza en generación uno. La grilla usará `open_root` y los comandos del actor.
