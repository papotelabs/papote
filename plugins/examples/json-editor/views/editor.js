// The JSON editor's tab: a page view ("runtime": "page"). It runs in Papote's own window and
// draws with the DOM into `root`, its own shadow root. It is imported from a Blob URL, so it is
// one self-contained file: no `import` of another file. It reaches the file only through its
// backend: ctx.call("load") and ctx.call("save", { items, version }).

const STYLE = `
:host { display: block; overflow: auto; }
.page { font-family: var(--font); color: var(--text); background: var(--surface); padding: 16px; display: grid; gap: 12px; }
h1 { font-size: 1.1rem; margin: 0; }
.bar { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
button, input { font: inherit; color: inherit; }
button { border: 1px solid var(--border); background: var(--surface2); border-radius: 6px; padding: 4px 10px; cursor: pointer; }
button:disabled { opacity: 0.5; cursor: default; }
button.primary { border-color: var(--accent); color: var(--accent); }
input[type="text"], input[type="number"] { border: 1px solid var(--border); background: var(--surface); border-radius: 4px; padding: 3px 6px; min-inline-size: 6rem; }
table { border-collapse: collapse; }
th, td { border-block-end: 1px solid var(--border); padding: 4px 8px; text-align: start; }
th { color: var(--muted); font-weight: 600; }
.status { color: var(--muted); }
.status.error { color: var(--danger); }
`;

/** The message to show for a failed call: the backend's own words when it gave some. */
function errorText(error) {
  const data = error && typeof error === "object" ? error.data : undefined;
  if (data && typeof data.message === "string") return data.message;
  return String(error && typeof error === "object" && "message" in error ? error.message : error);
}

/** The kind of input a value gets. */
function kindOf(value) {
  if (typeof value === "boolean") return "boolean";
  if (typeof value === "number") return "number";
  return "text";
}

