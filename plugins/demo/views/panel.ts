// The demo's panel for the Dashboard plugin (`dashboard.panel`, `rolls`): the last roll, how many so
// far, a button that rolls, and one setting, the dice this panel rolls, which it keeps with the
// panel on its dashboard. The Dashboard's view hosts it in a `ui-slot`, in its own worker: it
// draws only its content (no heading, no frame), and never sees the layout or another panel.
//
// `init` gives `slot: "dashboard.panel"` and the context `{ instance, dashboard, columns, rows,
// config }`. The setting is written back with `saveConfig({ dice })`: the Dashboard saves it in its
// file and sends the context again with the new `config`, heard by `onContext`. The button follows
// the saved setting only, so the round trip shows: it reads "Roll 1d20" once the dashboard has
// saved it. A refused save puts the choice back and says why. Rolls come from the backend's
// `rolled` event, as in the Dice tab. Bundled into dist/views/panel.js by `pnpm build`.

import {
  ROOT_ID, call, el, insert, onContext, onEnvironmentChange, onInit, onViewEvent, remove, saveConfig, send, setProp, setText, text,
  type ElementNode, type MutationRecord, type Tone,
} from "@papote/plugin/view";
import { ROLLED, type History } from "../shared/types.ts";
import { isHistory } from "./checks.ts";
import { diceText, whyPlain } from "./faces.ts";
import { reason } from "./reason.ts";
import { DEFAULT_DICE, DICE_CHOICES, diceArgs, isDiceChoice, readContext, saveFailure, type DiceChoice } from "./panelConfig.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
/** The dice the dashboard has saved for this panel: what the button rolls. */
let saved: DiceChoice = DEFAULT_DICE;
let compact = false;
let last: History | null = null;
let page: ReturnType<typeof build> | null = null;

const options = () => DICE_CHOICES.map((d) => ({ value: d, label: d }));

/** The dice choice: a row of buttons, or a select in a narrow panel. */
function makeChoice(): ElementNode<"ui-segmented"> | ElementNode<"ui-select"> {
  const props = { value: saved, label: s.t("panelDice"), options: options() };
  const on = { change: ({ value }: { value: string }) => void choose(value) };
  return compact ? el("ui-select", props, [], on) : el("ui-segmented", props, [], on);
}

function build() {
  const total = text(s.t("probing"));
  const detail = text("");
  const count = text("");
  const status = text("");
  const statusLine = el("ui-text", { size: "small" }, [status]);
  const rollLabel = text(s.t("panelRoll", { dice: saved }));
  const rollButton = el("ui-button", { tone: "primary", icon: "dices" }, [rollLabel], { press: () => void roll() });
  const choice = makeChoice();
  const root = el("ui-stack", { gap: 2 }, [
    el("ui-row", { gap: 2, align: "center", wrap: true }, [
      el("ui-text", { emphasis: "high", size: "large" }, [total]),
      el("ui-text", { emphasis: "low" }, [detail]),
    ]),
    el("ui-text", { emphasis: "low", size: "small" }, [count]),
    el("ui-stack", { gap: 2, align: "start" }, [rollButton, choice]),
    statusLine,
  ]);
  return { root, total, detail, count, status, statusLine, rollLabel, rollButton, choice };
}

function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = page ? [remove(ROOT_ID, 0)] : [];
  page = build();
  out.push(insert(ROOT_ID, 0, page.root));
  return out;
}

/** Draws the last roll and the count. */
function draw(history: History): void {
  last = history;
  if (!page) return;
  const newest = history.recent[0];
  send(
    setText(page.total, newest ? s.t("panelLast", { total: newest.total }) : s.t("panelNone")),
    setText(page.detail, newest ? [
      s.t("panelLastDetail", { dice: s.t("dice", { count: newest.count, sides: newest.sides }), rolls: diceText(s, newest) }),
      whyPlain(s, newest),
    ].filter(Boolean).join(" ") : s.t("panelNoneDetail")),
    setText(page.count, s.plural("rollsSoFar", history.count)),
  );
}

function say(line: string, tone: Tone | null = null): void {
  if (page) send(setText(page.status, line), setProp(page.statusLine, "tone", tone));
}

/** The person picked dice: ask the dashboard to keep them; the button changes when it has. */
async function choose(value: string): Promise<void> {
  if (!page || !isDiceChoice(value) || value === saved) return;
  const choice = page.choice;
  say(s.t("panelSaving"));
  try {
    await saveConfig({ dice: value });
    say(s.t("panelSaved"), "success");
  } catch (error) {
    const why = saveFailure(error);
    say(s.t(why.key, { reason: why.reason }), "danger");
    if (page?.choice === choice) send(setProp(choice, "value", saved));
  }
}

async function roll(): Promise<void> {
  const p = page;
  if (!p) return;
  send(setProp(p.rollButton, "disabled", true));
  try {
    // No redraw here: the backend's `rolled` event redraws every view of the plugin.
    await call("roll", diceArgs(saved));
  } catch (error) {
    say(s.t("rollFailed", { reason: reason(error) }), "danger");
  } finally {
    // The page may have been built again during the call: its nodes are gone, so write only to the page shown.
    if (page === p) send(setProp(p.rollButton, "disabled", null));
  }
}

async function refresh(): Promise<void> {
  try {
    const history = await call<unknown>("history");
    if (isHistory(history)) draw(history);
    else say(s.t("readFailed", { reason: s.t("probeOther") }), "danger");
  } catch (error) {
    say(s.t("readFailed", { reason: reason(error) }), "danger");
  }
}

/** The saved dice changed (this panel's save, or the file changed under it): the button and the choice follow. */
function useContext(context: unknown): void {
  const next = readContext(context).config.dice;
  const changed = next !== saved;
  saved = next;
  if (!changed || !page) return;
  send(setText(page.rollLabel, s.t("panelRoll", { dice: saved })), setProp(page.choice, "value", saved));
}

onViewEvent(ROLLED, async (data) => {
  if (isHistory(data)) draw(data);
  else await refresh();
});

onContext(useContext);

// A narrower or wider panel swaps the choice; a new language draws the panel again in its words.
onEnvironmentChange(({ size, locale }, changed) => {
  const nextCompact = size === "compact";
  if (changed.includes("locale") || nextCompact !== compact) {
    s = strings(locale);
    compact = nextCompact;
    send(...drawPage());
    if (last) draw(last);
  }
});

onInit(async (context, init) => {
  s = strings(init.locale);
  compact = init.size === "compact";
  saved = readContext(context).config.dice;
  send(...drawPage());
  await refresh();
});
