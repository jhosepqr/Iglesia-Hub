# Iglesia Hub

Iglesia Hub es una aplicación de código abierto para preparar y proyectar letras, textos bíblicos y medios durante cultos y otros eventos. El proyecto deriva de [FreeShow](https://github.com/ChurchApps/FreeShow), desarrollado por ChurchApps y su comunidad.

## Estado del proyecto

La aplicación de escritorio en `main` usa Electron, TypeScript y Svelte. La migración a Rust se desarrolla en la rama [`rust-migration`](https://github.com/jhosepqr/Iglesia-Hub/tree/rust-migration), con la meta de abrir los datos existentes de FreeShow sin perder información.

| Hito | Estado |
| --- | --- |
| Workspace de Rust, CI y modelos de presentaciones, biblias, proyectos y ajustes | Integrados en `rust-migration` |
| Prototipo de la consola en GPUI | Integrado en `rust-migration` |
| Lectura de carpetas de FreeShow y biblioteca conectada a la consola | Probadas juntas en Linux. Integración en revisión |
| Índice SQLite y validación de la biblioteca en Windows | Pendientes |
| Motor de edición, guardado y avance de diapositivas | Pendiente |

El [plan de migración](https://github.com/jhosepqr/Iglesia-Hub/blob/rust-migration/docs/rust-migration/PLAN.md) define los hitos hasta llegar a la paridad con FreeShow. La barra **Languages** de GitHub mide el tamaño del código por lenguaje en la rama predeterminada. El avance funcional se registra en los hitos del plan.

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
