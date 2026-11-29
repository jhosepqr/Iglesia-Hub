# `parse_bible`

Bench `bible_parse`. No suma dependencias. Arma un `.fsb` determinista con la forma de FreeShow: `books` / `chapters` / `verses`. 66 libros, 18 capítulos por libro, 26 versículos por capítulo (30 888). El texto es un ensayo con Unicode, no una biblia publicada.

```text
cargo bench -p ih-model --bench bible_parse --locked
```

Una pasada de calentamiento y después 21. La mediana es la muestra 11 de las 21 ya ordenadas. El p95 es la muestra 20 (`ceil(0.95 × 21) − 1`). El RSS pico es `VmHWM` en `/proc/self/status` al terminar e incluye el buffer del archivo.

Máquina: Linux 6.12.113+ x86_64, 4 vCPU, Intel Xeon bajo KVM, `MemTotal` 16 387 328 kB.

| | |
| --- | --- |
| Commit del código | `cd31f2158b4371141de29cb7d2ee52cddee347f1` |
| Archivo | 5 426 804 bytes |
| Versículos leídos | 30 888, 0 diagnósticos |
| Primera | 59.4 ms |
| Mediana | 43.9 ms |
| p95 | 45.4 ms |
| Mín / máx | 43.6 ms / 51.5 ms |
| RSS antes de parsear | 7 588 KiB |
| RSS pico | 48 256 KiB |

Queda debajo de 300 ms. El parser no se tocó para bajar este tiempo. Este archivo no entra en el binario: la corrida sobre el commit que lo agrega mide el mismo `parse_bible`.
