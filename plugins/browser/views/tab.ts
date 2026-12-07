// The Browser tab (`shell.tab` `browser`, wiki: Browser plugin, pieces 12 and 13): the person's
// own page of the headless browser, drawn by the shell's `ui-browser` from the core's stream,
// with an address bar, Back, Forward and Reload (Stop while a call runs); and, through the Page
// picker, the agents' pages of this workspace, watched read-only. The person's page takes their
// pointer and keys (piece 10); an agent's takes none. The bar's calls go to the backend
// (`page.open`, `page.navigate`, `page.history`, `page.agents`), which asks the core: the
// manifest marks this view `actsForPerson`. While the tab is shown, the bar reads the history
// every second (so it follows links clicked in the page) and the agents' pages every three.
// Bundled into dist/views/tab.js.

import { ROOT_ID, call, el, insert, navigate, onContext, onDispose, onInit, onVisibilityChange, poller, send, setProp, setText, text, visible, type MutationRecord, type ToolbarItem } from "@papote/plugin/view";
import {
  MINE, finished, initial, linkAsk, messageOf, moved, pickerOptions, sameAgents, started, stillWatched, typed, type AgentPage, type History, type TabState,
} from "./model.ts";

const S = {
  address: "Address",
  placeholder: "Type an address: localhost:5173, docs.rs…",
  back: "Back",
  forward: "Forward",
  reload: "Reload",
  stop: "Stop",
  picker: "Page",
  bar: "Page actions",
  more: "More actions",
  mine: "Your page",
  agent: "Agent",
  busy: "busy",
  page: "Your page in the browser",
  agentPage: "An agent's page in the browser, watched",
  empty: "No page is open. Type an address and press Enter.",
  watching: "An agent's page: you watch it, read-only. The agent drives it.",
  agentsFailed: "The agents' pages could not be listed:",
  takeOver: "Take over",
  release: "Release",
  noAgentPage: "That agent has no open page now.",
  holding: "You hold this page: it takes your clicks and keys, and the agent waits until you release it.",
} as const;
const LABELS = { mine: S.mine, agent: S.agent, busy: S.busy };

/** How often the bar reads where the page is, while the tab is shown. */
const FOLLOW_MS = 1000;
/** The agents' pages are read every this many ticks. */
const AGENTS_EVERY = 3;

let s: TabState = initial();
let agents: AgentPage[] = [];
/** `MINE`, or the conversation whose page is watched. */
let watching = MINE;
/** Whether the person asked to hold the watched agent's page, and whether they hold it now. */
let wantHold = false;
let held = false;

const field = el("ui-text-field", { label: S.address, labelHidden: true, placeholder: S.placeholder, value: "" }, [], {
  input: (e) => { s = typed(s, e.value); },
  submit: (e) => { void open(e.value); },
});
const picker = el("ui-select", { label: S.picker, value: MINE, options: pickerOptions([], LABELS) }, [], {
  change: (e) => { choose(e.value); },
});
/** Back, Forward, Reload (Stop) and Take over (Release): the last goes into the overflow menu when the bar is narrow. */
const bar = el("ui-toolbar", { label: S.bar, overflowLabel: S.more, items: barItems(false, false, false, false) }, [], {
  press: ({ key }) => {
    if (key === "back" || key === "forward") void go(key);
    else if (key === "reload") void go(s.busy ? "stop" : "reload");
    else if (key === "hold") {
      wantHold = !held;
      send(setProp(page, "takeOver", wantHold));
    }
  },
});

/** The toolbar's entries, from what the bar can do now. */
function barItems(canBack: boolean, canForward: boolean, canReload: boolean, canHold: boolean): ToolbarItem[] {
  return [
    { key: "back", label: S.back, icon: "arrow-left", iconOnly: true, disabled: !canBack },
    { key: "forward", label: S.forward, icon: "arrow-right", iconOnly: true, disabled: !canForward },
    { key: "reload", label: s.busy ? S.stop : S.reload, icon: s.busy ? "x" : "rotate-cw", iconOnly: true, disabled: !canReload },
    { key: "hold", label: held ? S.release : S.takeOver, icon: held ? "eye" : "lock", show: "auto", disabled: !canHold, pressed: held },
  ];
}
const noteText = text(S.empty);
const note = el("ui-text", { tone: "neutral", emphasis: "low" }, [noteText]);
const page = el("ui-browser", { page: "person", label: S.page }, [], {
  live: (e) => {
    s = { ...s, live: e.live };
    draw();
    if (e.live) void follow();
  },
  held: (e) => {
    held = e.held;
    if (!held) wantHold = false;
    draw();
  },
  error: (e) => {
    if (e.code === "take-over") {
      wantHold = held;
      send(setProp(page, "takeOver", wantHold));
    }
    s = finished(s, e.message);
    draw();
  },
});

const root = el("ui-stack", { gap: 2, pad: 2 }, [
  el("ui-row", { gap: 1, align: "center" }, [picker, bar]),
  field,
  note,
  page,
]);

const mine = () => watching === MINE;

/** What the note under the bar says: the error, else what the person sees of the page. */
function noteOf(own: boolean): string {
  if (s.error) return s.error;
  if (!own) return held ? S.holding : S.watching;
  return s.live ? "" : S.empty;
}

