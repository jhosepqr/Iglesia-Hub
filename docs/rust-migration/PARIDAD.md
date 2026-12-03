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
| Decodificar y mostrar video H.264 | [Video.svelte](../../src/frontend/components/media/Video.svelte) y [gestión de FFmpeg](../../src/electron/streaming/ffmpegManager.ts) | ih-video-spike | Spike pendiente de integrar. | [PR #10](https://github.com/jhosepqr/Iglesia-Hub/pull/10). Auditoría actual del lock con sha2 actualizado detectó que pin-project-lite 0.2.18 fue retirado. |
| Preservar los datos de prueba generados por FreeShow | [Origen del fixture](../../qa-fixtures/freeshow-real/README.md) | ih-store, ih-core | Los datos de carga ya están en #11. Queda integrar la copia exacta del paquete de QA después del spike. | SHA-256 del árbol FreeShow validado en Linux: b4dc9e8c34abba2d7bd5698ab0aa146c94f0679e15a708358e0abb3d556b3790. |
| Abrir un show, listar sus diapositivas, avanzar, retroceder y enviarlo a Programa | [loadShow](../../src/electron/IPC/responsesMain.ts#L348), [setOutput](../../src/frontend/components/helpers/output.ts#L146) | ih-core | Primera rebanada pendiente en integración. | Generar el resultado esperado ejecutando FreeShow con el fixture y comparar la secuencia en Rust. Verificar que el árbol de origen siga idéntico. |
| Guardar shows, proyectos y ajustes | [save.ts](../../src/electron/data/save.ts), [store.ts](../../src/electron/data/store.ts), [backup.ts](../../src/electron/data/backup.ts) | ih-store | Segunda rebanada pendiente en integración. | Round-trip con campos desconocidos y prueba de interrupción antes del reemplazo. |

En el fixture, los archivos A.show y a.show se distinguen por mayúsculas. En volúmenes sin distinción de mayúsculas, las pruebas verifican identidades estables y el hash exacto se calcula en un volumen que conserva la pareja. [Nota del PR #11](https://github.com/jhosepqr/Iglesia-Hub/blob/708b8c66/qa-fixtures/freeshow-real/README.md)
