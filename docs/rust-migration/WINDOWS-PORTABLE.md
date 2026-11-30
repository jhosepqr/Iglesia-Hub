# Iglesia Hub · Portable para Windows x64

Extrae el ZIP y abre `ih-ui.exe`. En **Abrir carpeta**, elige la carpeta de datos de FreeShow que contiene `Shows`, `Bibles` y `Config`. Para probar la migración por primera vez, usa una copia de tus datos. También puedes pasar la ruta desde PowerShell.

```powershell
.\ih-ui.exe --data "C:\Datos\FreeShow"
.\ih-cli.exe "C:\Datos\FreeShow" open ID_PROYECTO next snapshot
```

La consola incluye edición, consulta bíblica y proyección de texto e imágenes. Para reproducir video o pistas de audio, instala FFmpeg y FFplay por separado y pon sus ejecutables en `PATH`, o apunta `IH_FFMPEG` e `IH_FFPLAY` a los ejecutables. El video se proyecta sin audio sincronizado.

El ZIP es una compilación de prueba sin firma digital. Consulta `FUENTE.txt` para encontrar la revisión exacta del código y `LICENSE` para los términos de distribución. Iglesia Hub deriva de FreeShow, de ChurchApps y sus colaboradores.

El flujo de GitHub Actions también prepara un MSI x64 de prueba sin firma.
La [ejecución en Windows](https://github.com/jhosepqr/Iglesia-Hub/actions/runs/46506259237)
verificó la instalación, el arranque de la consola y la desinstalación.
Se instala para el usuario actual y agrega **Iglesia Hub** al menú Inicio.
La desinstalación retira los ejecutables y deja la carpeta de datos de
FreeShow en su ubicación original.

La consola recuerda la última carpeta que elegiste con **Abrir carpeta**.
Puedes abrir otra para una sesión con `--data`, que tiene prioridad.
