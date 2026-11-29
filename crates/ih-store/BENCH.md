# `open_root`

Bench `open_root`. No suma dependencias. Arma 3000 `.show` con Unicode, tres slides y el `name` antes de `slides`, y 5 `.fsb` del tamaño del bench de `ih-model` (66 libros, 18 capítulos, 26 versículos). El texto es un ensayo, no una biblia publicada. Cada biblia tiene su id.

El proceso que mide no genera los archivos: así el `VmHWM` es el de la lectura. `open_root` corta en el primer `name` no vacío, así que las biblias no entran enteras al índice. Después se mide un `load_show` y un `load_bible`. En Windows el bench compila y imprime los tiempos; sin `/proc/self/status` el RSS sale `-`.

```text
cargo bench -p ih-store --bench open_root --locked
```

`open_root`: una pasada de calentamiento y después 21. La mediana es la muestra 11 de las 21 ya ordenadas. El p95 es la muestra 20 (`ceil(0.95 × 21) − 1`). El RSS de la apertura es `VmHWM` al terminar esas 21. El de la carga es el `VmHWM` después del `load_bible` e incluye el buffer del `.fsb`. `load_show` y `load_bible` son una sola toma, no 21.

Máquina: Linux 6.12.113+ x86_64, 4 vCPU, Intel Xeon bajo KVM, `MemTotal` 16 387 328 kB.

| | |
| --- | --- |
| Commit medido | `0f7e5202fc6ce27fbe94d5f2a57bd43a4ab3f5c8` |
| Shows | 3000 |
| Biblias | 5, de 5 426 815 bytes cada una |
| `open_root` mínima | 10.5 ms |
| `open_root` mediana | 10.7 ms |
| `open_root` p95 | 11.6 ms |
| `open_root` máxima | 13.2 ms |
| Un `load_show` | 0.2 ms |
| Un `load_bible` | 63.6 ms |
| RSS antes de abrir | 2 364 KiB |
| RSS pico de `open_root` | 5 556 KiB |
| RSS pico después de `load_bible` | 51 632 KiB |

No hay un corte de tiempo ni de RSS: estos números no deciden el diseño. La carga ya es lazy en ese commit. Este archivo no entra en el binario. La corrida de la tabla es `0f7e5202`. Una corrida posterior, si solo cambia este markdown, mide el mismo `open_root`.
