Requisitos: bajá los tres zip sin compilar nada (GPUI, Slint por software y Slint por GPU) desde los artifacts de abajo. Vencen el 26/02/2027 (`expires_at` 2027-02-26T22:37:40Z en los tres). Si ya vencieron, regeneralos con un N que no se haya usado: `git fetch origin && git tag spike-ui-rebuild-N origin/rust/0-ui-spike-gpui && git push origin spike-ui-rebuild-N`. Ese comando tagea el head de `rust/0-ui-spike-gpui`, el commit que tiene `on: push: tags`. El workflow hace checkout fijo de `17a969c8` y sube los tres zip. Si el tag apunta a `17a969c8`, GitHub no arranca el run. Alternativa por CLI: `gh workflow run spike-gpui-windows.yml --ref rust/0-ui-spike-gpui -f ref=spike-ui-17a969c8` y el mismo comando con `spike-slint-windows.yml`. Re-run del run viejo no regenera: GitHub solo lo permite hasta 30 días después. La Parte B necesita un monitor externo, o la escala de Windows distinta en el segundo monitor.

# Checklist de Windows para Antony

Notebook Dell, Windows 11 Pro, Intel Iris Xe, sin pantalla táctil. Si no hay monitor externo, hacé la Parte A y la Parte C, y en la Parte B escribí «sin monitor». Son unos 15 minutos. Para C2 reiniciá antes de cada exe: abrir uno calienta las DLL de D3D/DXGI del siguiente, así que un solo reinicio no alcanza para los tres.

Cada zip trae un solo exe. Doble clic, sin flags. La ventana tiene que mostrar estos seis datos: toolkit, renderer, escala, DPI, px lógicos y px físicos. No muestra el hash del build. En «Ref del run» se anota el commit compilado, que es `17a969c8`. La fuente es el resumen del run: el paso que escribe `git rev-parse HEAD`. El mismo hash está en el log del paso de checkout (`HEAD is now at 17a969c`). No es el hash que muestra la página del run: en un dispatch o en un tag, esa página muestra el head de la rama (`bd7b8ddd`/`639b949`). Copiá escala, DPI y px a la tabla. El botón «Pantalla completa» entra y sale.

| Zip | Exe | Qué tiene que decir el renderer |
| --- | --- | --- |
| `iglesia-hub-gpui` | `iglesia-hub-gpui.exe` | D3D11 |
| `iglesia-hub-slint-software` | `iglesia-hub-slint-software.exe` | software |
| `iglesia-hub-slint-gpu` | `iglesia-hub-slint-gpu.exe` | femtovg |

## Dónde bajarlos

Commit del spike: `17a969c8`, rama `rust/0-ui-spike-gpui`. rustc 1.100.1 y edition 2024. El aviso de GPU está desde `39ceccd6`. En cada run, sección Artifacts, bajá el zip con ese nombre.

| Toolkit | Artifact | Run | Descarga del zip |
| --- | --- | --- | --- |
| GPUI | `iglesia-hub-gpui` | [46197602923](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46197602923) | [zip](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46197602923/artifacts/15284881390) |
| Slint software | `iglesia-hub-slint-software` | [46197602890](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46197602890) | [zip](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46197602890/artifacts/15284492505) |
| Slint GPU | `iglesia-hub-slint-gpu` | [46197602890](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46197602890) | [zip](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46197602890/artifacts/15285080439) |

## Cómo cambiar la escala

Configuración → Sistema → Pantalla → Escala. Cambiala con la app abierta y mirá la línea «Escala» de la ventana. 125 % tiene que leerse cerca de `1.25` y 120 DPI. 150 % cerca de `1.50` y 144 DPI.

## Parte A. Solo la pantalla de la notebook

Hacela con los tres exe. Cerrá uno antes de abrir el otro.

### A1. Escala al 125 %

Dejá la notebook en 125 % y abrí el exe.

Pasa: el texto se ve nítido, no borroso; los seis datos y el botón entran enteros, el layout no se corta; la ventana sigue en la pantalla de la notebook; el proceso no crashea. Anotá escala, DPI, lógicos y físicos.

