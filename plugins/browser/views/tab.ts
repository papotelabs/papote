// The Browser tab (`shell.tab` `browser`, wiki: Browser plugin, pieces 12 and 13): the person's
// own page of the headless browser, drawn by the shell's `ui-browser` from the core's stream,
// with an address bar, Back, Forward and Reload (Stop while a call runs); and, through the Page
// picker, the agents' pages of this workspace, watched read-only. The person's page takes their
// pointer and keys (piece 10); an agent's takes none. The bar's calls go to the backend
// (`page.open`, `page.navigate`, `page.history`, `page.agents`), which asks the core: the
// manifest marks this view `actsForPerson`. While the tab is shown, the bar reads the history
// every second (so it follows links clicked in the page) and the agents' pages every three.
// Words come from strings.ts, in the view's locale. Bundled into dist/views/tab.js.

import {
  ROOT_ID, call, el, insert, navigate, onContext, onDispose, onEnvironmentChange, onInit, onVisibilityChange, poller, send, setProp, setText, text,
  type ElementNode, type MutationRecord, type ToolbarItem, type WireText,
} from "@papote/plugin/view";
import {
  MINE, failed, finished, initial, linkAsk, messageOf, moved, offered, pickerOptions, sameAgents, started, stillWatched, typed, type AgentPage, type History, type TabState,
} from "./model.ts";
import { words, type Words } from "./strings.ts";

/** How often the bar reads where the page is, while the tab is shown. */
const FOLLOW_MS = 1000;
/** The agents' pages are read every this many ticks. */
const AGENTS_EVERY = 3;

let w: Words = words("en");
let s: TabState = initial();
let agents: AgentPage[] = [];
/** `MINE`, or the conversation whose page is watched. */
let watching = MINE;
/** Whether the person asked to hold the watched agent's page, and whether they hold it now. */
let wantHold = false;
let held = false;
/** Whether the note shows the agents' list's failure, which the next good read clears. */
let agentsFailing = false;
/** Counts the polls of `follow` (and navigations): an answer applies only while it is the latest. */
let pollSeq = 0;

const labels = () => ({ mine: w.t("mine"), agent: w.t("agent"), busy: w.t("busy") });

// The tab's elements, made in `build` once the locale is known.
let field!: ElementNode<"ui-text-field">;
let picker!: ElementNode<"ui-select">;
let header!: ElementNode<"ui-page-header">;
let bar!: ElementNode<"ui-page-toolbar">;
let noteText!: WireText;
let note!: ElementNode<"ui-text">;
let page!: ElementNode<"ui-browser">;
let root!: ElementNode<"ui-stack">;

/** The toolbar's entries, from what the bar can do now: Take over (Release) goes into the overflow menu when the bar is narrow. */
function barItems(canBack: boolean, canForward: boolean, canReload: boolean, canHold: boolean): ToolbarItem[] {
  return [
    { key: "back", label: w.t("back"), icon: "arrow-left", iconOnly: true, disabled: !canBack },
    { key: "forward", label: w.t("forward"), icon: "arrow-right", iconOnly: true, disabled: !canForward },
    { key: "reload", label: s.busy ? w.t("stop") : w.t("reload"), icon: s.busy ? "x" : "rotate-cw", iconOnly: true, disabled: !canReload },
    { key: "hold", label: held ? w.t("release") : w.t("takeOver"), icon: held ? "eye" : "lock", show: "auto", disabled: !canHold, pressed: held },
  ];
}

function build(): void {
  field = el("ui-text-field", { label: w.t("address"), labelHidden: true, placeholder: w.t("placeholder"), value: "" }, [], {
    input: (e) => { s = typed(s, e.value); },
    submit: (e) => { void open(e.value); },
  });
  picker = el("ui-select", { label: w.t("picker"), value: MINE, options: pickerOptions([], labels()) }, [], {
    change: (e) => { choose(e.value); },
  });
  // The header's one toolbar: the Page picker and the address as its controls, the bar's buttons as its actions.
  bar = el("ui-page-toolbar", { label: w.t("bar"), overflowLabel: w.t("more"), items: barItems(false, false, false, false) }, [picker, field], {
    press: ({ key }) => {
      if (key === "back" || key === "forward") void go(key);
      else if (key === "reload") void go(s.busy ? "stop" : "reload");
      else if (key === "hold") {
        wantHold = !held;
        send(setProp(page, "takeOver", wantHold));
      }
    },
  });
  noteText = text(w.t("empty"));
  note = el("ui-text", { tone: "neutral", emphasis: "low" }, [noteText]);
  page = el("ui-browser", { page: "person", label: w.t("page") }, [], {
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
      // The stream's failure, not a call's: a call running still ends by itself.
      s = failed(s, e.message);
      draw();
    },
  });
  header = el("ui-page-header", { title: w.t("title"), icon: "globe" }, [bar]);
  root = el("ui-stack", { gap: 0 }, [header, el("ui-stack", { padInline: 2, padBlock: 1 }, [note]), page]);
}

