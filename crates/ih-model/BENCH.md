# `parse_bible`

Bench `bible_parse`. No suma dependencias. Arma un `.fsb` determinista con la forma de FreeShow: `books` / `chapters` / `verses`. 66 libros, 18 capítulos por libro, 26 versículos por capítulo (30 888). El texto es un ensayo con Unicode, no una biblia publicada.

```text
cargo bench -p ih-model --bench bible_parse --locked
```

Una pasada de calentamiento y después 21. La mediana es la muestra 11 de las 21 ya ordenadas. El p95 es la muestra 20 (`ceil(0.95 × 21) − 1`). El RSS pico es `VmHWM` en `/proc/self/status` al terminar e incluye el buffer del archivo.

Máquina: Linux 6.12.113+ x86_64, 4 vCPU, Intel Xeon bajo KVM, `MemTotal` 16 387 328 kB.

| | |
| --- | --- |
| Commit medido | `04a2d4c721068c0f2b5c1a844040f7a610787b0c` |
| Archivo | 5 426 804 bytes |
| Versículos leídos | 30 888, 0 diagnósticos |
| Primera | 62.2 ms |
| Mediana | 44.3 ms |
| p95 | 44.8 ms |
| Mín / máx | 44.0 ms / 52.1 ms |
| RSS antes de parsear | 7 700 KiB |
| RSS pico | 48 320 KiB |

Queda debajo de 300 ms. El parser no se tocó para bajar este tiempo. Este archivo no entra en el binario. La corrida de la tabla es `04a2d4c7`, que ya incluye el bench y el diagnóstico de M19. Una corrida posterior, si solo cambia este markdown, mide el mismo `parse_bible`.
