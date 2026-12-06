# API de biblioteca de solo lectura

| Función de FreeShow | Responsabilidad del port |
| --- | --- |
| [`loadScripture`, `responsesMain.ts:311–336`](../../src/electron/IPC/responsesMain.ts#L311-L336) | Cargar una Biblia por identidad de catálogo. |
| [`readBiblesFolder`, `responsesMain.ts:338–344`](../../src/electron/IPC/responsesMain.ts#L338-L344) | Enumerar Biblias locales. |
| [`loadFile`, `files.ts:447–459`](../../src/electron/utils/files.ts#L447-L459) | Leer el sobre JSON. La línea 456 sustituye su ID por el esperado en FreeShow. |
| [`dataFolderNames` y `getDataFolderPath`, `files.ts:356–401`](../../src/electron/utils/files.ts#L356-L401) | Resolver las secciones Shows, Bibles y Config desde una raíz de datos. |
| [`loadShows`, `files.ts:1193`](../../src/electron/utils/files.ts#L1193) y [`loadShowsAsync`, `files.ts:1265`](../../src/electron/utils/files.ts#L1265) | Enumerar shows y cargar su contenido fuera del hilo de la interfaz. |
