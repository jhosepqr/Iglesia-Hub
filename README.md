# Iglesia Hub

Iglesia Hub es una aplicación de código abierto para preparar y proyectar letras, textos bíblicos y medios durante cultos y otros eventos. El proyecto deriva de [FreeShow](https://github.com/ChurchApps/FreeShow), desarrollado por ChurchApps y su comunidad.

## Estado del proyecto

La aplicación de escritorio en `main` usa Electron, TypeScript y Svelte.
El [plan de migración](docs/rust-migration/PLAN.md) está en `rust-migration`.
La rama `rust/4-portable-windows` reúne los cambios de Rust que aguardaban
integración al actualizar esta guía.

| Hito | Estado en la rama de trabajo |
| --- | --- |
| Biblioteca y búsqueda por título o letra | Lectura de carpetas FreeShow e índice SQLite |
| Consola nativa GPUI | Proyectos, vista previa, programa, editor y consulta bíblica |
| Importación | TXT, ChordPro, OpenLyrics y letras de ProPresenter 4–6 desde la consola. Letras de las bases OpenLP y EasyWorship desde la CLI |
| Proyección y reproducción | Texto, imágenes y varias ventanas de salida con selector de monitor. Video con audio integrado, fader y medidor estéreo, pistas independientes y listas temporales de medios |
| Control web | Mandos y vista de escenario. Acceso opcional desde la red privada con enlaces por sesión. OSC local y MIDI básico en Windows |
| Windows x64 | ZIP portable y MSI de prueba verificados en GitHub Actions, con instalación, arranque y desinstalación del MSI |
| Paridad y lanzamiento | Pendientes las pruebas con monitores físicos, la medición de latencia audiovisual en Windows, las integraciones externas y las mediciones frente a FreeShow |

Consulta [el estado de verificación por etapa](docs/rust-migration/PLAN.md#estado-de-la-rama-de-trabajo).

La sección **Languages** de GitHub usa el tamaño de los archivos de la rama
predeterminada. Los hitos de la tabla reflejan el avance funcional.

### Probar la consola Rust

Descarga el ZIP de una ejecución exitosa del
[workflow para Windows](https://github.com/jhosepqr/Iglesia-Hub/actions/workflows/rust-portable-windows.yml)
y sigue la [guía de instalación](docs/rust-migration/WINDOWS-PORTABLE.md).
Las instrucciones para compilar están en la [guía del workspace](crates/README.md).

## Desarrollo de la aplicación actual

Necesitas Node.js 22.12 o superior, Python 3.12 con `setuptools` y las herramientas de compilación nativa de tu sistema. En Windows, instala la carga de trabajo **Desarrollo para el escritorio con C++** de Visual Studio y el SDK de Windows 10. En Linux, instala `libfontconfig1-dev`. El [workflow de CI](.github/workflows/ci.yml) detalla las bibliotecas adicionales del entorno de pruebas.

Desde la raíz del repositorio:

```bash
npm ci
npm start
```

Para ejecutar las pruebas unitarias:

```bash
npm run test:unit
```

Los errores y las propuestas para Iglesia Hub se pueden registrar en [Issues](https://github.com/jhosepqr/Iglesia-Hub/issues).

## Licencia y créditos

Iglesia Hub conserva la [licencia GPL-3.0](LICENSE). El código y la aplicación original provienen de [FreeShow](https://github.com/ChurchApps/FreeShow), de ChurchApps y sus colaboradores.
