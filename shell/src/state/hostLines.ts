// What a plugin's `permissions.host` says on the add card, the Add confirmation and its store
// page (wiki: Screenshot plugin, "6. Permissions: permissions.host"; Automated notes, "The host
// capability" for `automation`): one line per capability, word for word from the wiki, and the
// large mark the core computed (`hostFlags`).
// Pure, so it is tested without a page.

import type { HostCapability } from "@bindings/HostCapability";
import type { HostFlag } from "@bindings/HostFlag";
import { isRecord } from "../api/patch";

/** English for now, in one place (wiki: UI component guidelines, "Until the layer exists"). */
export const HOST_WORDS: Record<HostCapability, string> = {
  "capture.window": "Can read what Papote shows, to take screenshots",
  "capture.screen": "Can read everything on your screen when you ask for a screenshot, including what Papote cannot know is secret",
  "clipboard.write": "Can put things on your clipboard",
  browser: "Drives a browser signed in with your Papote profile: it can open pages, read them and act on sites where you signed in, and reach your network",
  globalKey: "Takes a key from every program while Papote runs",
  "browser.person": "Acts as you in that browser from its own views, at any time they are shown: any site you signed in to, your local files and your private network, with no address asked",
  terminal: "Runs shells on your computer as you, in terminals you and agents can type into: any program and any file you can reach, and your network outside Papote's proxy",
  "terminal.person": "Acts as you in those terminals from its own views, at any time they are shown: opens shells as you, types into every session, yours and the agents', and reads them all",
  run: "Runs your project's commands on your computer as you: any program and any file you can reach, with your environment, and your network outside Papote's proxy",
  "run.person": "From the Runner tab, starts, stops and reads any run as you",
  automation: "Has agents run on their own on your computer, on a schedule, with their tools, and pays for it from your providers",
  reveal: "Can show a folder in your file manager when you press a button",
  "conversations.read": "Sees this workspace's conversations: their titles, states, tags, agents and costs, never what is said in them",
  "provider.detect": "Can have Papote check its own provider again, as the Detect button does, so the model lists show the models it added or removed",
};

/** The label beside a capability the core flags large. */
export const HOST_LARGE = "large permission";

/** The row's title on the add card (a short `dt`) and on the store page. */
export const HOST_LABEL = "System";
export const HOST_TITLE = "Asks Papote to";

/** Whether `value` is a capability this shell knows. */
export function isHostCapability(value: unknown): value is HostCapability {
  return typeof value === "string" && Object.hasOwn(HOST_WORDS, value);
}

/** The `hostFlags` of a plan or card; none when absent or unreadable (a card written before them), a bad entry left out. */
export function hostFlagsOf(value: unknown): HostFlag[] {
  if (!Array.isArray(value)) return [];
  const out: HostFlag[] = [];
  for (const item of value as unknown[]) {
    if (!isRecord(item) || !isHostCapability(item.capability)) continue;
    out.push({ capability: item.capability, large: item.large === true });
  }
  return out;
}

/** Whether the core flagged `capability` large; a capability it did not list is not. */
export function hostIsLarge(flags: readonly HostFlag[], capability: string): boolean {
  return flags.some((f) => f.capability === capability && f.large);
}
