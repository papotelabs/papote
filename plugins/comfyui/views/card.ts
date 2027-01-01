// The image card (`conversation.card` `image`): the image a `generate` call made, or where it is
// while it is made, with its facts and buttons, and what the model received folded to its first
// line. The card's data is fixed when the tool answered; the run is read live from the backend,
// so a card shows the image once it ends, its variations, and a cancel. Bundled into
// dist/views/card.js.

import { ROOT_ID, Region, el, insert, navigate, onEnvironmentChange, onInit, remove, send, type MutationRecord } from "@papote/plugin/view";
import { cardDataOf, type CardData } from "../shared/types.ts";
import { controller, type Controller } from "./imageController.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let data: CardData | null = null;
let ctl: Controller | null = null;
let missing: string | null = null;
let region: Region | null = null;

const small = (text: string) => el("ui-text", { size: "small", emphasis: "low" }, [text]);

function body() {
  if (!data) return small(s.t("cardOld"));
  if (missing !== null && ctl === null) return small(s.t("cardGone"));
  return ctl?.draw() ?? small(s.t("readingState"));
}

function redraw(): void {
  if (region) send(...region.fill(body()));
}

function drawPage(): MutationRecord[] {
  const out: MutationRecord[] = region ? [remove(ROOT_ID, 0)] : [];
  region = new Region({ gap: 0 });
  out.push(insert(ROOT_ID, 0, region.node), ...region.fill(body()));
  return out;
}

onEnvironmentChange(({ locale }, changed) => {
  if (!changed.includes("locale")) return;
  s = strings(locale);
  send(...drawPage());
});

onInit((context, init) => {
  s = strings(init.locale);
  data = cardDataOf(context.data);
  send(...drawPage());
  if (!data || ctl) return;
  const job = data.job;
  ctl = controller({
    job,
    shown: 0,
    received: data.received,
    strings: () => s,
    redraw,
    missing: (why) => {
      // A run no longer kept, or a backend that cannot answer: said once, in the card's place.
      missing = why;
      ctl?.stop();
      ctl = null;
      redraw();
    },
    open: (n) => navigate({ route: `papote:comfyui/image/${job}/${n + 1}` }),
  });
});