/** The words that do not depend on the state, again in a new locale. */
function relabel(): void {
  send(
    setProp(header, "title", w.t("title")),
    setProp(field, "label", w.t("address")),
    setProp(field, "placeholder", w.t("placeholder")),
    setProp(picker, "label", w.t("picker")),
    setProp(picker, "options", pickerOptions(agents, labels())),
    setProp(bar, "label", w.t("bar")),
    setProp(bar, "overflowLabel", w.t("more")),
    setProp(page, "label", mine() ? w.t("page") : w.t("agentPage")),
  );
  draw();
}

const mine = () => watching === MINE;

/** The tone of the note under the bar: danger on an error, warning on a link's ask, else neutral. */
function noteTone(s: TabState, own: boolean): "danger" | "warning" | "neutral" {
  if (s.error) return "danger";
  return s.asked !== null && own ? "warning" : "neutral";
}

/** What the note under the bar says: the error, a link's ask, else what the person sees of the page. */
function noteOf(own: boolean): string {
  if (s.error) return s.error;
  if (!own) return held ? w.t("holding") : w.t("watching");
  if (s.asked !== null) return w.t("linkAsks");
  return s.live ? "" : w.t("empty");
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
    setProp(note, "tone", noteTone(s, own)),
    setText(noteText, noteOf(own)),
  ];
  if (!own) out.push(setProp(field, "value", agent?.url ?? ""));
  else if (!s.editing || s.asked !== null) out.push(setProp(field, "value", s.address));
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
    setProp(page, "label", mine() ? w.t("page") : w.t("agentPage")),
  );
  draw();
}

async function run(what: () => Promise<History>, submitted = false): Promise<void> {
  pollSeq += 1; // a poll in flight now would answer for the page as it was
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
  pollSeq += 1;
  const seq = pollSeq;
  try {
    const h = await call<History>("page.history");
    // A newer poll (or a navigation) began meanwhile: this answer is older than the page's state.
    if (seq !== pollSeq || !mine() || s.busy) return;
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
    const message = w.t("agentsFailed", { reason: messageOf(error) });
    if (s.error !== message) {
      agentsFailing = true;
      s = failed(s, message);
      draw();
    }
    return;
  }
  if (agentsFailing) {
    // Drawn at once: with the same agents as before nothing below would draw the cleared note.
    agentsFailing = false;
    s = failed(s, null);
    draw();
  }
  if (sameAgents(next, agents)) return;
  agents = next;
  send(setProp(picker, "options", pickerOptions(agents, labels())));
  choose(stillWatched(watching, agents));
  draw();
}

let ticks = 0;
/**
 * Follows the page every FOLLOW_MS and the agents' pages every AGENTS_EVERY ticks. Started once,
 * whether the tab is shown or not: the poller itself waits while it is hidden and reads at once
 * when it is shown again.
 */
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

onVisibilityChange((shown) => {
  if (shown) void readAgents();
});
onDispose(() => { watcher.stop(); });

/**
 * A `browser:` link's arrival (piece 14): the route's query asks for an address (it goes in the
 * bar of the person's page and opens on their Enter) or an agent's page (the watch view). The
 * query is cleared at once, so a reload does not ask again.
 */
async function arrive(context: Record<string, unknown>): Promise<void> {
  const raw = typeof context.query === "object" && context.query !== null ? (context.query as Record<string, unknown>) : {};
  const query = Object.fromEntries(Object.entries(raw).filter((e): e is [string, string] => typeof e[1] === "string"));
  const ask = linkAsk(query);
  if (ask === null) return;
  navigate({ query: {}, replace: true });
  if (ask.kind === "open") {
    choose(MINE);
    s = offered(s, ask.url);
    draw();
    return;
  }
  await readAgents();
  if (agents.some((a) => a.conversation === ask.conversation)) {
    choose(ask.conversation);
  } else {
    s = failed(s, w.t("noAgentPage"));
    draw();
  }
}

onContext((context) => arrive(context));

onEnvironmentChange(({ locale }, changed) => {
  if (!changed.includes("locale") || !root) return;
  w = words(locale);
  relabel();
});

onInit(async (context, init) => {
  w = words(init.locale);
  build();
  send(insert(ROOT_ID, 0, root));
  draw();
  watcher.start();
  await readAgents();
  await arrive(context);
});
