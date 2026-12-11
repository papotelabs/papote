// The JSON editor's Dashboard panel: a page view lent to `dashboard.panel`. It draws only its
// content (the Dashboard draws the frame and the title). ctx.context is the Dashboard's
// `{ instance, dashboard, columns, rows, config }`; this panel needs none of it.

const STYLE = `
.panel { font-family: var(--font); color: var(--text); display: grid; gap: 6px; padding: 2px 0; }
.count { font-size: 1.6rem; font-weight: 600; }
.muted { color: var(--muted); }
.error { color: var(--danger); }
button { font: inherit; color: var(--accent); background: none; border: none; padding: 0; cursor: pointer; text-align: start; text-decoration: underline; }
`;

function errorText(error) {
  const data = error && typeof error === "object" ? error.data : undefined;
  if (data && typeof data.message === "string") return data.message;
  return String(error && typeof error === "object" && "message" in error ? error.message : error);
}

export function mount(root, ctx) {
  const panel = document.createElement("div");
  panel.className = "panel";
  const style = document.createElement("style");
  style.textContent = STYLE;
  root.append(style, panel);
  const paint = (theme) => {
    for (const [name, value] of Object.entries(theme.tokens)) panel.style.setProperty(`--${name}`, value);
  };
  paint(ctx.theme);

  const line = (className, text) => {
    const p = document.createElement("p");
    p.className = className;
    p.style.margin = "0";
    p.textContent = text;
    return p;
  };
  const open = document.createElement("button");
  open.type = "button";
  open.textContent = "Open the editor";
  // The plugin's own tab: /w/<workspace>/<tab id>.
  open.addEventListener("click", () => ctx.navigate(`/w/${ctx.workspace}/json-editor`));

  async function refresh() {
    try {
      const s = await ctx.call("summary");
      const count = line("count", String(s.count));
      const what = s.done === null ? `items in ${s.file}` : `items in ${s.file}, ${s.done} done`;
      panel.replaceChildren(count, line("muted", s.exists ? what : `${s.file} does not exist yet.`), open);
    } catch (error) {
      panel.replaceChildren(line("error", errorText(error)), open);
    }
  }

  const offs = [
    ctx.on("environment", (env) => paint(env.theme)),
    ctx.on("event", ({ name }) => { if (name === "changed") void refresh(); }),
    ctx.on("visible", () => { void refresh(); }),
  ];
  void refresh();
  return () => { for (const off of offs) off(); };
}