/** The bar, the buttons and the note, from the state. */
function draw(): void {
  const h = s.history;
  const own = mine();
  const agent = agents.find((a) => a.conversation === watching);
  const out: MutationRecord[] = [
    // Release goes back to watching; Take over locks the page for the person.
    setProp(bar, "items", barItems(own && s.live && h?.canGoBack === true, own && s.live && h?.canGoForward === true, own && (s.live || s.busy), !own && s.live)),
    setProp(field, "disabled", !own),
    setProp(note, "tone", s.error ? "danger" : "neutral"),
    setText(noteText, noteOf(own)),
  ];
  if (!own) out.push(setProp(field, "value", agent?.url ?? ""));
  else if (!s.editing) out.push(setProp(field, "value", s.address));
  send(...out);
}

/** Shows the person's page or an agent's. */
function choose(value: string): void {
  const next = stillWatched(value, agents);
  if (next === watching) return;
  watching = next;
  s = { ...s, live: false, error: null };
  // A new page releases the old one (its stream stops); nothing is held at first.
  wantHold = false;
  held = false;
  send(
    setProp(page, "takeOver", false),
    setProp(picker, "value", watching),
    setProp(page, "page", mine() ? "person" : { conversation: watching }),
    setProp(page, "label", mine() ? S.page : S.agentPage),
  );
  draw();
}

async function run(what: () => Promise<History>, submitted = false): Promise<void> {
  s = started(s, submitted);
  draw();
  try {
    s = moved(finished(s), await what());
  } catch (error) {
    s = finished(s, messageOf(error));
  }
  draw();
}

function open(address: string): Promise<void> {
  const url = address.trim();
  if (url === "" || !mine()) return Promise.resolve();
  return run(async () => {
    await call("page.open", { url });
    return call<History>("page.history");
  }, true);
}

function go(action: "back" | "forward" | "reload" | "stop"): Promise<void> {
  if (!mine()) return Promise.resolve();
  return run(() => call<History>("page.navigate", { action }));
}

/** Reads where the person's page is, so the bar follows a link clicked in the page. */
async function follow(): Promise<void> {
  if (!mine() || !s.live || s.busy) return;
  try {
    const h = await call<History>("page.history");
    const same = s.history && h.url === s.history.url && h.canGoBack === s.history.canGoBack && h.canGoForward === s.history.canGoForward;
    if (same) return;
    s = moved(s, h);
    draw();
  } catch {
    // The page closed meanwhile: `live` false comes from the stream.
  }
}

/** Reads the agents' pages for the picker; a watched page that closed goes back to the person's. */
async function readAgents(): Promise<void> {
  let next: AgentPage[];
  try {
    next = (await call<{ pages: AgentPage[] }>("page.agents")).pages;
  } catch (error) {
    // Shown, not swallowed: an empty picker would hide a core that answers no `browser.pages`.
    const message = `${S.agentsFailed} ${messageOf(error)}`;
    if (s.error !== message) {
      s = finished(s, message);
      draw();
    }
    return;
  }
  if (s.error?.startsWith(S.agentsFailed) === true) {
    // Drawn at once: with the same agents as before nothing below would draw the cleared note.
    s = finished(s);
    draw();
  }
  if (sameAgents(next, agents)) return;
  agents = next;
  send(setProp(picker, "options", pickerOptions(agents, LABELS)));
  choose(stillWatched(watching, agents));
  draw();
}

let ticks = 0;
/** Follows the page every FOLLOW_MS and the agents' pages every AGENTS_EVERY ticks, while shown (and at once when shown again). */
const watcher = poller<void>({
  read: async () => {
    await follow();
    ticks += 1;
    if (ticks % AGENTS_EVERY === 0) await readAgents();
  },
  onAnswer: () => undefined,
  everyMs: FOLLOW_MS,
  readOnStart: false,
});
function watch(on: boolean): void {
  if (on) watcher.start();
  else watcher.stop();
}

onVisibilityChange((shown) => {
  if (shown) void readAgents();
});
onDispose(() => { watch(false); });

/**
 * A `browser:` link's arrival (piece 14): the route's query asks for an address (the person's
 * page goes there) or an agent's page (the watch view). The query is cleared at once, so a
 * reload does not ask again.
 */
async function arrive(context: Record<string, unknown>): Promise<void> {
  const raw = typeof context.query === "object" && context.query !== null ? (context.query as Record<string, unknown>) : {};
  const query = Object.fromEntries(Object.entries(raw).filter((e): e is [string, string] => typeof e[1] === "string"));
  const ask = linkAsk(query);
  if (ask === null) return;
  navigate({ query: {}, replace: true });
  if (ask.kind === "open") {
    choose(MINE);
    await open(ask.url);
    return;
  }
  await readAgents();
  if (agents.some((a) => a.conversation === ask.conversation)) {
    choose(ask.conversation);
  } else {
    s = finished(s, S.noAgentPage);
    draw();
  }
}

onContext((context) => arrive(context));

onInit(async (context) => {
  send(insert(ROOT_ID, 0, root));
  draw();
  watch(visible());
  await readAgents();
  await arrive(context);
});
