// The demo's panel for the Dashboard plugin (`dashboard.panel`, `rolls`): the last roll, how many so
// far, a button that rolls, and one setting, the dice this panel rolls, which it keeps with the
// panel on its dashboard. The Dashboard's view hosts it in a `ui-slot`, in its own worker: it
// draws only its content (no heading, no frame), and never sees the layout or another panel.
//
// `init` gives `slot: "dashboard.panel"` and the context `{ instance, dashboard, columns, rows,
// config }`. The setting is written back with `saveConfig({ dice })`: the Dashboard saves it in its
// file and sends the context again with the new `config`, heard by `onContext`. The button follows
// the saved setting only, so the round trip shows: it reads "Roll 1d20" once the dashboard has
// saved it. A refused save puts the choice back. Rolls come from the backend's `rolled` event, as
// in the Dice tab. A panel fails the way a tab does: a failed read, roll or save is a danger toast
// (a save tells "Saving…" only when slow, `tellWrite`), and rolls never read say "Rolls not loaded"
// with Retry. Before the first roll the panel is an empty state whose one action is Roll; the dice
// choice stays under it. Bundled into dist/views/panel.js by `pnpm build`.

import {
  ROOT_ID, ReadTeller, call, el, fail, insert, notLoaded, onContext, onEnvironmentChange, onInit, onViewEvent, remove, saveConfig, send, setProp,
  setText, tellWrite, text, type ElementNode, type MutationRecord, type WireText,
} from "@papote/plugin/view";
import { ROLLED, type History, type Roll } from "../shared/types.ts";
import { isHistory } from "./checks.ts";
import { diceText, whyPlain } from "./faces.ts";
import { reason } from "./reason.ts";
import { DEFAULT_DICE, DICE_CHOICES, diceArgs, isDiceChoice, readContext, saveFailure, type DiceChoice } from "./panelConfig.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
/** The dice the dashboard has saved for this panel: what the button rolls. */
let saved: DiceChoice = DEFAULT_DICE;
let last: History | null = null;
/** The first read failed: the panel says so, with Retry. */
let unread = false;
let rolling = false;
let page: ReturnType<typeof build> | null = null;
const rollsRead = new ReadTeller("demo-panel-rolls");

const options = () => DICE_CHOICES.map((d) => ({ value: d, label: d }));

/** The dice choice: a row of buttons, which the shell draws as a select in a narrow panel (`collapse`). */
function makeChoice(): ElementNode<"ui-segmented"> {
  return el("ui-segmented", { value: saved, label: s.t("panelDice"), options: options(), collapse: true }, [], { change: ({ value }) => void choose(value) });
}

/** What the panel's content shows: reading, not loaded, no roll yet, or the last roll. */
type Shown = "reading" | "unread" | "empty" | "rolls";

function build() {
  const box = el("ui-stack", { gap: 2 }, []);
  const choice = makeChoice();
  const root = el("ui-stack", { gap: 2 }, [box, choice]);
  return {
    root, box, choice,
    /** What `box` holds; null before its first content. */
    shown: null as Shown | null,
    rollButton: null as ElementNode<"ui-button"> | null,
    rollLabel: null as WireText | null,
    stat: null as ElementNode<"ui-stat"> | null,
    count: null as WireText | null,
  };
}

type Page = ReturnType<typeof build>;

const shownNow = (): Shown => (last === null ? (unread ? "unread" : "reading") : last.recent[0] ? "rolls" : "empty");
const rollText = () => s.t("panelRoll", { dice: saved });
const statValue = (newest: Roll) => s.count(newest.total);
function statHint(newest: Roll): string {
  const dice = s.t("panelLastDetail", { dice: s.t("dice", { count: newest.count, sides: newest.sides }), rolls: diceText(s, newest) });
  return [dice, whyPlain(s, newest)].filter(Boolean).join(" ");
}

/** The panel's one action, Roll the saved dice; disabled while a roll runs. */
function makeRoll(p: Page): ElementNode<"ui-button"> {
  p.rollLabel = text(rollText());
  p.rollButton = el("ui-button", { tone: "primary", icon: "dices", ...(rolling ? { disabled: true } : {}) }, [p.rollLabel], { press: () => void roll() });
  return p.rollButton;
}

