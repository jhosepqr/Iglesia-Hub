# Registro de paridad de la rama de integración

La [hoja de ruta única](HOJA-DE-RUTA-unica.md) establece el orden de integración y el criterio de aceptación. Su sección «Estado de hoy» describe el punto de partida del documento. Este registro recoge el estado comprobado en GitHub.

## Qué cambia respecto del inventario anterior

| Tema | Inventario de la rama de pruebas | Flujo que rige la integración |
| --- | --- | --- |
| Prioridad | La consola, el orden del culto y los documentos eran las primeras entregas de producto. | Primero lectura y spike de video, luego fixture, motor de solo lectura y guardado atómico. La interfaz espera la prueba de paridad del motor para cada rebanada. |
| Ramas | Los incrementos de producto se publicaron en la rama del portable. | Cada cambio entra por un PR pequeño a rust-migration, siguiendo el orden de la hoja única. |
| Evidencia | Había pruebas de flujos y una matriz de brechas. | Cada función lleva su origen TypeScript y su prueba de paridad. La salida esperada se genera con FreeShow y se conserva como JSON para comparar en Rust. |
| Alcance | El inventario cubría toda la aplicación visible y sus servicios. | El mismo inventario queda como referencia funcional. La hoja única decide el orden y los requisitos para declarar paridad. |

[Inventario de la rama de pruebas](https://github.com/jhosepqr/Iglesia-Hub/blob/83ad5d8f/docs/rust-migration/PARIDAD.md)

## Evidencia por función

| Función | Origen FreeShow | Crate | Estado | Prueba o evidencia |
| --- | --- | --- | --- | --- |
| Abrir una carpeta existente, listar y cargar documentos | [respuestas IPC](../../src/electron/IPC/responsesMain.ts#L338), [loadShows y parseJSON](../../src/electron/utils/files.ts#L1193) | ih-store | Lectura integrada mediante el PR #11. | [Pruebas de carpeta](../../crates/ih-store/tests/folder.rs) y [PR #11](https://github.com/jhosepqr/Iglesia-Hub/pull/11). |
| Decodificar y mostrar video H.264 | [Video.svelte](../../src/frontend/components/media/Video.svelte) y [gestión de FFmpeg](../../src/electron/streaming/ffmpegManager.ts) | ih-video-spike | Spike integrado en rust-migration con el squash c03ce756. | [PR #10](https://github.com/jhosepqr/Iglesia-Hub/pull/10). La auditoría de dependencias pasa con las actualizaciones puntuales a sha2 0.11.3 y pin-project-lite 0.2.19. |
| Preservar los datos de prueba generados por FreeShow | [Origen del fixture](../../qa-fixtures/freeshow-real/README.md) | ih-store, ih-core | Los datos de carga ya están en #11. La copia exacta del paquete de QA está integrada mediante el [PR #18](https://github.com/jhosepqr/Iglesia-Hub/pull/18). | SHA-256 del árbol FreeShow validado en Linux: b4dc9e8c34abba2d7bd5698ab0aa146c94f0679e15a708358e0abb3d556b3790. |
| Abrir un show, listar sus diapositivas, avanzar, retroceder y enviarlo a Programa | [loadShow](../../src/electron/IPC/responsesMain.ts#L348), [openShow](../../src/frontend/components/helpers/show.ts#L69), [getLayoutRef](../../src/frontend/components/helpers/show.ts#L418), [advanceOutput](../../src/frontend/components/helpers/OutputHelper.ts#L29), [startShow](../../src/frontend/components/helpers/showActions.ts#L561) y [setOutput](../../src/frontend/components/helpers/output.ts#L146) | ih-core | Primera rebanada integrada mediante el [PR #19](https://github.com/jhosepqr/Iglesia-Hub/pull/19). | Dos pruebas comparan con el TypeScript de FreeShow sobre CANCIÓN ALELUYA, Welcome y Vacío. Verifican también el cambio entre shows y el hash de los archivos leídos. |
| Guardar shows, proyectos y ajustes | [saveShow](../../src/electron/data/save.ts#L83), [safeStoreSet](../../src/electron/data/store.ts#L188), [startBackup](../../src/electron/data/backup.ts#L12) | ih-store | La segunda rebanada actualiza archivos existentes por reemplazo atómico. La cola de escritura del actor y los backups siguen pendientes. | [Pruebas de guardado](../../crates/ih-store/tests/save_parity.rs) para shows, projects.json, settings_synced.json y settings.json. Un guardado sin editar conserva los bytes y una edición se compara byte a byte con FreeShow. También se simula un fallo antes del reemplazo. |

En el fixture, los archivos A.show y a.show se distinguen por mayúsculas. En volúmenes sin distinción de mayúsculas, las pruebas verifican identidades estables y el hash exacto se calcula en un volumen que conserva la pareja. [Nota del PR #11](https://github.com/jhosepqr/Iglesia-Hub/blob/708b8c66/qa-fixtures/freeshow-real/README.md)

La copia de QA incluye los ajustes portables en Config/settings_synced.json. Los ajustes locales de Electron viven en su propia carpeta de usuario y requieren datos de prueba de ese formato. [Configuración de los stores](../../src/electron/data/store.ts#L30)

### Regenerar la referencia de guardado

Desde la raíz del repositorio con las dependencias de Node instaladas:

```sh
node crates/ih-store/tests/fixtures/freeshow-save-oracle.cjs > /tmp/freeshow-save.json
diff -u crates/ih-store/tests/fixtures/freeshow-save.json /tmp/freeshow-save.json
```

El generador ejecuta `save`, `safeStoreSet` y `writeFile` del TypeScript original sobre una copia de QA. Usa la versión de Conf que usa Electron Store y un fixture pequeño adicional para los ajustes locales. Las pruebas de Rust consumen el JSON versionado sin Node.

El guardado usa un temporal en el mismo directorio y sincroniza su contenido. Los locks se conservan en `cache_dir()/iglesia-hub/locks/` con el SHA-256 de la ruta canónica. Los tres JSON de configuración usan tabs y carecen de salto al final; los shows usan JSON compacto. Detecta cambios externos observados hasta el último chequeo previo al reemplazo. Los ajustes de usuario se abren desde la raíz que contiene `settings.json`. En Windows este primer paso usa el reemplazo de `tempfile` mediante `MoveFileExW` y reintenta errores de permisos o uso compartido. El camino dedicado con `ReplaceFileW` y los backups compatibles quedan pendientes.

El guardado de shows actualiza la ruta que se abrió. FreeShow calcula el archivo desde `name || id` en `save.ts:85`. Cerrá FreeShow antes de editar esos datos: sus escrituras quedan fuera del lock de Iglesia Hub. Si el sistema de archivos no informa la fecha de modificación se comprueban los bytes.
