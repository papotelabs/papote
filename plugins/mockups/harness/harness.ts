// The harness page's script (index.html): draws each sample with the built frame and shows it
// cleaned by the shell's cleaner. Written for where it runs, a copy in shell/mockups-harness/ with
// draw.js beside it (see index.html); not typechecked with the plugin, not a vitest test.

// @ts-nocheck
import { draw } from "./draw.js";
import { svgOf } from "../src/ui/lib/diagrams/svgClean.ts";

const light = { dark: false, font: "system-ui, sans-serif", surface: "#ffffff", surface2: "#f2efe9", text: "#1f1d1a", muted: "#6b665e", border: "#c9c2b6", accent: "#3d32a8", accentSoft: "#efeaf4" };
const dark = { dark: true, font: "system-ui, sans-serif", surface: "#211f1c", surface2: "#2a2824", text: "#ece8e1", muted: "#a39d93", border: "#4f4b44", accent: "#e4dbf0", accentSoft: "#332c40" };

const ui = {
  width: 640,
  root: { tag: "ui-stack", props: { gap: 3, pad: 3 }, children: [
    { tag: "ui-row", props: { justify: "between" }, children: [
      { tag: "ui-heading", props: { level: 1 }, children: ["Plugins"] },
      { tag: "ui-row", props: { gap: 1 }, children: [{ tag: "ui-icon-button", props: { icon: "refresh-cw", label: "Refresh" } }, { tag: "ui-button", props: { tone: "primary", icon: "plus" }, children: ["Add a plugin"] }] },
    ] },
    { tag: "ui-tabs", children: [{ tag: "ui-tab", props: { label: "Added", current: true } }, { tag: "ui-tab", props: { label: "Store", dot: true } }] },
    { tag: "ui-text-field", props: { label: "Find", placeholder: "Search plugins", search: true, labelHidden: true } },
    { tag: "ui-panel", children: [{ tag: "ui-stack", props: { gap: 2, pad: 3 }, children: [
      { tag: "ui-row", props: { gap: 2 }, children: [{ tag: "ui-avatar", props: { name: "Wiki Plugin" } }, { tag: "ui-text", props: { emphasis: "high" }, children: ["Wiki"] }, { tag: "ui-badge", props: { tone: "success" }, children: ["0.2.1"] }] },
      { tag: "ui-text", props: { emphasis: "low" }, children: ["The workspace's wiki: Markdown pages filed in folders."] },
      { tag: "ui-row", props: { gap: 3 }, children: [{ tag: "ui-switch", props: { label: "On", checked: true } }, { tag: "ui-checkbox", props: { label: "Rewrite links", checked: true } }, { tag: "ui-segmented", props: { label: "Mode", value: "a", options: [{ value: "a", label: "Auto" }, { value: "b", label: "Manual" }] } }] },
      { tag: "ui-progress", props: { label: "Build", value: 60 } },
    ] }] },
    { tag: "ui-table", props: { label: "Tools", columns: ["Tool", { label: "Calls", align: "end" }] }, children: [
      { tag: "ui-table-row", children: ["wiki.list", "128"] }, { tag: "ui-table-row", children: ["wiki.update", "12"] },
    ] },
  ] },
};

// A script, a handler, a frame and a link that must all come out inert; a fixed header; a media
// query decided for the mockup's width; a `::before`; an image without a file; form controls.
const html = `<!doctype html>
<meta name="mockup-size" content="390x500">
<style>
  body { font-family: system-ui; margin: 0; background: #fafafa; }
  header { position: fixed; top: 0; left: 0; right: 0; height: 48px; background: #3d32a8; color: white; display: flex; align-items: center; padding: 0 16px; font-weight: 600; }
  main { padding: 64px 16px 16px; display: grid; gap: 12px; }
  .card { background: white; border-radius: 12px; box-shadow: 0 1px 3px rgba(0,0,0,.15); padding: 16px; }
  .card h2 { margin: 0 0 4px; font-size: 16px; }
  .tag::before { content: "★ "; color: #e0a000; }
  input { width: 100%; padding: 8px; border: 1px solid #bbb; border-radius: 6px; }
  button { background: #3d32a8; color: #fff; border: 0; border-radius: 6px; padding: 8px 14px; }
  @media (max-width: 600px) { .wide-only { display: none; } }
  @media (min-width: 601px) { .narrow-only { display: none; } }
</style>
<script>document.body.innerHTML = "HACKED"</script>
<header onclick="alert(1)">Travel</header>
<main>
  <div class="card"><h2>Lisbon</h2><p class="tag">4 nights · from <b>€420</b></p><img alt="Tram on a hill" style="width:100%;height:120px"></div>
  <label>Where to? <input placeholder="Search a city"></label>
  <label><input type="checkbox" checked> Flexible dates</label>
  <select><option>Economy</option><option selected>Business</option></select>
  <p class="wide-only">WRONG: wide only</p><p class="narrow-only">Shown on a phone only</p>
  <button>Search</button>
  <a href="https://example.com">A link</a>
  <iframe src="https://example.com" width="200" height="60"></iframe>
</main>`;

const salt = "{\n  Sign in\n  ==\n  Email    | \"you@example.com \"\n  Password | \"****            \"\n  Role     | ^Editor^\n  [X] Remember me\n  {+ [Cancel] | [  Sign in  ] }\n}";

const plain = "<h1>A page with no colours of its own</h1><p>It takes the app's font, text and background.</p><button>Button</button> <input value='typed'>";

const samples = [
  { lang: "mockup-ui", source: JSON.stringify(ui), name: "ui", theme: light },
  { lang: "mockup-html", source: html, name: "html", theme: light },
  { lang: "mockup-wireframe", source: salt, name: "wireframe", theme: light },
  { lang: "mockup", source: "<p style='padding:8px'>Told from the text: <b>html</b></p>", name: "auto", theme: light },
  { lang: "mockup-ui", source: '{ "tag": "ui-dialog" }', name: "refused", theme: light },
  { lang: "mockup-ui", source: JSON.stringify(ui), name: "ui, dark", theme: dark },
  { lang: "mockup-html", source: plain, name: "html, dark", theme: dark },
];

const out = document.getElementById("out");
for (const { lang, source, name, theme } of samples) {
  const head = document.createElement("h2");
  head.textContent = `${name} (${lang})`;
  out.appendChild(head);
  try {
    const svg = await draw({ lang, source, theme });
    const box = document.createElement("div");
    box.className = "shot";
    box.dataset.name = name;
    // A tree or a hand-over (JSON) is for the shell to draw: the app's own page shows it; here, its text.
    if (svg.trimStart().startsWith("{")) box.textContent = svg.slice(0, 400);
    else box.appendChild(svgOf(svg, name));
    out.appendChild(box);
    const size = document.createElement("div");
    size.textContent = `${svg.length} characters`;
    out.appendChild(size);
  } catch (e) {
    const error = document.createElement("div");
    error.className = "error";
    error.textContent = e instanceof Error ? e.message : String(e);
    out.appendChild(error);
  }
}
document.title = `done: ${document.title}`;
