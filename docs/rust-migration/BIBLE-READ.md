# Lectura de Biblias locales

Port de solo lectura sobre el formato .fsb de FreeShow. Las rutas se reciben del llamador. La lectura no crea carpetas ni modifica archivos.

| Función de FreeShow | Comportamiento |
| --- | --- |
| [`getDataFolderPath`, `src/electron/utils/files.ts:397`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/electron/utils/files.ts#L397) | Resolver `Bibles` bajo la raíz de datos. |
| [`loadScripture`, `src/electron/IPC/responsesMain.ts:311`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/electron/IPC/responsesMain.ts#L311) | Abrir `[id, Bible]`, probar `Documents/Bibles` si falla la lectura principal y leer `value` como `text` cuando falta `text`. |
| [`readBiblesFolder`, `src/electron/IPC/responsesMain.ts:338`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/electron/IPC/responsesMain.ts#L338) | Listar por nombre de archivo sin el sufijo `.fsb`, independientemente de su capitalización. |
| [`Bible`, `src/types/Bible.ts:1`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/types/Bible.ts#L1) | Navegar por número de libro, capítulo y versículo. |
| [`getVerseIdParts`, `src/frontend/components/drawer/bible/scripture.ts:1431`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/frontend/components/drawer/bible/scripture.ts#L1431) | Interpretar fracciones, subversículos y último número de un rango. |
| [`joinRange`, `scripture.ts:421`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/frontend/components/drawer/bible/scripture.ts#L421) | Ordenar y agrupar versículos consecutivos o solapados. |
| [`buildFullReferenceRange`, `scripture.ts:532`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/frontend/components/drawer/bible/scripture.ts#L532) | Combinar selecciones de varios capítulos. |
| [`getReferenceText`, `scripture.ts:1974`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/frontend/components/drawer/bible/scripture.ts#L1974) | Etiquetar la referencia con el nombre del libro. |
| [`saveScripture`, `src/electron/data/save.ts:66`](https://github.com/jhosepqr/Iglesia-Hub/blob/7ccfbe24/src/electron/data/save.ts#L66) | Comparar en tests los bytes de `JSON.stringify([id, value])`. |