No pasa: texto lavado, una línea cortada, la ventana se va a un monitor que no está, o el proceso desaparece solo.

### A2. Escala al 150 %

Pasá a 150 % con la app todavía abierta.

Pasa: la línea «Escala» cambia al valor nuevo sin reiniciar la app; el texto sigue nítido; el layout no se corta; no crashea.

No pasa: los números quedan en el valor viejo, el texto se ve estirado, o hay que cerrar y abrir para que cambie.

### A3. Cambiar la escala con la app abierta

Volvé a 125 % con la app abierta, y después otra vez a 150 %.

Pasa: cada cambio se lee en la ventana en el momento, y la ventana vuelve a dibujarse en la pantalla principal.

No pasa: se congela, queda en negro, o los px lógicos y físicos dejan de ser coherentes (físicos ≈ lógicos × escala).

### A4. Pantalla completa, entrar y salir

Tocá «Pantalla completa» y después salí.

Pasa: entra a pantalla completa en la notebook y, al salir, vuelve a una ventana en la pantalla principal. El texto sigue legible. No crashea.

No pasa: no entra, no sale, queda en negro, o al salir la ventana no está.

## Parte B. Solo si hay monitor externo

Si no hay segundo monitor, o los dos están a la misma escala, esta parte no se corre. Anotá «sin monitor» en las cuatro filas. La Parte B pide un monitor externo con la escala de Windows distinta a la de la notebook (por ejemplo notebook 125 % y externo 100 %, o notebook 100 % y externo 150 %).

### B1. DPI mixto

Abrí el exe en la notebook y pasalo al monitor externo.

Pasa: en cada monitor el texto se ve nítido, la línea «Escala» coincide con la escala de ese monitor, y el layout no se corta.

No pasa: en uno de los dos el texto sale borroso, o la escala que muestra la ventana no cambia al cruzar.

### B2. Mover la ventana entre monitores

Arrastrala de la notebook al externo y de vuelta, despacio.

Pasa: no se deforma, no crashea, y al soltarla queda en el monitor donde la soltaste.

No pasa: salta sola a la pantalla principal, se estira, o el proceso se cierra.

### B3. Pantalla completa en el segundo monitor

Dejá la ventana en el monitor externo y tocá «Pantalla completa». Después salí.

Pasa: la pantalla completa cubre el monitor externo, no la notebook. Al salir, la ventana vuelve a verse (en el externo o en la pantalla principal) y no crashea. Este spike no tiene salida de proyector: la fila es la ventana del exe, no un swapchain.

No pasa: la pantalla completa cae en la notebook, o al salir la ventana desaparece.

### B4. Desenchufar y volver a enchufar, con la app abierta

Con la ventana en el monitor externo, desenchufá el cable. Esperá unos segundos. Volvé a enchufarlo.

Pasa: al desenchufar, la ventana vuelve a la pantalla principal y el proceso sigue. Al enchufar de nuevo, no crashea y se puede mover otra vez. No queda un proceso colgado si cerrás la ventana.

No pasa: pantalla negra, el proceso desaparece, o al enchufar la ventana no vuelve.

## Parte C. Los tres exe

### C1. RAM en reposo

Abrí el exe, no lo toques, y a los 30 s mirá el Administrador de tareas, columna Memoria, la fila de ese proceso. Anotá el número en MB. Cerrá el exe antes del siguiente.

Referencia de producto: menos de 300 MB. Anotá el número igual si se pasa: la planilla no redondea.

Pasa: el proceso está en la lista, el número se puede leer, y al cerrar la ventana la fila desaparece.

No pasa: no aparece el proceso, la columna no se puede leer, o al cerrar la ventana el proceso sigue.

### C2. Arranque en frío

Antes de cronometrar ese exe: clic derecho al zip → Propiedades → Desbloquear, extraé, y abrilo una vez para pasar el aviso de SmartScreen. El exe no está firmado y ese aviso mete segundos que no son el arranque. Reiniciá la PC. Cronometrá desde el doble clic hasta que la ventana es usable (se leen los seis datos y el botón responde). Anotá los segundos. Cerrá y reiniciá otra vez antes del exe siguiente.

