// The card a mockup tool leaves in the conversation (`conversation.card`, kind `mockup`): the
// mockup's name and kind, its picture (the same fenced block a Wiki page holds, drawn by this
// plugin's render frame), and a link that opens it in the Mockups tab. `context.data` is what the
// tool put in the card, fixed once shown: the mockup as it was then, even if it changes later.

import { ROOT_ID, el, insert, onEnvironmentChange, onInit, remove, send } from "@papote/plugin/view";
import { fenceOf } from "../shared/format.ts";
import { asCardData } from "../shared/types.ts";
import { KIND_ICONS, mockupHref } from "./model.ts";
import { words } from "./strings.ts";

function view(data: unknown, locale: string) {
  const w = words(locale);
  const card = asCardData(data);
  if (!card) return el("ui-text", { emphasis: "low" }, [w.t("cardUnreadable")]);
  return el("ui-stack", { gap: 2 }, [
    el("ui-row", { gap: 2, align: "center", justify: "between", wrap: true }, [
      el("ui-row", { gap: 2, align: "center" }, [el("ui-badge", { icon: KIND_ICONS[card.kind] }, [w.kind(card.kind)]), el("ui-text", { emphasis: "high" }, [card.name])]),
      el("ui-link", { href: mockupHref(card.id) }, [w.t("openInMockups")]),
    ]),
    el("ui-markdown", { text: fenceOf(card.kind, card.source) }),
  ]);
}

onInit(({ data }, init) => {
  send(insert(ROOT_ID, 0, view(data, init.locale)));
  onEnvironmentChange(({ locale }, changed) => {
    if (changed.includes("locale")) send(remove(ROOT_ID, 0), insert(ROOT_ID, 0, view(data, locale)));
  });
});
