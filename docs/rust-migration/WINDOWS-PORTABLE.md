# Iglesia Hub · Portable para Windows x64

Extrae el ZIP y abre `ih-ui.exe`. En **Abrir carpeta**, elige la carpeta de datos de FreeShow que contiene `Shows`, `Bibles` y `Config`. Para probar la migración por primera vez, usa una copia de tus datos. También puedes pasar la ruta desde PowerShell.

```powershell
.\ih-ui.exe --data "C:\Datos\FreeShow"
.\ih-cli.exe "C:\Datos\FreeShow" open ID_PROYECTO next snapshot
```

La consola incluye edición, consulta bíblica y proyección de texto e imágenes. Para reproducir video o pistas de audio, instala FFmpeg y sus herramientas
FFprobe y FFplay. Pon los ejecutables en `PATH` o configura `IH_FFMPEG`,
`IH_FFPROBE` e `IH_FFPLAY` con sus rutas. Los videos con pista de audio
detectada comparten la lectura de FFmpeg para proyección y sonido. Si FFprobe
no está disponible, el video se reproduce en silencio. La latencia entre
la pantalla y el dispositivo de audio está pendiente de medir en Windows.

El ZIP es una compilación de prueba sin firma digital. Consulta `FUENTE.txt` para encontrar la revisión exacta del código y `LICENSE` para los términos de distribución. Iglesia Hub deriva de FreeShow, de ChurchApps y sus colaboradores.

El flujo de GitHub Actions también prepara un MSI x64 de prueba sin firma.
La [ejecución en Windows](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46506259237)
verificó la instalación, el arranque de la consola y la desinstalación.
Se instala para el usuario actual y agrega **Iglesia Hub** al menú Inicio.
La desinstalación retira los ejecutables y deja la carpeta de datos de
FreeShow en su ubicación original.

La consola recuerda la última carpeta que elegiste con **Abrir carpeta**.
Puedes abrir otra para una sesión con `--data`, que tiene prioridad.
