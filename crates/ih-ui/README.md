# ih-ui

Prototipo de la consola nativa. No habla con el motor.

Los shows de `src/mock.rs` imitan la forma de `Show`, `Slide`, `Layout` y `Meta` de `ih-model` (rama `rust/1-model-show`). Cuando entre ese PR se reemplazan por `ih_model::*`. No hay valores `Raw` ni `Lenient`. Las letras son de prueba, con tildes y eñe.

```bash
cargo run -p ih-ui
```

Click en una tarjeta: previa. «Mandar a programa» o doble click: copia la previa al programa. Flechas izquierda y derecha: diapositiva de la previa, sin pasar los bordes. «Negro/Limpiar»: el programa queda en negro.

```bash
cargo test -p ih-ui
```

Ese test no abre ventana. El pin de GPUI es `69e2130295c2649963eb639fc70b4f2ee8ea1624`.
