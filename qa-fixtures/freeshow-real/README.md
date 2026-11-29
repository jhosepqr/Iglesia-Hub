# Carpeta real de FreeShow — procedencia

Fixture generado por la aplicación FreeShow original (opción A: Electron headless).
No es un fixture escrito a mano. La raíz de datos es el directorio `FreeShow/`
de este tarball. `origen/` y este README no forman parte de esa raíz.

## Commits

- FreeShow (rama `main`): `c8ec93aee774b27b5e74c63346296581efed1bdd` ("macadam fix").
  Worktree aparte en `/tmp/freeshow-main` (`git fetch origin main`).
- ih-store (rama `rust/1-store-read`): `902871806dfbd0e58eb18df3df3ff9293f6ac135`
  (`git rev-parse HEAD`). No se modificó código de producto.

## Versiones

- Node v22.23.4, npm 10.9.9
- FreeShow 1.6.8-beta.4 (package.json de main)
- Electron 45.1.0
- Vite 4.5.14
- rustc 1.100.1 para la sonda local (fuera del repo, no commiteada)

## Cómo se generó (opción A)

```
git fetch origin main
git worktree add --detach /tmp/freeshow-main c8ec93aee774b27b5e74c63346296581efed1bdd
cd /tmp/freeshow-main
npm ci --ignore-scripts --no-audit --no-fund
node node_modules/electron/install.js
npx electron-rebuild -f -o better-sqlite3
npx tsc --p config/typescript/tsconfig.electron.json
npx vite --config vite.config.mjs

HOME=/tmp/fs-home XDG_CONFIG_HOME=/tmp/fs-home/.config FS_LINUX_VAAPI=0 \
NODE_ENV=development \
xvfb-run -a -s "-screen 0 1400x900x24" \
  ./node_modules/.bin/electron . \
  --no-sandbox --disable-gpu \
  --remote-debugging-port=9222 --remote-allow-origins=* \
  --user-data-dir=/tmp/fs-home/user-data
```

`app.getPath("documents")` resolvió a `$HOME` (`/tmp/fs-home`).
`getDataFolderRoot()` (`src/electron/utils/files.ts:393`) quedó en
`/tmp/fs-home/FreeShow`.

Funciones de la app, no reimplementadas:

1. Click en "Get started!" → `create()` en `Initialize.svelte` →
   `createData` (`src/electron/data/createData.ts`) → `createDefaultShow`
   (show `Welcome`, id `default`) y el proyecto `Example`, y `save`.
2. Desde la página ya cargada (driver `/tmp/drive-freeshow.mjs`, Playwright
   `connectOverCDP`), imports de URLs de Vite:
   - `convertText` (`src/frontend/converters/txt.ts`) para `CANCIÓN ALELUYA`.
   - `ShowObj` (`src/frontend/classes/Show.ts`) + `checkName` + `history`
     (`src/frontend/components/helpers/history.ts`) para el show de nombre NFD
     y para `Vacío` (sin diapositivas).
   - `history` con location `project` para `Culto de prueba`.
   - `sendMain(Main.IMPORT_FILES, { id: "BIBLE", paths })` sobre
     `origen/rv1909-muestra.xml` (Reina-Valera 1909, dominio público,
     Génesis 1:1-5 y Juan 1:1, 1:14, 3:16). El `.fsb` lo escribió el
     importador (`convertZefaniaBible`).
   - `save()` de `src/frontend/utils/save.ts`, que llega a
     `src/electron/data/save.ts` (`saveShow`, `saveScripture`, `safeStoreSet`).

Los archivos de borde se agregaron después, con `cp -a` de bytes que FreeShow
ya había escrito. No se volvió a correr `loadShows` sobre esta carpeta: en la
copia de observación reescribió ids duplicados. Esta raíz no se reescribió.

## Árbol (raíz `FreeShow/`)

