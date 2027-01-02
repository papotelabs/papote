# Dashboard: lending a panel

The Dashboard is a page of panels. It offers one slot, `dashboard.panel`, and any plugin may lend it a view. This guide is for an agent writing such a plugin; the general way to write a plugin is in `papote__guide { "plugin": "papote" }`.

## The slot `dashboard.panel`

A plugin lends panels under `contribute`, as for any slot a plugin offers: the entry is kept as written and read against the Dashboard's offer. A field the offer does not know is dropped, not refused, and a field of the wrong type leaves that entry out. The entry is inactive, with no error, while the Dashboard is not added.

| Field | Meaning |
|---|---|
| `id` | Required; outside the plugin the panel is `<plugin id>.<id>`. |
| `view` | Required; a page view works (`"runtime": "page"`). |
| `actsForPerson` | `true`: the panel's calls act for the person, as the plugin's own tab marked so does (a Runner Start button, a Terminal session list); needs the plugin's `*.person` grant. |
| `title`, `icon` | The panel's name in the Dashboard's chooser and its frame. |
| `description` | One sentence in the chooser. |
| `width` | Columns when added: 1 to 4. |
| `height` | Rows when added: 1 to 8, or `"fit"`. |

The panel's context is `{ instance, dashboard, columns, rows, config }`: its own id on the dashboard, the dashboard's id, the size it was given, and `config`, its saved settings (a JSON object from a file that may come from git: treat it as untrusted). The Dashboard draws the frame and the title: draw only the content. A panel reaches its own backend with `ctx.call`, like any view. A worker-view panel can save its `config` with the toolkit's `saveConfig`; **a page-view panel cannot**: it has no `saveConfig` today, so keep a panel's settings in the backend's files instead.

## Placing the panel

Call `dashboard__add_panel { "dashboard": "<id>", "plugin": "<plugin id>", "panel": "<entry id>" }` (`dashboard__list_dashboards` gives the ids), or let the person add it from the Dashboard.

## An example: a summary panel

The worked example of the plugin guide (section 8) edits `data/items.json` in a tab. It can also lend a summary panel of that file to the Dashboard. Merge this entry into the plugin's `contribute`, beside its `shell.tab`:

```json
"dashboard.panel": [
  {
    "id": "items",
    "title": "Items",
    "icon": "table",
    "description": "How many items data/items.json holds, and how many are done.",
    "view": "views/summary.js",
    "runtime": "page",
    "width": 1,
    "height": "fit"
  }
]
```

The panel calls the backend's `summary` handler, which the guide's `backend.mjs` already answers. Its `open` button navigates to the plugin's own tab, `/w/<workspace>/<tab id>`: if you rename the tab's `id` (`json-editor` in the example), change the panel's `navigate` too.

`views/summary.js`, the Dashboard panel:

```js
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
```

Then: `papote__reload_plugin_source {}`, call the tool `<plugin id>__summary` to check the backend, and place the panel with `dashboard__add_panel`.
