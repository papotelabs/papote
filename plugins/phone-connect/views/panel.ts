// The Phone connect panel for the Dashboard plugin (`dashboard.panel`): a small QR code and its
// address, or why there is none. Draws only its content: the Dashboard gives it its frame. Its reads
// are controller.ts's. Bundled into dist/views/panel.js.

import { ROOT_ID, insert, navigate, onEnvironmentChange, onInit, remove, send, workspaceLink, type MutationRecord } from "@papote/plugin/view";
import { PhoneController } from "./controller.ts";
import { panelBody, type Actions } from "./screen.ts";
import { strings, type Strings } from "./strings.ts";

/** The tab's id, as `plugin.json` declares it. */
const TAB = "phone-connect";

let s: Strings = strings("en");
let drawn = false;
const phone = new PhoneController(() => s, draw);

const actions: Actions = {
  retry: () => void phone.refresh(),
  toggle: () => undefined,
  open: () => navigate(workspaceLink([TAB])),
};

function draw(): void {
  const out: MutationRecord[] = drawn ? [remove(ROOT_ID, 0)] : [];
  out.push(insert(ROOT_ID, 0, panelBody(s, phone.state, actions)));
  drawn = true;
  send(...out);
}

onEnvironmentChange(({ locale }, changed) => {
  if (!changed.includes("locale")) return;
  s = strings(locale);
  draw();
});

onInit((_context, init) => {
  s = strings(init.locale);
  draw();
  phone.start();
});
