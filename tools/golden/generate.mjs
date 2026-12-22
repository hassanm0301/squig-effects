// Generates the golden test data by running the website's own functions.
// SPDX-License-Identifier: GPL-3.0-or-later
//
//   git clone https://github.com/HarutoHiroki/PublicGraphTool /tmp/pgt
//   node tools/golden/generate.mjs /tmp/pgt
//
// Every input curve is synthetic. Only needed when the ported maths changes on purpose.
import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const checkout = process.argv[2];
if (!checkout) {
    console.error("usage: node generate.mjs PATH_TO_PublicGraphTool");
    process.exit(2);
}
const GRAPH = "2d04f54b4bfc2bbf784ca72b570484670525c25b";
const COLOR = "ef77ee2";
const show = (commit, path) =>
    execFileSync("git", ["-C", checkout, "show", `${commit}:${path}`], { encoding: "utf8", maxBuffer: 1 << 26 })
        .replace(/\r/g, "");

const graphtool = show(GRAPH, "assets/js/graphtool.js");
const color = show(COLOR, "assets/js/tool_components/color.js");

/** Cuts one `function name(...) {...}` out of the source. */
function fn(source, name) {
    const start = source.search(new RegExp(`(^|\\n)\\s*function ${name}\\(`));
    if (start < 0) throw new Error(`function ${name} not found`);
    let depth = 0;
    for (let i = source.indexOf("{", start); i < source.length; i++) {
        if (source[i] === "{") depth++;
        if (source[i] === "}" && --depth === 0) return source.slice(start, i + 1);
    }
    throw new Error(`function ${name} does not end`);
}
/** Cuts a statement that starts with `text` and ends at `end`. */
function statement(source, text, end) {
    const start = source.indexOf(text);
    if (start < 0) throw new Error(`${text} not found`);
    return source.slice(start, source.indexOf(end, start) + end.length);
}

const context = vm.createContext({ console, Math });
context.window = context;
const run = code => vm.runInContext(code, context);
run(show(GRAPH, "assets/js/d3.v5.min.js"));
run(show(GRAPH, "assets/js/equalizer.js"));
run(`
    let f_values = (function() {
        let f = [20]; let step = Math.pow(2, 1/48);
        while (f[f.length-1] < 20000) { f.push(f[f.length-1] * step) }
        return f;
    })();
    let fr_to_ind = fr => d3.bisect(f_values, fr, 0, f_values.length-1);
    let LR = ["L","R"], max_channel_imbalance = 5, norm_par = [], smooth_param;
    let smooth_level = 5, smooth_scale = 0.01;
    let hasChannelSel = p => true;
    ${statement(graphtool, "let pair = ", ";")}
    ${fn(graphtool, "smooth_prep")}
    ${fn(graphtool, "smooth_eval")}
    ${fn(graphtool, "smooth")}
    ${statement(graphtool, "const iso223_params", "};")}
    ${statement(graphtool, "const free_field", ";")}
    ${fn(graphtool, "init_normalize")}
    ${fn(graphtool, "find_offset")}
    ${fn(graphtool, "avgCurves")}
    ${fn(graphtool, "hasImbalance")}
    ${statement(color, "ld_p1", ";")}
    ${fn(color, "getCurveColor")}
    globalThis.api = {
        f_values, find_offset, avgCurves, hasImbalance, getCurveColor, Equalizer, d3,
        smooth: (curve, level, scale) => {
            smooth_level = level; smooth_scale = 0.01 * scale; smooth_param = undefined;
            return smooth(curve.map(d => d[1]), curve);
        },
        normHz: (channels, hz) => {
            let i = fr_to_ind(hz);
            let avg = l => 20*Math.log10(d3.mean(l, d => Math.pow(10, d/20)));
            return 60 - avg(channels.map(l => l[i][1]));
        },
        freeField: free_field, iso: iso223_params,
    };
`);
const { api } = context;
const { Equalizer, f_values } = api;