Referencia: menos de 1,5 s, junto con los menos de 300 MB de C1. El `--self-test` de CI no cuenta: no abre ventana.

Pasa: la ventana queda usable y anotaste los segundos, después del desbloqueo y de un reinicio de esa medición.

No pasa: no llega a mostrar los seis datos, o hace falta un flag para que abra. Si el tiempo incluye el cartel de SmartScreen, la medición no sirve: desbloqueá y medí de nuevo después de reiniciar.

### C3. Sin GPU, o falla de Direct3D 11

La forma simple es escritorio remoto. Desde otra PC abrí «Conexión a Escritorio remoto», entrá a esta notebook y abrí cada exe ahí. Una sesión remota suele no ver la Iris Xe.

Windows no tiene un interruptor para obligar a un programa a usar WARP si el programa elige el adaptador solo. GPUI pide Direct3D 11. Slint GPU pide OpenGL (femtovg). Si ese dispositivo no abre, el criterio es el de abajo. No hace falta instalar el SDK ni tocar el registro.

Pasa, cualquiera de estas dos: la ventana abre y el renderer que muestra es un respaldo (en Slint software, `software` ya es el respaldo), o aparece un cuadro que se puede leer, con el texto «No se pudo abrir la GPU», y al cerrar el cuadro el programa sale. En el Administrador de tareas el proceso no queda.

N/A: la ventana abre y el renderer sigue siendo el de hardware. GPUI dice `D3D11` con la Iris Xe, o Slint GPU dice `femtovg` en la GPU real. En Windows 11 el escritorio remoto puede usar el adaptador de hardware («Usar el adaptador gráfico de hardware para todas las sesiones de Escritorio remoto»). Eso no probó el respaldo: anotá N/A, no PASA.

No pasa: un texto de panic, la ventana se cierra sin ningún aviso, o el proceso se cuelga y hay que matarlo.

## Pendiente. Medidor en la Iris Xe (M21)

`METER_HZ` del prototipo `crates/ih-ui` está en 1 Hz solo para el gate de CI. En `windows-latest` WARP rasteriza en CPU y una ventana vacía a 30 Hz ya costaba 51,6 % de un núcleo. Antes de cerrar la Etapa 3, en esta notebook, el medidor vuelve a por lo menos 15 a 20 Hz (ideal 30). Se mide la misma tabla: (a) ventana vacía, (b) consola muteada, (c) medidor vivo y (d) ventana vacía con notify a esa misma frecuencia. (c) puede quedar como mucho 10 puntos arriba de (d). Si ahí también sale caro, se ataca con redibujo parcial o entendiendo el costo por cuadro de GPUI. No se baja la frecuencia para entrar en el margen.

## Planilla

Completá PASA o NO PASA. En C3 también puede ser N/A. En C1 el número en MB. En C2 los segundos. En A1 y A2, la escala que muestra la ventana. En «Ref del run», el commit compilado, que es `17a969c8`. La fuente es el resumen del run: el paso que escribe `git rev-parse HEAD`. El mismo hash está en el log del paso de checkout (`HEAD is now at 17a969c`). No es el hash de la página del run: en un dispatch o en un tag esa página muestra el head de la rama (`bd7b8ddd`/`639b949`).

| Paso | GPUI | Slint software | Slint GPU |
| --- | --- | --- | --- |
| Ref del run | | | |
| A1 125 % | | | |
| A2 150 % | | | |
| A3 escala con la app abierta | | | |
| A4 pantalla completa, entrar y salir | | | |
| B1 DPI mixto | | | |
| B2 mover entre monitores | | | |
| B3 pantalla completa en el segundo | | | |
| B4 desenchufar y enchufar | | | |
| C1 RAM a los 30 s (MB) | | | |
| C2 arranque en frío (s) | | | |
| C3 sin GPU o fallo de D3D11 | | | |