/** The content for `shown`, its live nodes kept in `p`. */
function content(p: Page, shown: Shown): ElementNode {
  Object.assign(p, { rollButton: null, rollLabel: null, stat: null, count: null });
  if (shown === "unread") return notLoaded(s.t("rollsNotLoaded"), { label: s.t("retry"), run: () => void refresh(true) });
  if (shown === "reading") return el("ui-empty", { title: s.t("readingRolls") }, [el("ui-spinner", { label: s.t("readingRolls") })]);
  const newest = last?.recent[0];
  if (shown === "empty" || !last || !newest) return el("ui-empty", { icon: "dices", title: s.t("panelNone"), text: s.t("panelNoneDetail") }, [makeRoll(p)]);
  p.stat = el("ui-stat", { label: s.t("lastRoll"), value: statValue(newest), hint: statHint(newest) });
  p.count = text(s.plural("rollsSoFar", last.count));
  // A stretched stack: the stat takes the panel's whole width, whatever the roll; the row keeps the button to its own width.
  return el("ui-stack", { gap: 2 }, [p.stat, el("ui-text", { emphasis: "low", size: "small" }, [p.count]), el("ui-row", {}, [makeRoll(p)])]);
}

/**
 * The records that bring the content in line with what was read. While it shows the same thing,
 * its nodes are updated in place, so the Roll or Retry button keeps the keyboard focus; else the
 * content is replaced (the first roll moves Roll from the empty state to under the stat).
 */
function update(p: Page): MutationRecord[] {
  const next = shownNow();
  if (next !== p.shown) {
    const out: MutationRecord[] = p.shown === null ? [] : [remove(p.box, 0)];
    p.shown = next;
    out.push(insert(p.box, 0, content(p, next)));
    return out;
  }
  const out: MutationRecord[] = p.rollLabel ? [setText(p.rollLabel, rollText())] : [];
  const newest = last?.recent[0];
  if (p.stat && p.count && last && newest) {
    out.push(setProp(p.stat, "value", statValue(newest)), setProp(p.stat, "hint", statHint(newest)), setText(p.count, s.plural("rollsSoFar", last.count)));
  }
  return out;
}

function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root), ...update(page));
  return out;
}

/** Shows what was read: in place while the content shows the same thing. */
function draw(history: History | null = last): void {
  last = history;
  const out = page ? update(page) : [];
  if (out.length > 0) send(...out);
}

/** The person picked dice: ask the dashboard to keep them; the button changes when it has. A refusal is a toast. */
async function choose(value: string): Promise<void> {
  if (!page || !isDiceChoice(value) || value === saved) return;
  const choice = page.choice;
  const telling = tellWrite("demo-panel-save", s.t("panelSaving"));
  try {
    await saveConfig({ dice: value });
    telling.done(s.t("panelSaved"));
  } catch (error) {
    const why = saveFailure(error);
    telling.failed(s.t(why.key, { reason: why.reason }));
    if (page?.choice === choice) send(setProp(choice, "value", saved));
  }
}

async function roll(): Promise<void> {
  if (!page?.rollButton || rolling) return;
  rolling = true;
  send(setProp(page.rollButton, "disabled", true));
  try {
    // No redraw here: the backend's `rolled` event redraws every view of the plugin.
    await call("roll", diceArgs(saved));
  } catch (error) {
    fail(s.t("rollFailed", { reason: reason(error) }), { id: "demo-panel-roll" });
  } finally {
    rolling = false;
    // The panel may have been drawn again during the call: enable the button shown now.
    if (page?.rollButton) send(setProp(page.rollButton, "disabled", null));
  }
}

/** Reads the rolls; a failure is a toast, told again only when new or asked (Retry), and the roll shown stays. */
async function refresh(asked: boolean): Promise<void> {
  let failure: string | null = null;
  try {
    const history = await call<unknown>("history");
    if (isHistory(history)) last = history;
    else failure = s.t("readFailed", { reason: s.t("backendOther") });
  } catch (error) {
    failure = s.t("readFailed", { reason: reason(error) });
  }
  rollsRead.end(failure, asked, { label: s.t("retry"), run: () => void refresh(true) });
  unread = last === null;
  draw();
}

/** The saved dice changed (this panel's save, or the file changed under it): the button and the choice follow. */
function useContext(context: unknown): void {
  const next = readContext(context).config.dice;
  const changed = next !== saved;
  saved = next;
  if (!changed || !page) return;
  // The button's label changes in place: a focused Roll keeps the focus.
  send(setProp(page.choice, "value", saved), ...update(page));
}

onViewEvent(ROLLED, async (data) => {
  if (isHistory(data)) draw(data);
  else await refresh(false);
});

onContext(useContext);

// A new language draws the panel again in its words; the shell swaps the choice for a select when narrow.
onEnvironmentChange(({ locale }, changed) => {
  if (changed.includes("locale")) {
    s = strings(locale);
    send(...drawPage());
  }
});

onInit(async (context, init) => {
  s = strings(init.locale);
  saved = readContext(context).config.dice;
  send(...drawPage());
  await refresh(false);
});