| path | bytes | sha256 |
| --- | ---: | --- |
| Bibles/B.FSB | 1445 | a55f6f41867cc7c5a884fac0b28ca83446c239f0898d7cdc22b88504f6e92026 |
| Bibles/RV1909 muestra.fsb | 1445 | a55f6f41867cc7c5a884fac0b28ca83446c239f0898d7cdc22b88504f6e92026 |
| Config/overlays.json | 4242 | 3aa93c57553f54330f1112444a9e0808fa5d056b08203b918f108aa42f66c1ad |
| Config/projects.json | 725 | b88815023a62288cdf4f4f2e78d691fd63e3ab3046ec31236a8151e2146b7f04 |
| Config/settings_synced.json | 23794 | 5c7d02c3a5824f98e35c7ffc2a7dd4f89d288c308529218b390a4aa6eac1df4e |
| Config/stage.json | 500 | 44e0026ccccb864c3eb1bac86a49277c68dca646d67593b919243b874645677c |
| Config/templates.json | 28984 | 3b882182610bfa778812c2e852ce1ba55b86c55693bdc41573a56625806497dd |
| Config/themes.json | 5219 | 732b1a1ad282f70f530b93b396a82ef5d50caae028de4523b346cf50b6e06c7a |
| Shows/.oculto.show | 1097 | 9b54b2b448725a689e880245c6586c357a3f87191376c00296b9f0089a9ebbc2 |
| Shows/A.show | 322 | d28de4c1d90e26794632f515ab4780c75f03f49027a5b7afaf3e27059ecc7db2 |
| Shows/CANCIÓN ALELUYA.show | 1097 | 9b54b2b448725a689e880245c6586c357a3f87191376c00296b9f0089a9ebbc2 |
| Shows/Canción NFD.show (nombre en NFD, U+006F U+0301) | 329 | 0c1cbf7acc4d89dbe79e3d2e025b52045e8739fcfab179b949733800ca87920b |
| Shows/Vacío.show | 322 | d28de4c1d90e26794632f515ab4780c75f03f49027a5b7afaf3e27059ecc7db2 |
| Shows/Welcome.show | 549 | e55a0540e0e9a300184dc74de75c92a4cc28799814560fd0b96e98fc6a524180 |
| Shows/X.SHOW | 549 | e55a0540e0e9a300184dc74de75c92a4cc28799814560fd0b96e98fc6a524180 |
| Shows/a.show | 329 | 0c1cbf7acc4d89dbe79e3d2e025b52045e8739fcfab179b949733800ca87920b |
| Shows/algo.show.tmp-123 | 322 | d28de4c1d90e26794632f515ab4780c75f03f49027a5b7afaf3e27059ecc7db2 |

Copias (mismos bytes que el original): `A.show` = `Vacío.show`,
`a.show` = el show NFD, `X.SHOW` = `Welcome.show`, `.oculto.show` =
`CANCIÓN ALELUYA.show`, `algo.show.tmp-123` = `Vacío.show`,
`B.FSB` = `RV1909 muestra.fsb`.

`Shows/A.show` y `Shows/a.show` solo se distinguen por las mayúsculas.
En un checkout sin distinción (Windows, y macOS por defecto) git avisa
*paths have collided*, deja uno de los dos según el orden y el working
tree queda sucio. `X.SHOW` no choca con `Welcome.show`: no son el mismo
nombre. Un test multiplataforma no cuenta los shows de este fixture:
afirma `Welcome` (id `default`), la biblia `ba68940aaa8` y los proyectos
`Example` y `Culto de prueba`.

`settings.json`, `shows.json` y `config.json` viven en el user-data de
Electron, no en esta raíz. No van en el fixture.

## Qué hay adentro

- Show `CANCIÓN ALELUYA` (id `9b64796815f`): textos
  "Señor, tú eres fiel ❤️", "La canción del ñandú",
  "Grande es tu fidelidad ✨", "Aleluya, aleluya".
- Show de nombre NFD `Canción NFD` (id `64796815fc9`), 0 diapositivas.
- Show `Vacío` (id `796815fc992`), 0 diapositivas.
- Show de primer arranque `Welcome` (id `default`), texto "Welcome!".
- Biblia `RV1909 muestra` (id `ba68940aaa8`): Génesis (`bnumber` string `"1"`,
  capítulo `"1"`, 5 versículos) y San Juan (`"43"`, capítulos `"1"` y `"3"`,
  2 y 1 versículos). Los números de versículo son enteros. El texto lo
  escribió el importador de Zefania.
- `Config/projects.json`: proyecto `Example` (shows `default` y `section`) y
  `Culto de prueba` (id `96815fc992d`, shows `9b64796815f`, `64796815fc9`,
  `796815fc992`).
