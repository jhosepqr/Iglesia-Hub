// Regeneración de la referencia con FreeShow c8ec93ae. Desde la raíz con npm ci.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const vm = require("node:vm");
const { createRequire } = require("node:module");
const load = createRequire(path.resolve("package.json"));
const ts = load("typescript");
// Electron Store 8 delega el almacenamiento a Conf. Se usa la misma versión.
const Conf = createRequire(load.resolve("electron-store"))("conf");

const fixture = process.argv[2] ?? "qa-fixtures/freeshow-real/FreeShow";
const shows = "CANCIÓN ALELUYA.show";
const files = {
    projects: "Config/projects.json",
    synced: "Config/settings_synced.json",
    settings: "settings.json",
    show: path.join("Shows", shows),
};
const future = { labels: ["Iglesia", null, "ñ"] };

function declarations(file, names) {
    const input = ts.createSourceFile(file, fs.readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true);
    return names.map((name) => {
        const decl = input.statements.find((statement) => statement.name?.text === name);
        assert.ok(decl, `${file}: falta ${name}`);
        return decl.getText(input).replace(/^export /, "");
    }).join("\n");
}

async function generate() {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), "ih-oracle-save-"));
    try {
        const filename = (key) => path.join(directory, files[key]);
        const parse = (file) => JSON.parse(fs.readFileSync(file, "utf8"));
        fs.mkdirSync(path.join(directory, "Shows"));
        fs.mkdirSync(path.join(directory, "Config"));

        const show = parse(path.join(fixture, files.show));
        const projects = parse(path.join(fixture, files.projects));
        const synced = parse(path.join(fixture, files.synced));
        const settings = parse(path.join(__dirname, "settings-input.json"));
        for (const value of [show[1], projects, synced]) value.parityFuture = future;
        for (const [key, value] of Object.entries({ show, projects, synced, settings })) {
            fs.writeFileSync(filename(key), JSON.stringify(value));
        }

        const store = (key) => {
            const file = filename(key);
            return new Conf({ cwd: path.dirname(file), configName: path.basename(file, ".json") });
        };
        const context = vm.createContext({
            fs, path, console,
            _store: { PROJECTS: store("projects"), SYNCED_SETTINGS: store("synced"), SETTINGS: store("settings") },
            getDataFolderPath: (key) => path.join(directory, key === "shows" ? "Shows" : "Bibles"),
            sendToMain: () => {},
            ToMain: { SAVE2: "save" },
            wait: async () => {},
            TRACK_FILE_MODIFIED: [],
            MAX_NODE_STRING_LENGTH: 0x1fffffe8,
            actionComplete(error) { if (error) throw error; },
        });
        const code = [
            "let isSaving = false;",
            declarations("src/electron/data/save.ts", ["save", "isValidJSON"]),
            declarations("src/electron/data/store.ts", ["safeStoreSet"]),
            declarations("src/electron/utils/helpers.ts", ["checkIfMatching"]),
            declarations("src/electron/utils/files.ts", [
                "doesPathExist", "readFile", "safeBufferToString", "fileContentMatches", "writeFile",
            ]),
            "globalThis.save = save;",
        ].join("\n");
        vm.runInContext(ts.transpileModule(code, {
            compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.None },
        }).outputText, context);

        const batch = { PROJECTS: projects, SYNCED_SETTINGS: synced, SETTINGS: settings, showsCache: { [show[0]]: show[1] } };
        const snapshot = () => Object.fromEntries(Object.keys(files).map((key) => [key, fs.readFileSync(filename(key), "utf8")]));
        const before = snapshot();
        // Clonar evita que el store y los datos del renderer compartan referencias.
        await context.save(structuredClone(batch));
        assert.deepEqual(snapshot(), before);
        show[1].private = true;
        projects.projects["96815fc992d"].name = "Culto actualizado";
        synced.customMetadata = { "parity": { "name": "Datos de prueba" } };
        settings.outLocked = true;
        await context.save(batch);
        const result = Object.fromEntries(Object.keys(files).map((key) => [key, parse(filename(key))]));
        assert.deepEqual(result, { projects, synced, settings, show });
        process.stdout.write(JSON.stringify(snapshot()) + "\n");
    } finally {
        fs.rmSync(directory, { recursive: true, force: true });
    }
}

generate().catch((error) => { console.error(error); process.exitCode = 1; });
