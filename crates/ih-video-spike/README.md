# ih-video-spike

Spike de la Etapa de video. No es el binario de producto y no habla con el motor.

Decodifica un clip H.264 sintético (barras de color y un cuadrado que se mueve) y lo muestra en una ventana GPUI. El clip se genera al arrancar: no hay un archivo de video en el repo.

```bash
cargo run -p ih-video-spike
cargo run -p ih-video-spike -- --seconds 10 --report target/ih-video-spike.json
cargo run -p ih-video-spike -- --self-test --clip-frames 4
```

`--self-test` codifica y decodifica sin abrir ventana. Sirve para medir el codec. La subida al atlas se mide solo con la ventana. En CI esa ventana es un build `--release`: en debug la conversión YUV→BGRA no llega a 30 fps y el número no sirve.

El buzón está en `src/mailbox.rs`. Es un lugar solo: el decoder pisa y la ventana toma el más nuevo sin esperar. Cuando exista el slot de Backend, se reemplaza ese módulo.