// Small deterministic generator, so the data never changes between runs.
let seed = 12345;
const random = () => ((seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648);

/** A made-up headphone: a level, some broad features and fine ripple. */
function synthetic(count, spacing, shift) {
    const features = Array.from({ length: 9 }, () => ({
        type: ["PK", "PK", "PK", "LSQ", "HSQ"][Math.floor(random() * 5)],
        freq: 20 * Math.pow(900, random()), q: 0.4 + random() * 4, gain: random() * 16 - 8,
    }));
    const freqs = Array.from({ length: count }, (_, i) =>
        spacing === "log" ? 20 * Math.pow(1000, i / (count - 1)) : 10 + (i * 21990) / (count - 1));
    const flat = freqs.map(f => [f, 85 + shift]);
    return Equalizer.apply(flat, features)
        .map(([f, v]) => [round(f, 4), round(v + Math.sin(Math.log(f) * 40) * 0.4 + random() * 0.2, 3)]);
}
const round = (v, digits) => Math.round(v * 10 ** digits) / 10 ** digits;
const levels = (curve, digits = 5) => curve.map(d => round(d[1], digits));
const text = curve => curve.map(d => d.join("\t")).join("\n");

const shapes = [[480, "log", 0], [160, "log", 0], [1200, "log", -30], [2400, "linear", 10], [689, "log", 0]];
const curves = shapes.map(([count, spacing, shift]) => {
    const files = [synthetic(count, spacing, shift)];
    // The right side is the left one with small differences, as on a real headphone.
    files.push(files[0].map(([f, v]) => [f, round(v + Math.sin(Math.log(f) * 3) * 1.5 + random() * 0.3, 3)]));
    const raw = files.map(f => Equalizer.interp(f_values, f));
    const smoothed = raw.map(c => api.smooth(c, 5, 1).map((v, i) => [c[i][0], v]));
    const average = api.avgCurves(smoothed);
    return {
        files: files.map(text),
        raw: raw.map(c => levels(c)),
        smoothed: smoothed.map(c => levels(c)),
        smoothed_level_2_scale_3: levels(api.smooth(raw[0], 2, 3).map((v, i) => [0, v])),
        average: levels(average),
        norm_db: [60, 35, 85].map(phon => [phon, api.find_offset(average, phon)]),
        norm_hz: [500, 1000, 630].map(hz => [hz, api.normHz(smoothed, hz)]),
        imbalance: api.hasImbalance({ channels: smoothed }),
        imbalance_shifted: api.hasImbalance({ channels: [smoothed[0], smoothed[1].map(([f, v]) => [f, v + 4])] }),
        objects: { raw, smoothed },
    };
});

const band = () => ({
    type: ["PK", "LSQ", "HSQ"][Math.floor(random() * 3)],
    freq: Math.round(20 * Math.pow(1000, random())), q: round(0.1 + random() * 8, 3), gain: round(random() * 40 - 20, 1),
});
const filters = Array.from({ length: 24 }, (_, i) => {
    const bands = Array.from({ length: 1 + (i % 8) }, band);
    const rate = [48000, 44100, 96000, 192000][i % 4];
    const flat = f_values.map(f => [f, 0]);
    const response = Equalizer.apply(flat, bands, rate);
    return {
        bands, rate, response: levels(response, 7),
        preamp: Equalizer.calc_preamp(flat, response),
        graphic: Equalizer.as_graphic_eq(bands, rate).map(d => [d[0], round(d[1], 6)]),
    };
});

const equalized = curves.map((c, i) => {
    const bands = filters[i + 4].bands;
    const channels = c.objects.raw.map(ch => Equalizer.apply(ch, bands));
    return { bands, smoothed: channels.map(ch => api.smooth(ch, 5, 1).map(v => round(v, 5))) };
});

const defaults = { range: [20, 15000], q: [0.5, 2], gain: [-12, 12] };
const cases = [
    [0, 1, 10, defaults], [1, 2, 10, defaults], [2, 3, 5, defaults], [3, 4, 10, defaults], [4, 0, 8, defaults],
    [0, 2, 20, defaults], [1, 3, 3, defaults],
    [2, 4, 10, { range: [20, 20000], q: [0.1, 5], gain: [-20, 20] }],
    [3, 0, 10, { range: [100, 8000], q: [0.5, 4], gain: [-6, 3] }],
    [4, 1, 1, defaults],
];
const autoeq = cases.map(([source, target, count, options]) => {
    Equalizer.config.AutoEQRange = options.range;
    Equalizer.config.OptimizeQRange = options.q;
    Equalizer.config.OptimizeGainRange = options.gain;
    const normalised = (i, channels) => {
        const norm = curves[i].norm_db[0][1];
        const shifted = channels.map(ch => ch.map(([f, v]) => [f, v + norm]));
        return shifted.length > 1 ? api.avgCurves(shifted) : shifted[0];
    };
    const from = normalised(source, curves[source].objects.raw);
    const to = normalised(target, [curves[target].objects.raw[0]]);
    return { source, target, count, options, bands: Equalizer.autoeq(from, to, count) };
});

const colors = [];
for (const id of [0, 1, 2, 3, 7, 20, -1, -2, -5]) {
    for (const offset of [-1, 0, 1]) {
        colors.push([id, offset, api.d3.rgb(api.getCurveColor(id, offset)).hex()]);
    }
}

const out = join(dirname(fileURLToPath(import.meta.url)), "../../crates/squig-core/tests/golden");
mkdirSync(out, { recursive: true });
const save = (name, data) => writeFileSync(join(out, name), JSON.stringify(data) + "\n");
save("curves.json", { grid: f_values, curves: curves.map(({ objects, ...rest }) => rest), equalized });
save("filters.json", filters);
save("autoeq.json", autoeq);
save("colors.json", colors);

// The two tables that the port needs as constants.
if (process.argv[3] === "--tables") {
    console.log(JSON.stringify({ iso: api.iso, free_field: api.freeField.map(v => round(v, 4)) }));
}
