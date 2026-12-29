// @vitest-environment jsdom
// The system's file picker answers for the press that opened it, however long its dialog stayed
// open (api/trustedInput.ts `pickerOpened`, ui/lib/pickFiles.ts): Settings' avatar sends
// `settings.set` right after the file is chosen, which needs the person's press once plugin code
// has run. jsdom makes no trusted event: `trustEventsForTests` says which events are the person's.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PLUGIN_VIEW, PRESS_WINDOW_MS, personPressedFor, trustEventsForTests } from "../src/api/trustedInput";
import { notePluginCodeRan, resetPluginCodeRanForTests } from "../src/state/pageViews";
import { pickFiles } from "../src/ui/lib/pickFiles";

let clock = 1000;
const persons = new WeakSet<Event>();
const ZONE = { kind: "zone" } as const;

beforeEach(() => {
  clock = 1000;
  trustEventsForTests((e) => persons.has(e), () => clock);
  notePluginCodeRan();
});

afterEach(() => {
  vi.restoreAllMocks();
  document.body.innerHTML = "";
  resetPluginCodeRanForTests();
  trustEventsForTests(null);
});

function event(type: string, person: boolean): Event {
  const e = new Event(type, { bubbles: true, cancelable: true });
  if (person) persons.add(e);
  return e;
}

/** A button in Settings (a press zone), or in a plugin's page view inside it with `inView`. */
function settingsButton(inView = false): HTMLButtonElement {
  const settings = document.createElement("div");
  settings.id = "settings";
  const button = document.createElement("button");
  if (inView) {
    const view = document.createElement("div");
    view.setAttribute("data-view-runtime", "page");
    expect(view.matches(PLUGIN_VIEW)).toBe(true);
    view.append(button);
    settings.append(view);
  } else {
    settings.append(button);
  }
  document.body.append(settings);
  return button;
}

/** Opens the picker with the system's dialog stubbed: answers the input the dialog would answer on. */
function openPicker(): { input: HTMLInputElement; picked: Promise<File[]> } {
  const click = vi.spyOn(HTMLInputElement.prototype, "click").mockImplementation(() => undefined);
  const picked = pickFiles({ accept: "image/png", multiple: false });
  const input = click.mock.contexts[0];
  if (!(input instanceof HTMLInputElement)) throw new Error("the picker opened no input");
  return { input, picked };
}

describe("the file picker's answer", () => {
  it("counts as the person's press where the opening press landed, after a long dialog", async () => {
    settingsButton().dispatchEvent(event("click", true));
    const { input, picked } = openPicker();
    clock += PRESS_WINDOW_MS * 4;
    expect(personPressedFor(ZONE)).toBe(false);
    input.dispatchEvent(event("change", true));
    await picked;
    expect(personPressedFor(ZONE)).toBe(true);
    clock += PRESS_WINDOW_MS + 1;
    expect(personPressedFor(ZONE)).toBe(false);
  });

  it("counts for nothing when a script dispatched the change", async () => {
    settingsButton().dispatchEvent(event("click", true));
    const { input, picked } = openPicker();
    clock += PRESS_WINDOW_MS * 4;
    input.dispatchEvent(event("change", false));
    await picked;
    expect(personPressedFor(ZONE)).toBe(false);
  });

  it("counts for nothing when no press of the person's opened it", async () => {
    settingsButton().dispatchEvent(event("click", false));
    const { input, picked } = openPicker();
    input.dispatchEvent(event("change", true));
    await picked;
    expect(personPressedFor(ZONE)).toBe(false);
  });

  it("counts for nothing when the opening press was too long ago", async () => {
    settingsButton().dispatchEvent(event("click", true));
    clock += PRESS_WINDOW_MS + 1;
    const { input, picked } = openPicker();
    input.dispatchEvent(event("change", true));
    await picked;
    expect(personPressedFor(ZONE)).toBe(false);
  });

  it("counts for nothing when the opening press was in a plugin's page view", async () => {
    settingsButton(true).dispatchEvent(event("click", true));
    const { input, picked } = openPicker();
    input.dispatchEvent(event("change", true));
    await picked;
    expect(personPressedFor(ZONE)).toBe(false);
  });
});
