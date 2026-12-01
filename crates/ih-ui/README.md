# ih-ui

Consola nativa. El fundido y los faders no hablan con el motor.

La grilla sale de `ih-store`: el listado es liviano y `load_show` / `load_bible` corren fuera del hilo de UI. `src/mock.rs` queda para los tests del fundido. El contrato está en `docs/rust-migration/UI.md`, §10.

```bash
cargo run -p ih-ui
```

Click en una tarjeta: carga por id y, al llegar, previa. Mientras tanto la tarjeta dice «Cargando…». «Mandar a programa» copia la previa al programa, con un fundido de 300 ms (`FADE_MS` en `src/state.rs`). Un doble click carga y, al llegar, también manda. Flechas izquierda y derecha: diapositiva de la previa, sin pasar los bordes. «Negro/Limpiar»: el programa queda en negro, también con fundido. La previa no se funde. Arriba de la grilla, el banner cuenta los avisos de la carpeta. Una sección que no existe no es un error.

Con Ctrl+F o un clic en «Buscar por título o letra», enfoca el campo y escribe una frase y pulsa Enter o «Buscar». Esc vuelve al listado completo. Los resultados se abren en la previa igual que las demás tarjetas. La primera búsqueda de cada ventana prepara un índice SQLite temporal en segundo plano. Si cambian los archivos desde otra aplicación, vuelve a abrir la consola para incluir esos cambios.

Los faders se arrastran (0 silencio, 1 es 0 dB). Mute por canal. Si el mouse se suelta afuera, el próximo click suelta el fader. El medidor sigue una señal de mentira proporcional a los niveles que no están muteados. El tick es de 1 Hz (`METER_HZ`) y solo avisa si alguna barra se mueve al menos un píxel. A 30 Hz el present de la consola en el raster de software de `windows-latest` quedaba 87 puntos arriba de una ventana vacía avisada a la misma frecuencia. A 2 Hz una corrida todavía pasaba el margen de 10 puntos. Ese 1 Hz es el gate de CI (`docs/rust-migration/BUGS.md`, M21). En la Etapa 3, en la Iris Xe, vuelve a por lo menos 15 a 20 Hz (ideal 30). Si ahí también sale caro, no se baja la frecuencia. El header, el escenario y los faders están cacheados y no contienen al medidor: GPUI ensucia a los ancestros, y la raíz es un contenedor fino.

`--empty` abre una ventana vacía del mismo tamaño, sin pedir cuadros. `--muted` abre la consola con los tres canales muteados, así el medidor no se avisa. `--pulse` abre una ventana vacía que se avisa a la misma frecuencia del medidor. El job de Windows mide el CPU idle de las cuatro y cuenta los renders de la raíz.

```bash
IH_UI_SIZE=1600x900 cargo run -p ih-ui
cargo run -p ih-ui -- --size 1600x900
IH_UI_DATA=/ruta/FreeShow cargo run -p ih-ui
cargo run -p ih-ui -- --data /ruta/FreeShow
```

Sin `--data` ni `IH_UI_DATA`, abre el fixture `qa-fixtures/freeshow-real/FreeShow` si está en el repo.

```bash
cargo test -p ih-ui
```

Ese test no abre ventana. Cubre la selección, el fundido, los faders, el tamaño de ventana y la biblioteca (listado del fixture, carga por id, `Stale`, un BOM sin id y el banner). El pin de GPUI es `69e2130295c2649963eb639fc70b4f2ee8ea1624`.

En Windows el binario no abre consola. Si se cae, el panic queda en `%TEMP%\ih-ui-panic.log`. El CI mide el escritorio, abre la ventana en 0,0 con el tamaño que entra (1280×720 si cabe) y sube solo ese rectángulo como `ih-ui-screenshot`. Si el PNG es de un solo color, ese paso falla y el resto del job sigue.

## Proyección de texto

«Proyección» abre una ventana independiente. Puedes moverla a otra pantalla y usar F11 para alternar pantalla completa. «Mandar a programa» actualiza el texto proyectado y «Negro/Limpiar» vuelve a negro. Por ahora esta ventana presenta texto y aplica los cambios por corte.

## Proyectos y edición

«Proyectos» lista los proyectos de la carpeta FreeShow. Al abrir uno, la consola usa `ih-core` para recorrer sus ítems y diapositivas con las flechas o los botones Anterior y Siguiente. Seleccionar una tarjeta de la biblioteca vuelve a la vista individual. Los proyectos se cargan en memoria al abrirlos. Vuelve a abrir el proyecto para incorporar cambios externos o una edición guardada durante la sesión.

