// The Phone connect tab: a QR code that opens Papote on a phone, signed in, for the desktop app's
// own server (a LAN listener the person switches on) or a remote backend (always on). The state
// and its reads are controller.ts, what is drawn is screen.ts. Bundled into dist/views/tab.js.

import { ROOT_ID, el, insert, onEnvironmentChange, onInit, remove, send, type MutationRecord } from "@papote/plugin/view";
import { PhoneController } from "./controller.ts";
import { tabBody, type Actions } from "./screen.ts";
import { strings, type Strings } from "./strings.ts";

let s: Strings = strings("en");
let drawn = false;
const phone = new PhoneController(() => s, draw);

const actions: Actions = {
  retry: () => void phone.refresh(),
  toggle: (checked) => void phone.set(checked),
  open: () => undefined,
};

function draw(): void {
  const out: MutationRecord[] = drawn ? [remove(ROOT_ID, 0)] : [];
  // The header first: the shell keeps a tab's first `ui-page-header` in view as the page scrolls.
  const header = el("ui-page-header", { title: s.t("title"), icon: "smartphone" });
  out.push(insert(ROOT_ID, 0, el("ui-stack", { gap: 0 }, [header, el("ui-stack", { gap: 3, pad: 3 }, [tabBody(s, phone.state, actions)])])));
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
