// The Terminal plugin's Dashboard panel Terminals (`dashboard.panel` `sessions`, `terminal.sessions`).
// The Dashboard hosts it in a `ui-slot`, in its own worker: it draws only its content, never a
// frame or a heading.
//
// - **Acts for the person.** The entry is `actsForPerson` (the plugin holds `terminal.person`), so
//   its calls may ask the core for the sessions as the Terminal tab does: `list_sessions`, `layout`
//   (the tabs a Papote restart ended) and `list_profiles` (each shell's name and icon, read again
//   only when a session names a profile it does not know). It starts, types into or closes nothing.
// - **Never any output.** The listing gives the name, the shell, the state, busy or idle, the owner
//   and how long ago it printed (sessionsModel.ts); each name opens the Terminal tab selected on it
//   (`terminal?session=<id>`), and so does Enter or a double-click on its row. With none, Open
//   Terminal opens the tab.
// - **Cheap.** Read again on the plugin's view event `sessions` (the core's
//   `terminal.sessions_changed`: a session started, ended or closed), when shown again, and once a
//   minute while shown, for busy and the titles; "printed … ago" is a `ui-time` the shell keeps counting.
// Bundled into dist/views/panel/sessions.js by `pnpm build`.

import {
  ROOT_ID, call, el, insert, navigate, notLoadedPage, onContext, onDispose, onEnvironmentChange, onInit, onViewEvent, poller, ReadTeller, remove, send, workspaceLink,
  type ElementNode, type RetryAction,
} from "@papote/plugin/view";
import { profilesOf, reasonOf, sessionsOf, type Profile, type Session } from "../model.ts";
import { layoutTabs } from "../restore.ts";
import { strings, type Strings } from "../strings.ts";
import { columnsOf, narrow, panelList, panelSessions, unknownProfiles, type PanelRow } from "./sessionsModel.ts";

/** The net under the events: how often the sessions are read again while the panel is shown. */
const READ_MS = 60_000;

let w: Strings = strings("en");
let size = "regular";
let columns = 2;
let started = false;
/** The sessions of the last read, in the strip's order; `null` before the first. */
let sessions: Session[] | null = null;
/** When they were read, for "printed … ago". */
let readAt = 0;
let profiles: Profile[] = [];
/** Profiles already asked for and not found (a removed custom one): not asked for again. */
const missing = new Set<string>();
let problem: string | null = null;
let drawn: string | null = null;

/** Reads the shells again when a session names one not known yet; a failure keeps what is known. */
async function knowProfiles(list: readonly Session[]): Promise<void> {
  const unknown = unknownProfiles(list, profiles).filter((p) => !missing.has(p));
  if (unknown.length === 0) return;
  try {
    profiles = profilesOf(await call("list_profiles", {})) ?? profiles;
  } catch (e) {
    console.warn(`terminal panel: the shells could not be listed: ${reasonOf(e)}`);
  }
  for (const p of unknownProfiles(list, profiles)) missing.add(p);
}

/** One read: the core's sessions and the layout's tabs, in the strip's order; `null` for an answer it cannot read. */
async function read(): Promise<Session[] | null> {
  // A layout that cannot be read leaves out the tabs a restart ended; the rest is shown.
  const [answer, tabs] = await Promise.all([call("list_sessions", {}), call("layout", {}).then(layoutTabs, () => null)]);
  const listed = sessionsOf(answer);
  if (listed === null) return null;
  const list = panelSessions(listed, tabs);
  await knowProfiles(list);
  return list;
}

/** Tells a failed read once in its toast (the sessions already read stay shown), until it changes or Retry asks again. */
const teller = new ReadTeller("read:terminal-sessions");
let asked = false;

function tell(): void {
  teller.end(problem === null ? null : w.t("panel.problem", { reason: problem }), asked, retryAction());
  asked = false;
}

/** Retry: reads again, and tells the next failure even when it is the same. */
function retryAction(): RetryAction {
  return { label: w.t("panel.tryAgain"), run: () => { asked = true; poll.refresh(); } };
}

const openTerminal = (): void => { navigate(workspaceLink(["terminal"])); };

function row(r: PanelRow, brief: boolean): ElementNode {
  const parts: ElementNode[] = [el("ui-link", { href: r.href }, [r.name]), el("ui-status", { state: r.state }, [r.stateText])];
  if (r.busy === true) parts.push(el("ui-badge", { tone: "primary", mark: true }, [w.t("panel.busy")]));
  else if (r.busy === false) parts.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("panel.idle")]));
  if (r.printedAt !== null && !brief) parts.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("panel.printed"), " ", el("ui-time", { at: r.printedAt })]));
  return el("ui-list-item", { key: r.id, icon: r.icon, detail: r.detail }, parts);
}

function body(): ElementNode {
  if (sessions === null && problem !== null) return notLoadedPage(w.t("panel.notLoaded"), retryAction(), { compact: true });
  if (sessions === null) return el("ui-empty", { title: w.t("panel.reading") }, [el("ui-spinner", {})]);
  if (sessions.length === 0) {
    return el("ui-empty", { title: w.t("panel.emptyTitle"), text: w.t("panel.emptyText"), icon: "terminal" }, [
      el("ui-button", { icon: "terminal" }, [w.t("panel.open")], { press: openTerminal }),
    ]);
  }
  const { rows, more } = panelList(sessions, profiles, w, readAt);
  const brief = narrow(columns, size);
  const foot: ElementNode[] = [];
  if (more > 0) foot.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("panel.more", { count: more })]));
  foot.push(el("ui-link", { href: workspaceLink(["terminal"]) }, [w.t("panel.open")]));
  // Enter or a double-click on a row opens what its name's link opens: one of `rows`' sessions.
  const open = ({ key }: { key: string }): void => {
    const r = rows.find((x) => x.id === key);
    if (r) navigate(r.href);
  };
  return el("ui-stack", { gap: 2 }, [
    el("ui-item-list", { label: w.t("panel.label") }, rows.map((r) => row(r, brief)), { activate: open }),
    el("ui-row", { gap: 2, justify: more > 0 ? "between" : "end", wrap: true }, foot),
  ]);
}

/** Draws the panel again when what it shows changed. */
function draw(): void {
  if (!started) return;
  const list = sessions === null ? null : panelList(sessions, profiles, w, readAt);
  const sig = JSON.stringify([w.locale, narrow(columns, size), sessions === null && problem !== null, list]);
  if (sig === drawn) return;
  const records = drawn === null ? [] : [remove(ROOT_ID, 0)];
  drawn = sig;
  records.push(insert(ROOT_ID, 0, body()));
  send(...records);
}

/** Reads on a timer while shown, never twice at once; an event during a read asks for one more after it. */
const poll = poller<Session[] | null>({
  read,
  onAnswer: (list) => {
    if (list === null) problem = w.t("panel.badAnswer");
    else {
      sessions = list;
      readAt = Date.now();
      problem = null;
    }
    tell();
    draw();
  },
  onError: (e) => {
    problem = reasonOf(e);
    tell();
    draw();
  },
  everyMs: READ_MS,
});

onInit((context, init) => {
  w = strings(init.locale);
  size = init.size;
  columns = columnsOf(context);
  started = true;
  draw();
  poll.start();
});

onContext((context) => {
  columns = columnsOf(context);
  draw();
});

onEnvironmentChange((environment) => {
  w = strings(environment.locale);
  size = environment.size;
  draw();
});

// The core says a session started, ended or closed (the backend relays its push): read again now.
onViewEvent("sessions", () => { poll.refresh(); });

onDispose(() => { poll.stop(); });
