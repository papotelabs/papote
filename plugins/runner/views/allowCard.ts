// The card an agent leaves in the conversation to have a script allowed (`conversation.card`, kind
// `allow`; backend `plugin_allow.rs`): `ask_allow`'s, and `start`'s or `restart`'s of a script
// that needs the person's OK. It shows what Allow covers as the Runner tab's **Needs your OK**
// does (the program and each argument, the folder, the environment, the worktree mark, who saved
// it, the line allowed before beside the new one), **Allow**, **Decline** and a link to the script
// in the tab.
//
// - `context.data` is the script as the agent's call found it, fixed once shown. **Allow** and
//   **Decline** send its `digest`, so a line changed since is refused (`changed`) and never
//   allowed unseen.
// - **Decline** is kept by the backend (`decline`): the card then says so with only the link to
//   the tab, where Allow remains, and agents are told not to ask for that line again.
// - What the card says now is read from the backend (`script`, which never asks the core) when
//   it is drawn, after a click and on `scripts.changed`: drawn again later it shows the script
//   allowed (by the person or an agent), declined, changed or gone, never the stale data's state.
// - The card's calls are the person's clicks; the backend's `allow` records them as the person's.
// Bundled into dist/views/allowCard.js by `pnpm build`.

import {
  ROOT_ID, call, el, insert, onEnvironmentChange, onInit, onViewEvent, onVisibilityChange, remove, send, type Child, type ElementNode,
} from "@papote/plugin/view";
import { allowedByText, changedLines, exactLines, notCovered, waitText } from "./detail.ts";
import { message, why } from "./errors.ts";
import { asCard, cardHref, offersAllow, phaseAfterRefusal, phaseOf, scriptNow, type Phase } from "./allowCardModel.ts";
import type { ValidScript } from "./model.ts";
import { strings, type Strings } from "./strings.ts";

/** The file the scripts are in, as the tab names it. */
const PATH = ".papote/runner/runner.json";

let w: Strings = strings("en");
let card: ValidScript | null = null;
let phase: Phase = { kind: "reading" };
/** Why the last read, Allow or Decline failed, in words; null when it did not. */
let problem: string | null = null;
let busy = false;
let drawn = false;

/** What the card says of the script now, under what it allows. */
function phaseView(c: ValidScript): Child[] {
  switch (phase.kind) {
    case "reading":
      return problem === null ? [el("ui-text", { size: "small", emphasis: "low" }, [w.t("card.reading", { name: c.name })])] : [];
    case "allowed": {
      const text = phase.by ? w.t("card.allowedBy", { by: allowedByText(phase.by, w, Date.now()), name: c.name }) : w.t("card.allowed", { name: c.name });
      return [el("ui-panel", { tone: "success" }, [el("ui-text", { size: "small" }, [text])])];
    }
    case "changed":
      return [el("ui-panel", { tone: "warning" }, [el("ui-text", { size: "small" }, [w.t("card.changed", { name: c.name })])])];
    case "gone":
      return [el("ui-panel", { tone: "warning" }, [el("ui-text", { size: "small" }, [w.t("card.gone", { name: c.name })])])];
    default:
      return [];
  }
}

function view(): ElementNode {
  const c = card;
  if (!c) return el("ui-text", { emphasis: "low" }, [w.t("card.unreadable")]);
  const link = el("ui-link", { href: cardHref(c.name) }, [w.t("card.open")]);
  // Declined: nothing left to decide here, so only that and the way to the tab, where Allow remains.
  if (phase.kind === "declined") return el("ui-stack", { gap: 2 }, [el("ui-text", {}, [w.t("card.declined", { name: c.name })]), el("ui-row", {}, [link])]);
  const actions: ElementNode[] = [];
  if (offersAllow(phase)) {
    const off = busy || (phase.kind === "reading" && problem === null);
    actions.push(
      el("ui-button", { tone: "primary", icon: "lock", disabled: off }, [w.t("allow")], { press: () => void answer("allow") }),
      el("ui-button", { emphasis: "low", disabled: off }, [w.t("decline")], { press: () => void answer("decline") }),
    );
  }
  actions.push(link);
  return el("ui-stack", { gap: 3 }, [
    el("ui-heading", { level: 3 }, [c.allowed ? w.t("ok.changedTitle", { name: c.name }) : w.t("ok.newTitle", { name: c.name })]),
    el("ui-text", { size: "small" }, [waitText(c, PATH, w, true)]),
    c.allowed ? changedLines(c.allowed, c, w) : exactLines(c, w),
    ...notCovered(c, w),
    ...phaseView(c),
    ...(problem === null ? [] : [el("ui-text", { size: "small", tone: "danger" }, [problem])]),
    el("ui-row", { gap: 3, wrap: true, align: "center" }, actions),
  ]);
}

function draw(): void {
  const records = drawn ? [remove(ROOT_ID, 0)] : [];
  drawn = true;
  records.push(insert(ROOT_ID, 0, view()));
  send(...records);
}

/** Reads the script as the file holds it now. */
async function read(): Promise<void> {
  const c = card;
  if (!c) return;
  try {
    const now = scriptNow(await call("script", { name: c.name }));
    if (now === undefined) problem = w.t("card.readProblem", { name: c.name, reason: w.t("card.badAnswer") });
    else {
      phase = phaseOf(c, now);
      problem = null;
    }
  } catch (e) {
    problem = w.t("card.readProblem", { name: c.name, reason: message(e) });
  }
  draw();
}

/** **Allow** or **Decline**: the card's line, by its digest; a line changed since is refused. */
async function answer(handler: "allow" | "decline"): Promise<void> {
  const c = card;
  if (!c || busy) return;
  busy = true;
  problem = null;
  draw();
  try {
    const now = scriptNow(await call(handler, { name: c.name, digest: c.digest }));
    const said: Phase = handler === "allow" ? { kind: "allowed", by: null } : { kind: "declined" };
    phase = now === undefined ? said : phaseOf(c, now);
  } catch (e) {
    const after = phaseAfterRefusal(e);
    if (after) phase = after;
    else problem = w.t(handler === "allow" ? "card.failed" : "card.declineFailed", { name: c.name, reason: why(e, w) });
  }
  busy = false;
  draw();
}

onInit(({ data }, init) => {
  w = strings(init.locale);
  card = asCard(data);
  draw();
  void read();
});

onEnvironmentChange(({ locale }, changed) => {
  if (!changed.includes("locale")) return;
  w = strings(locale);
  draw();
});

onViewEvent("scripts.changed", () => {
  if (!busy) void read();
});

// Scrolled back into sight: read again, in case an event came while the card was not running.
onVisibilityChange((shown) => {
  if (shown && !busy) void read();
});