Al cargar una presentación desde la biblioteca, «Editar presentación» abre su título y sus fragmentos de texto en una ventana adicional. Ctrl+A selecciona el contenido del campo. Usa Anterior y Siguiente para cambiar de campo, Deshacer y Rehacer para recorrer el historial y Guardar o Ctrl+S para escribir. Guardar actualiza la biblioteca y la previa. El contenido que ya está en programa se cambia con un nuevo envío.

## Medios y control local

Usa **Abrir medio** en la barra superior para cargar uno o varios archivos
locales en la previa. Con varios archivos, usa ← y → o el control web para
recorrer la lista y envía cada medio a programa cuando corresponda. La lista
dura hasta que abres otra fuente. También puedes abrir un único archivo
`.m3u` o `.m3u8` en UTF-8 con rutas de medios por línea. Las rutas relativas
se resuelven desde la carpeta de la lista. Se respetan el orden y las
repeticiones. Con dos o más medios, **Guardar lista** crea un archivo M3U
o M3U8 nuevo. Usa rutas relativas para los medios bajo la carpeta de destino.

Los ítems de imagen se muestran en la previa y pasan a programa al enviarlos.
El video se decodifica una vez a 640×360 en segundo plano y se muestra en las
ventanas de proyección con la proporción original. Los clips de audio y la
pista de sonido de los videos usan FFmpeg y FFplay. Para detectar la pista de
video se utiliza FFprobe. El fader **Pista** y su botón de silencio ajustan
el sonido en vivo. El medidor estéreo muestra los picos después del fader. Los canales
**Micrófono** y **Ambiente** son demostrativos. Las rutas de las herramientas se pueden configurar con
`IH_FFMPEG`, `IH_FFPROBE` e `IH_FFPLAY`.

«Otra salida» abre otra ventana con el mismo programa y usa los mismos cuadros del video. Puedes moverlas manualmente a pantallas distintas. Todavía falta validar monitores físicos y DPI mixto en Windows.

Configura `IH_REMOTE_PORT=8765` al iniciar para habilitar el control en un navegador de la **misma computadora**. La consola indica la dirección local. Desde allí se pueden ver la previa y el programa y enviar los comandos Anterior, Siguiente, Enviar y Negro.

Al cargar una Biblia, «Consultar Biblia» abre una búsqueda por referencia completa o por texto. Haz clic en un resultado para enviarlo a la previa y usa «Mandar a programa» cuando quieras proyectarlo.

Para controlar la presentación desde un teléfono, configura también
`IH_REMOTE_BIND` con la IPv4 privada de la computadora (por ejemplo,
`192.168.1.20`). Conecta el teléfono a la misma red y usa **Copiar enlace de
control** en la consola. El enlace vale hasta que se cierre la aplicación.
Usa esta opción en una red de confianza. La conexión usa HTTP.

Con una carpeta de datos abierta, **Importar letra** convierte archivos TXT,
ChordPro, OpenLyrics XML o ProPresenter 4–6 en presentaciones nuevas dentro de
`Shows`. Para ProPresenter se importan las letras, el orden base y las
marcas de diapositivas deshabilitadas. Los arreglos de texto se guardan como
layouts adicionales en el `.show`. Tras cargar la presentación, usa **Orden de la previa** para elegir un arreglo.
La biblioteca se actualiza al terminar. La importación directa de una base
OpenLP sigue disponible en `ih-cli`.

**Elegir monitor** consulta las pantallas detectadas y abre una salida a
pantalla completa en la elegida. Cada salida sigue el programa de la consola.

**Copiar enlace de escenario** comparte una página de texto con el programa y
la previa para el equipo en escenario. En la red privada, ese enlace permite
consultar el estado y los mandos requieren su propio enlace. Si el control se
ejecuta solo en esta computadora, la página está en `/stage-display` de la
dirección que muestra la consola.

Para recibir comandos Open Sound Control desde otra aplicación en la misma
computadora, inicia la consola con `IH_OSC_PORT=8766`. Envía mensajes OSC
individuales sin argumentos a `127.0.0.1:8766` por UDP.

| Dirección | Acción |
| --- | --- |
| `/iglesia-hub/preview/previous` | Diapositiva anterior en la previa |
| `/iglesia-hub/preview/next` | Diapositiva siguiente en la previa |
| `/iglesia-hub/program/take` | Enviar la previa a programa |
| `/iglesia-hub/program/black` | Poner el programa en negro |

En Windows, conecta el controlador MIDI antes de iniciar la consola y
configura `IH_MIDI_INPUT=0` para abrir la primera entrada. Puedes indicar
otro índice. Si el índice no existe, la consola muestra las entradas
disponibles. Los mensajes son **Note On** con velocidad mayor que cero.

| Canal MIDI | Número de nota | Acción |
| --- | --- | --- |
| 1 | 0 | Avanzar en la previa |
| 1 | 1 | Retroceder en la previa |
| 1 | 5 | Enviar la previa a programa |
| 3 | 0 | Poner el programa en negro |
