// The view drawing this plugin's "dice" cards in a conversation. It gets the card in `init`:
// `context.data` is what the tool result put in the card (a `Roll`), fixed once shown, so the
// view draws once and has nothing to update. Its words come from the tab's `strings.ts`, in the
// locale `init` gives. Bundled into dist/cards/dice.js by `pnpm build`.

import { ROOT_ID, el, insert, onEnvironmentChange, onInit, remove, send } from "@papote/plugin/view";
import type { Roll } from "../shared/types.ts";
import { isRoll } from "../views/checks.ts";
import { dieText, whyPlain } from "../views/faces.ts";
import { strings, type Strings } from "../views/strings.ts";

// The faces are lent by dice-faces through the demo's slot `demo.face`: the backend puts them on the roll
// (see views/faces.ts), so without that plugin the card shows plain numbers, and says why.
function card(s: Strings, roll: Roll) {
  const { count, sides, rolls, total } = roll;
  const why = whyPlain(s, roll);
  return el("ui-stack", { gap: 2 }, [
    el("ui-row", { gap: 2, wrap: true }, [
      el("ui-badge", { icon: "dices" }, [s.t("dice", { count, sides })]),
      ...rolls.map((_, i) => el("ui-badge", { tone: "primary" }, [dieText(s, roll, i)])),
    ]),
    el("ui-text", { emphasis: "high" }, [s.t("cardTotal", { total })]),
    ...(why ? [el("ui-text", { emphasis: "low", size: "small" }, [why])] : []),
  ]);
}

/** The card in the words of `locale`, or why it cannot be shown. */
function view(data: unknown, locale: string) {
  const s = strings(locale);
  return isRoll(data) ? card(s, data) : el("ui-text", { emphasis: "low" }, [s.t("cardUnreadable")]);
}

// A card's context is `{ id, kind, data }` (CardContext). When the locale changes, it is drawn
// again in the new words.
onInit(({ data }, init) => {
  send(insert(ROOT_ID, 0, view(data, init.locale)));
  onEnvironmentChange(({ locale }, changed) => {
    if (changed.includes("locale")) send(remove(ROOT_ID, 0), insert(ROOT_ID, 0, view(data, locale)));
  });
});
