# Iglesia Hub · Portable para Windows x64

Extrae el ZIP y abre `ih-ui.exe`. Usa **Agregar medios** para cargar un video, una imagen o una pista local. Para usar presentaciones y proyectos de FreeShow, ve a **Fuentes → Presentaciones → Vincular datos de FreeShow** y elige la carpeta que contiene `Shows`, `Bibles` y `Config`. Para la primera prueba con datos de FreeShow, usa una copia. También puedes pasar la ruta desde PowerShell.

Al pasar el puntero por el video de **Previa** aparecen los controles de reproducción y la línea de tiempo. La previa siempre es silenciosa. **Enviar en vivo** inicia el video desde el principio en Programa y abre la proyección a pantalla completa cuando detecta un solo monitor adicional. Si solo hay una pantalla, Programa se actualiza en la consola. Puedes elegir otro monitor o abrir una ventana de salida desde **Pantallas**.

En **Fuentes → Biblias** viene instalada la Reina-Valera 1909. Puedes abrir un archivo local FSB o un SQLite de MyBible, incluido `.SQLite3.gz`. La aplicación consulta los archivos locales en modo de solo lectura. [Origen de la Reina-Valera 1909](https://github.com/develop4God/bible_versions/blob/6abc60ede9177e6cbbdb1842b785e4edb1cafbec/es/RVR1909_es.SQLite3.gz)

Para presentar un PDF o una presentación `.ppt` o `.pptx`, usa **Agregar medios** y elige el archivo. Selecciona la página con **Anterior**, **Siguiente** o las flechas izquierda y derecha. **Enviar en vivo** proyecta la página preparada. PowerPoint requiere LibreOffice instalado y se presenta como páginas de PDF. Si LibreOffice está en una ubicación personalizada, configura `IH_SOFFICE` con la ruta a su ejecutable.

```powershell
.\ih-ui.exe --data "C:\Datos\FreeShow"
.\ih-cli.exe "C:\Datos\FreeShow" open ID_PROYECTO next snapshot
```

Para reproducir video o audio instala FFmpeg y FFprobe. Pon los ejecutables en `PATH` o configura sus rutas con `IH_FFMPEG` e `IH_FFPROBE`. FFprobe permite detectar el audio del video y consultar su duración. En Windows, la aplicación aplica el volumen en el búfer de salida del dispositivo. FFplay se usa como alternativa cuando esa salida falla al abrirse o cuando se configura `IH_FFPLAY`. La latencia audiovisual con equipo físico sigue pendiente de medir.

El ZIP es una compilación de prueba sin firma digital. Consulta `FUENTE.txt` para encontrar la revisión exacta del código y `LICENSE` para los términos de distribución. Iglesia Hub deriva de FreeShow, de ChurchApps y sus colaboradores.

El flujo de GitHub Actions también prepara un MSI x64 de prueba sin firma.
La [ejecución en Windows](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46506259237)
verificó la instalación, el arranque de la consola y la desinstalación.
Se instala para el usuario actual y agrega **Iglesia Hub** al menú Inicio.
La desinstalación retira los ejecutables y deja la carpeta de datos de
FreeShow en su ubicación original.

La consola recuerda la última carpeta de datos de FreeShow que vinculaste.
Puedes abrir otra para una sesión con `--data`, que tiene prioridad.

## Medir la latencia audiovisual con equipo físico

Desde la raíz del repositorio, genera una carpeta de datos de prueba y ábrela
con la consola empaquetada. El proyecto **Prueba audiovisual** contiene un
video con tres destellos y tres tonos que empiezan juntos en la fuente.

```powershell
$fixture = .\scripts\rust\make_windows_av_fixture.ps1
& "C:\Iglesia-Hub\ih-ui.exe" --data $fixture
```

1. Conecta dos pantallas y selecciona las salidas de proyección de la consola.
   Abre **Prueba audiovisual**, selecciona el clip y envíalo a programa.
2. Graba con una cámara que capture audio y al menos 60 cuadros por segundo.
   Encuadra ambas pantallas y coloca el micrófono cerca del altavoz para
   reducir el retraso del sonido por distancia.
3. En el editor de la grabación, anota el tiempo del primer cuadro blanco y
   el inicio del tono en la forma de onda para cada destello. Calcula
   `1000 × (tiempo del tono − tiempo del destello)` en milisegundos para
   cada pantalla. Un valor positivo indica que el sonido llegó después.
4. Repite tres veces. Registra la revisión de `FUENTE.txt`, la frecuencia de
   las pantallas, el dispositivo de audio y el mayor desfase absoluto. El
   plan apunta a menos de 40 ms. A 60 cuadros por segundo, la resolución
   temporal de la cámara es de unos 17 ms por cuadro.

Para comprobar la desconexión, abre una proyección con **Elegir monitor** en
cada pantalla. Mientras el clip está en programa, desconecta una pantalla
externa. La consola debe avisar y cerrar la salida asignada a esa pantalla.
La otra salida debe seguir mostrando el programa. Al reconectar la pantalla,
selecciónala de nuevo para reabrir su salida.

## Mediciones de arranque en CI

El resumen de GitHub Actions registra, para ZIP y MSI, el tiempo hasta
detectar la ventana principal y la memoria residente en ese momento. La
prueba usa un proyecto pequeño y consulta la ventana cada 50 ms. Compara
ejecuciones del mismo tipo de paquete. La carga sostenida en un culto y las
comparaciones con FreeShow requieren pruebas aparte.
