/* Run from the repository root after npm ci. This script is only for golden regeneration. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createRequire } = require("node:module");
const ts = createRequire(path.join(process.cwd(), "package.json"))("typescript");

const helpers = "src/frontend/components/helpers/";
const fixture = process.argv[2] ?? "qa-fixtures/freeshow-real/FreeShow";

function declarations(sourcePath, names) {
    const source = ts.createSourceFile(sourcePath, fs.readFileSync(sourcePath, "utf8"), ts.ScriptTarget.Latest, true);
    return names.map((name) => {
        const declaration = source.statements.find((statement) => statement.name?.text === name);
        assert.ok(declaration, `${sourcePath}: missing ${name}`);
        return declaration.getText(source).replace(/^export /, "");
    }).join("\n");
}

function store(initial) {
    return {
        value: initial,
        set(value) { this.value = value; },
        update(fn) { this.set(fn(this.value)); },
    };
}

const outputs = store({});
const showsCache = store({});
const shows = store({});
const noop = () => {};
// Configure one ordinary, unstyled output. UI, timers, usage and media side effects
// are isolated. The original functions still read files and publish to the output store.
const context = vm.createContext({
    fs, path, structuredClone, console,
    get: (s) => s.value,
    getDataFolderPath: (name) => {
        assert.equal(name, "shows");
        return path.join(fixture, "Shows");
    },
    MAX_NODE_STRING_LENGTH: 0x1fffffe8,
    actionComplete(error) { throw error; },
    outputs, showsCache, shows,
    document: { activeElement: null },
    outLocked: store(false),
    special: store({ nextItemOnLastSlide: false }),
    activeProject: store(null),
    projects: store({}),
    activeEdit: store({}),
    activePage: store("show"),
    styles: store({}),
    categories: store({}),
    media: store({}),
    activeShow: store(null),
    focusMode: store(false),
    getActiveOutputs: () => ["program"],
    async loadShows(ids) { ids.forEach((id) => assert.ok(showsCache.value[id])); },
    isOutputBound: (bindings, outputId) => bindings?.includes(outputId),
    resolveOutputId: (id) => id,
    setTimeout: (fn) => fn(),
    outputSlideCache: store({}),
    _stopBreakRecording: noop,
    appendShowUsage: noop,
    customActionActivation: noop,
    getMediaLayerType: () => "background",
    checkActionTrigger: noop,
    updateOut: noop,
    checkAudio: noop,
});

const code = [
    declarations("src/electron/utils/files.ts", ["doesPathExist", "readFile", "safeBufferToString", "loadFile", "parseJSON"]),
    declarations("src/electron/IPC/responsesMain.ts", ["loadShow"]),
    declarations(helpers + "array.ts", ["clone"]),
    declarations(helpers + "shows.ts", ["_show"]),
    declarations(helpers + "show.ts", ["getLayoutRef", "openShow"]),
    declarations(helpers + "showActions.ts", ["getFewestOutputLines", "getItemWithMostLines", "startShow"]),
    declarations(helpers + "OutputHelper.ts", ["OutputHelper"]),
    declarations(helpers + "output.ts", ["setOutput"]),
    declarations("src/frontend/components/edit/scripts/textStyle.ts", ["getLineText"]),
    "let resetActionTrigger = false, _pausedBreakRecording = null;",
    "Object.assign(globalThis, { loadShow, openShow, getLayoutRef, startShow, OutputHelper, getLineText });",
].join("\n");
vm.runInContext(ts.transpileModule(code, {
    compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.None },
}).outputText, context);

async function recordShow(id, name) {
    const loaded = context.loadShow({ id, name });
    assert.equal(loaded.content?.[0], id);
    const show = loaded.content[1];
    showsCache.set({ [id]: show });
    shows.set({ [id]: { name } });
    context.OutputHelper.currentActiveShow = { time: 0, show: null };
    context.openShow(id);
    assert.equal(context.activeShow.value.id, id);
    outputs.set({ program: { enabled: true, active: true, out: {} } });
    const activeLayout = show.settings.activeLayout;
    const slides = context.getLayoutRef(id).map((ref) => ({
        id: ref.id,
        index: ref.layoutIndex,
        parentId: ref.parent?.id ?? null,
        lines: (show.slides[ref.id].items ?? []).flatMap((item) => (item.lines ?? []).map(context.getLineText)),
    }));

    const program = () => outputs.value.program.out.slide ?? null;
    const events = [{ command: "open", program: program() }];
    await context.startShow(id);
    events.push({ command: "start", program: program() });
    for (const next of [false, true, true, false]) {
        context.OutputHelper.advanceOutput("program", next ? "ArrowRight" : "ArrowLeft");
        events.push({ command: next ? "next" : "previous", program: program() });
    }
    return { id, name: show.name, activeLayout, slides, events };
}

async function recordSwitch() {
    const welcome = context.loadShow({ id: "default", name: "Welcome" }).content;
    const song = context.loadShow({ id: "9b64796815f", name: "CANCIÓN ALELUYA" }).content;
    showsCache.set(Object.fromEntries([welcome, song]));
    shows.set({
        [welcome[0]]: { name: welcome[1].name },
        [song[0]]: { name: song[1].name },
    });
    outputs.set({ program: { enabled: true, active: true, out: {} } });
    context.openShow(welcome[0]);
    await context.startShow(welcome[0]);
    context.openShow(song[0]);
    const afterOpen = outputs.value.program.out.slide;
    context.OutputHelper.currentActiveShow = { time: 0, show: null };
    context.OutputHelper.advanceOutput("program", "ArrowRight");
    const afterAdvance = outputs.value.program.out.slide;
    return { afterOpen, afterAdvance };
}

(async () => {
    const shows = [];
    for (const [id, name] of [["9b64796815f", "CANCIÓN ALELUYA"], ["default", "Welcome"], ["796815fc992", "Vacío"]]) {
        shows.push(await recordShow(id, name));
    }
    process.stdout.write(JSON.stringify({ shows, switching: await recordSwitch() }, null, 2) + "\n");
})().catch((error) => { console.error(error); process.exitCode = 1; });
