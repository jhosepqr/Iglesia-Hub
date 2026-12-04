// Regenera la referencia ejecutando FreeShow c8ec93ae desde la raíz con npm ci.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const vm = require("node:vm");
const { createRequire } = require("node:module");
const load = createRequire(path.resolve("package.json"));
const ts = load("typescript");
const yazl = load("yazl");
const yauzl = load("yauzl");
process.env.TZ = "America/Argentina/Buenos_Aires";
const originalName = "CANCIÓN ALELUYA";
const renamedName = "Culto renombrado";
const fixture = process.argv[2] ?? "qa-fixtures/freeshow-real/FreeShow";
const settings = '{"initialized":true}';
const showSource = "src/frontend/components/helpers/shows.ts";

function declarations(file, names) {
    const source = ts.createSourceFile(file, fs.readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true);
    return names.map((name) => {
        const decl = source.statements.find((item) =>
            item.name?.text === name || item.declarationList?.declarations[0]?.name?.text === name);
        assert.ok(decl, `${file}: falta ${name}`);
        return decl.getText(source).replace(/^export /, "");
    }).join("\n");
}

function snapshotZip(file) {
    return new Promise((resolve, reject) => {
        yauzl.open(file, { lazyEntries: true }, (err, archive) => {
            if (err) return reject(err);
            const entries = {};
            archive.on("error", reject);
            archive.on("entry", (entry) => {
                archive.openReadStream(entry, (error, stream) => {
                    if (error) return reject(error);
                    const chunks = [];
                    stream.on("data", (data) => chunks.push(data));
                    stream.on("error", reject);
                    stream.on("end", () => {
                        entries[entry.fileName] = Buffer.concat(chunks).toString("base64");
                        archive.readEntry();
                    });
                });
            });
            archive.on("end", () => resolve(Object.fromEntries(Object.entries(entries).sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0))));
            archive.readEntry();
        });
    });
}

async function generate() {
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), "ih-storage-oracle-"));
    try {
        const showsDir = path.join(directory, "Shows");
        fs.mkdirSync(showsDir);
        fs.cpSync(path.join(fixture, "Config"), path.join(directory, "Config"), { recursive: true });
        for (const file of [`${originalName}.show`, "X.SHOW"]) {
            fs.copyFileSync(path.join(fixture, "Shows", file), path.join(showsDir, file));
        }
        fs.writeFileSync(path.join(directory, "settings.json"), settings);
        const original = path.join(showsDir, `${originalName}.show`);
        const [id, show] = JSON.parse(fs.readFileSync(original, "utf8"));
        let clock = Date.parse("2026-12-04T01:23:00Z");
        const showsCache = { update: (fn) => fn({ [id]: show }), value: { [id]: show } };
        const stores = {};
        const completed = [];
        const context = vm.createContext({
            fs, path, console, yazl, Buffer, showsCache, get: (store) => store.value,
            _store: stores,
            Date: class extends Date {
                constructor(...args) { super(...(args.length ? args : [clock])); }
                static now() { return clock; }
            },
            getDataFolderPath(key) {
                const folder = path.join(directory, { shows: "Shows", backups: "Backups", scriptures: "Bibles" }[key]);
                fs.mkdirSync(folder, { recursive: true });
                return folder;
            },
            readFolder: fs.readdirSync, openInSystem: () => {},
            sendToMain(key, payload) { if (key === "backup" && payload.finished) completed.push(payload.path); },
            ToMain: { SAVE2: "save", BACKUP: "backup" },
            MAX_NODE_STRING_LENGTH: 0x1fffffe8,
            TRACK_FILE_MODIFIED: [],
            defaultSettings: {}, defaultSyncedSettings: {}, clone: structuredClone,
            actionComplete(error) { if (error) throw error; },
        });
        const files = "src/electron/utils/files.ts";
        const history = fs.readFileSync("src/frontend/components/helpers/history.ts", "utf8");
        const touch = history.split("\n").find((line) => line.includes('_show(showID).set({ key: "timestamps.modified"'));
        assert.ok(touch);
        const code = [
            "let isSaving = false;",
            declarations(showSource, ["touchShowModified", "_show"]),
            declarations("src/electron/data/store.ts", ["storeFilesData"]),
            declarations("src/electron/data/save.ts", ["save", "isValidJSON"]),
            declarations("src/electron/utils/shows.ts", ["renameShows"]),
            declarations(files, ["doesPathExist", "readFile", "safeBufferToString", "fileContentMatches", "writeFile", "moveFileAsync", "renameFileAsync", "getTimePointString"]),
            declarations("src/electron/data/backup.ts", ["startBackup"]),
            declarations("src/electron/data/zip.ts", ["compressToZip"]),
            "function pruneAutoBackups() {}",
            `function edit(showID, key, value) { _show(showID).set({ key, value }); ${touch} }`,
            "Object.assign(globalThis, { save, edit, startBackup, storeFilesData });",
        ].join("\n");
        vm.runInContext(ts.transpileModule(code, {
            compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.None },
        }).outputText, context);

        for (const [key, data] of Object.entries(context.storeFilesData)) {
            if (!data.portable && key !== "SETTINGS") continue;
            const name = path.join(directory, data.portable ? "Config" : "", data.fileName + ".json");
            if (fs.existsSync(name)) stores[key] = { path: name };
        }
        const showBytes = (name) => fs.readFileSync(path.join(showsDir, name + ".show"), "utf8");
        await context.save({ showsCache: { [id]: show } });
        const untouched = showBytes(originalName);
        context.edit(id, "private", true);
        await context.save({ showsCache: { [id]: show } });
        const first = showBytes(originalName);
        clock += 1000;
        context.edit(id, "private", false);
        await context.save({ showsCache: { [id]: show } });
        const last = showBytes(originalName);
        clock += 1000;
        context.edit(id, "name", renamedName);
        await context.save({ renamedShows: [{ id, oldName: originalName, name: renamedName }], showsCache: { [id]: show } });
        assert.ok(!fs.existsSync(original));
        await context.startBackup();
        await context.startBackup({ customTriggers: { isAutoBackup: true } });
        const [manual, automatic] = completed;
        const result = {
            untouched, first, last, renamed: showBytes(renamedName),
            manual: path.relative(directory, manual),
            automatic: path.relative(directory, automatic),
            entries: await snapshotZip(manual),
        };
        assert.deepEqual(await snapshotZip(automatic), result.entries);
        process.stdout.write(JSON.stringify(result) + "\n");
    } finally {
        fs.rmSync(directory, { recursive: true, force: true });
    }
}

generate().catch((error) => { console.error(error); process.exitCode = 1; });