export function mount(root, ctx) {
  const el = (tag, props = {}, ...children) => {
    const node = document.createElement(tag);
    for (const [key, value] of Object.entries(props)) {
      if (key.startsWith("on")) node.addEventListener(key.slice(2), value);
      else if (key in node) node[key] = value;
      else node.setAttribute(key, value);
    }
    node.append(...children);
    return node;
  };

  const style = el("style", {}, STYLE);
  const page = el("div", { className: "page" });
  root.append(style, page);

  /** Papote's colours, from ctx.theme, as CSS variables of the page. */
  const paint = (theme) => {
    for (const [name, value] of Object.entries(theme.tokens)) page.style.setProperty(`--${name}`, value);
  };
  paint(ctx.theme);

  let items = [];
  let columns = [];
  let version = null;
  let dirty = false;
  let busy = false;

  // The parts drawn once; the table is drawn again when rows or fields change. A cell's edit
  // only updates the bar, so the field being typed in keeps its focus.
  const title = el("h1", {}, "data/items.json");
  const saveButton = el("button", { type: "button", className: "primary", onclick: () => void save() }, "Save");
  const reloadButton = el("button", { type: "button", onclick: () => void load() }, "Reload");
  const addItemButton = el("button", { type: "button", onclick: () => addItem() }, "Add item");
  const newField = el("input", { type: "text", placeholder: "New field", "aria-label": "New field name" });
  const addFieldButton = el("button", { type: "button", onclick: () => addField() }, "Add field");
  const statusLine = el("p", { className: "status", role: "status" }, "Loading…");
  const errorLine = el("p", { className: "status error", role: "alert" });
  const table = el("div");
  page.append(title, el("div", { className: "bar" }, saveButton, reloadButton, addItemButton, newField, addFieldButton), statusLine, errorLine, table);

  /** The bar as the state says: which buttons work, and one line of status or of error. */
  const showBar = (text, error = false) => {
    saveButton.disabled = busy || !dirty;
    for (const b of [reloadButton, addItemButton, addFieldButton]) b.disabled = busy;
    statusLine.textContent = error ? "" : text;
    errorLine.textContent = error ? text : "";
  };
  const edited = () => {
    dirty = true;
    showBar("Changed, not saved.");
  };

  const columnsOf = (list) => {
    const seen = [];
    for (const item of list) for (const key of Object.keys(item)) if (!seen.includes(key)) seen.push(key);
    return seen;
  };
  /** The kind of a column: that of its first value that is not null. */
  const columnKind = (key) => kindOf(items.map((item) => item[key]).find((v) => v !== null && v !== undefined));

  async function load() {
    busy = true;
    showBar("Loading…");
    try {
      const answer = await ctx.call("load");
      items = answer.items;
      columns = columnsOf(items);
      version = answer.version;
      title.textContent = answer.file;
      dirty = false;
      busy = false;
      drawTable();
      showBar(answer.exists ? `${items.length} items.` : `${answer.file} does not exist yet: Save creates it.`);
    } catch (error) {
      busy = false;
      showBar(errorText(error), true);
    }
  }

  async function save() {
    busy = true;
    showBar("Saving…");
    try {
      const answer = await ctx.call("save", { items, version });
      version = answer.version;
      dirty = false;
      busy = false;
      showBar(`Saved ${answer.count} items.`);
    } catch (error) {
      busy = false;
      showBar(errorText(error), true);
    }
  }

  function addItem() {
    const item = {};
    for (const key of columns) {
      const kind = columnKind(key);
      let empty = "";
      if (kind === "boolean") empty = false;
      else if (kind === "number") empty = null;
      item[key] = empty;
    }
    items.push(item);
    drawTable();
    edited();
  }

  function addField() {
    const name = newField.value.trim();
    if (name === "" || columns.includes(name)) return;
    columns.push(name);
    for (const item of items) item[name] = "";
    newField.value = "";
    drawTable();
    edited();
  }

  function cell(item, key, rowLabel) {
    const value = item[key];
    const kind = value === undefined || value === null ? columnKind(key) : kindOf(value);
    const label = `${key}, ${rowLabel}`;
    if (kind === "boolean") {
      return el("input", { type: "checkbox", checked: value === true, "aria-label": label, onchange: (e) => { item[key] = e.target.checked; edited(); } });
    }
    if (kind === "number") {
      return el("input", {
        type: "number", value: value ?? "", "aria-label": label,
        oninput: (e) => { item[key] = e.target.value === "" ? null : Number(e.target.value); edited(); },
      });
    }
    return el("input", { type: "text", value: value ?? "", "aria-label": label, oninput: (e) => { item[key] = e.target.value; edited(); } });
  }

  function drawTable() {
    if (columns.length === 0) {
      table.replaceChildren(el("p", {}, "No fields yet: add one, then add items."));
      return;
    }
    const head = el("tr", {}, ...columns.map((key) => el("th", { scope: "col" }, key)), el("th", { scope: "col" }, "Remove"));
    const rows = items.map((item, i) => {
      const rowLabel = `item ${i + 1}`;
      const remove = () => {
        items.splice(i, 1);
        drawTable();
        edited();
      };
      return el(
        "tr", {},
        ...columns.map((key) => el("td", {}, cell(item, key, rowLabel))),
        el("td", {}, el("button", { type: "button", "aria-label": `Remove ${rowLabel}`, onclick: remove }, "Remove")),
      );
    });
    table.replaceChildren(el("table", {}, el("thead", {}, head), el("tbody", {}, ...rows)));
  }

  const offTheme = ctx.on("environment", (env) => paint(env.theme));
  // The backend says the file changed: a save here (its version is then ours), or elsewhere.
  // While a call is out, its own answer says what happened.
  const offEvent = ctx.on("event", ({ name, data }) => {
    if (name !== "changed" || busy || data?.version === version) return;
    if (dirty) showBar("The file was saved elsewhere. Reload to see it; your changes here are not saved.", true);
    else void load();
  });
  void load();
  return () => {
    offTheme();
    offEvent();
  };
}
