# ih-ui

Prototipo de la consola nativa. No habla con el motor.

Los shows de `src/mock.rs` imitan la forma de `Show`, `Slide`, `Layout` y `Meta` de `ih-model`, sin depender de ese crate. Se reemplazan por `ih_model::*` cuando se conecte el motor. No hay valores `Raw` ni `Lenient`. Las letras son de prueba, con tildes y eñe.

```bash
cargo run -p ih-ui
```

Click en una tarjeta: previa. «Mandar a programa» o doble click: copia la previa al programa, con un fundido de 300 ms (`FADE_MS` en `src/state.rs`). Flechas izquierda y derecha: diapositiva de la previa, sin pasar los bordes. «Negro/Limpiar»: el programa queda en negro, también con fundido. La previa no se funde.

Los faders se arrastran (0 silencio, 1 es 0 dB). Mute por canal. Si el mouse se suelta afuera, el próximo click suelta el fader. El medidor sigue una señal de mentira proporcional a los niveles que no están muteados. El tick es de 1 Hz (`METER_HZ`) y solo avisa si alguna barra se mueve al menos un píxel. A 30 Hz el present de la consola en el raster de software de `windows-latest` quedaba 87 puntos arriba de una ventana vacía avisada a la misma frecuencia. A 2 Hz una corrida todavía pasaba el margen de 10 puntos. Ese 1 Hz es el gate de CI (`docs/rust-migration/BUGS.md`, M21). En la Etapa 3, en la Iris Xe, vuelve a por lo menos 15 a 20 Hz (ideal 30). Si ahí también sale caro, no se baja la frecuencia. El header, el escenario y los faders están cacheados y no contienen al medidor: GPUI ensucia a los ancestros, y la raíz es un contenedor fino.

`--empty` abre una ventana vacía del mismo tamaño, sin pedir cuadros. `--muted` abre la consola con los tres canales muteados, así el medidor no se avisa. `--pulse` abre una ventana vacía que se avisa a la misma frecuencia del medidor. El job de Windows mide el CPU idle de las cuatro y cuenta los renders de la raíz.

```bash
IH_UI_SIZE=1600x900 cargo run -p ih-ui
cargo run -p ih-ui -- --size 1600x900
```

```bash
cargo test -p ih-ui
```

Ese test no abre ventana. Cubre la selección, el fundido, los faders y el tamaño de ventana. El pin de GPUI es `69e2130295c2649963eb639fc70b4f2ee8ea1624`.

En Windows el binario no abre consola. Si se cae, el panic queda en `%TEMP%\ih-ui-panic.log`. El CI mide el escritorio, abre la ventana en 0,0 con el tamaño que entra (1280×720 si cabe) y sube solo ese rectángulo como `ih-ui-screenshot`. Si el PNG es de un solo color, ese paso falla y el resto del job sigue.
