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

Si el buffer se llena, se descarta y se trata como `RecvError::Lagged`: se tira el estado derivado y se pide otro snapshot. Un solo snapshot en vuelo. Sin el tope, un productor rápido de hechos chicos puede crecer el buffer sin límite mientras la UI espera el oneshot.

## M4. `EngineError::Busy` no es el archivo bloqueado

`EngineError::Busy` es la cola de comandos llena (`TrySendError::Full`). Lo muestra el banner «Motor ocupado. No se aplicó. Tocá de nuevo.» en un comando discreto.

`StoreError::Busy` y `StoreError::SharingViolation` son el archivo tomado por otro proceso (ARCHITECTURE §12, `FILE_SHARE_DELETE` y el reintento del rename). La UI los muestra como «el archivo está en uso». No se reintentan como si la cola estuviera llena, y no se unifican con `EngineError::Busy` en un solo variant.
