# Motor de presentaciones

Esta primera etapa abre y lista las diapositivas de un show desde `ih-store`.
Mantiene la selección del operador y la posición de Programa dentro de un actor.
El perfil probado es una salida de texto con estilo predeterminado y sin proyecto.
La ruta de Programa incluye el primer slide habilitado, avance, retroceso y
el comportamiento de los extremos. Las pantallas físicas, el render, las acciones
y los perfiles de salida pertenecen a las etapas siguientes.

## Paridad con FreeShow

[Las funciones de origen](src/lib.rs) se tomaron de FreeShow
`c8ec93aee774b27b5e74c63346296581efed1bdd`. Para regenerar la referencia
desde la raíz del repositorio, con las dependencias de Node instaladas:

```sh
node crates/ih-core/tests/fixtures/freeshow-show-oracle.cjs > /tmp/ih-freeshow-show.json
diff -u crates/ih-core/tests/fixtures/show.json /tmp/ih-freeshow-show.json
```

El script ejecuta las funciones TypeScript originales de carga, selección,
layout, navegación y actualización de la salida sobre los archivos de QA.
Configura una salida en memoria y aísla efectos de interfaz, medios,
telemetría y temporizadores. Rust compara con el JSON versionado, comprueba
las versiones de los eventos y verifica el hash de los archivos antes
y después. La prueba Rust funciona sin Node.
