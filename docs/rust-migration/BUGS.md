# Bugs y decisiones chicas que no bloquean la Etapa 0

Salen de la revisión de [UI.md](./UI.md) en el PR #3. No cambian el contrato del actor. Cada ítem nombra cuándo hay que cerrarlo.

## M1. La consola quieta no puede pedir un cuadro por frame

`request_animation_frame` en cada cuadro mantiene despierta la UI aunque no cambie nada. La notebook de referencia es un i5 con Iris Xe. En producto, la vista se despierta cuando cambia el `generation` del slot de frame o de medidor, o con un tick del motor.

Criterio de la Etapa 3, junto con la meta de RAM del plan (menos de 300 MB). El spike de GPUI sigue pidiendo el cuadro siguiente: el video de prueba tiene que moverse, y esa rama no es el binario de producto.

## M2. Quién es dueño del event loop de las salidas

GPUI se queda con el loop de la plataforma en el hilo principal. Si `ih-output` abre ventanas con winit en ese mismo hilo, en Windows el proceso se cuelga. Hay que decidirlo antes de `rust/3-*`.

Las dos opciones que quedan abiertas:

- Las salidas son ventanas de GPUI, y `ih-output` no crea un event loop propio.
- `ih-output` abre sus ventanas en otro hilo, con `EventLoopBuilderExtWindows::with_any_thread`.

Mezclar los dos loops en el hilo principal no es una opción.

## M3. Tope del buffer de eventos anterior al snapshot

`UI.md` §3.3 acumula los eventos que llegan antes del primer snapshot, y también los que llegan mientras el oneshot sigue abierto. Ese buffer tiene el tope de la capacidad del broadcast (el ejemplo de ARCHITECTURE es 64).

Si el buffer se llena, se descarta y se trata como `RecvError::Lagged`: se tira el estado derivado y se pide otro snapshot. Un solo snapshot en vuelo. Sin el tope, un productor rápido de hechos chicos puede crecer el buffer sin límite mientras la UI espera el oneshot. El test es `pre_snapshot_buffer_is_bounded`. El spike todavía hace `buffered.push` sin tope.

## M4. `EngineError::Busy` no es el archivo bloqueado

`EngineError::Busy` es la cola de comandos llena (`TrySendError::Full` adentro del handle; afuera solo `EngineError`). En un comando discreto lo muestra el banner «Motor ocupado. No se aplicó. Tocá de nuevo.». En `ShowSave` agenda un reintento con backoff del estado más nuevo (`UI.md` §3.5).

`StoreError::SharingViolation` es el archivo bloqueado (ARCHITECTURE §12, `FILE_SHARE_DELETE` y el reintento del rename). La UI lo muestra como «El archivo está en uso.». `Conflict` es otro banner. `Superseded` es un estado normal, no un error.

## M5. Sin GPU, el aviso tiene que ser legible

En el commit `392ce7fe`, QA abrió `ih-app` en esta VM sin un ICD de Vulkan usable. El proceso se caía con `NoSupportedDeviceFound` (`blade-graphics` 0.7.1, `vulkan/init.rs`). Desde `39ceccd6` el spike atrapa ese fallo, muestra un aviso y sale con código 1. En Windows el aviso es un `MessageBox`. El camino de Direct3D 11 de la notebook se confirma en la Parte C de [WINDOWS-CHECKLIST.md](./WINDOWS-CHECKLIST.md): si no abre, el cuadro se lee y el proceso no queda colgado. Esa parte todavía no se corrió.

## N8. En la Etapa 2 el rename no reencamina el save

`UI.md` §3.1 y §3.5 copian ARCHITECTURE §12 en `11727d3`: `ShowRename` reencamina un `ShowSave` pendiente a la ruta nueva, o ese save sale `Superseded`, y el corte de `version` es por ruta.

Lo acordado para la Etapa 2 es otro. El rename sube la `version`. El pendiente sale `Superseded` sin reencaminar. El corte de versión va por `ShowId`, no por ruta. Si el corte queda por ruta, después del rename la ruta nueva arranca sin historial y un save viejo reintentado entra.

`rust/2-core-shows` no implementa el reencaminado al pie de la letra. Cuando se corrija ARCHITECTURE, las frases de `UI.md` cambian en el mismo PR. Hasta entonces el texto de `UI.md` sigue a `11727d3` y esta nota es la que manda para la Etapa 2.
