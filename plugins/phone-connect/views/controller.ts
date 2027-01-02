// What a Phone connect view knows of the server's phone pairing and how it changes it. The calls go
// to Papote itself (`papote:phone.*` host calls, which the shell sends to the server's `phone.*`
// methods), never to a backend: the plugin has none. The server sends `phone.changed`, but a view is
// not told of it, so the view reads again every POLL_MS while it shows, and after each change.
// Holds the answer (whose `url` carries the access key) in memory only.

import { call, reason, toast } from "@papote/plugin/view";
import { readPairing, type Pairing } from "./model.ts";
import type { Strings } from "./strings.ts";

/** How often a shown view reads the pairing again, in milliseconds. */
export const POLL_MS = 5000;

/** What a view draws: reading, not read, or the pairing (and whether a change is under way). */
export type PhoneState =
  | { kind: "loading" }
  | { kind: "failed"; message: string }
  | { kind: "ready"; pairing: Pairing; busy: boolean };

export class PhoneController {
  state: PhoneState = { kind: "loading" };
  private timer: ReturnType<typeof setInterval> | null = null;

  private readonly words: () => Strings;
  private readonly changed: () => void;

  /** `words` is read at each use, so a locale change reaches it; `changed` is called after each new state. */
  constructor(words: () => Strings, changed: () => void) {
    this.words = words;
    this.changed = changed;
  }

  /** Reads the pairing, then tells `changed`. A read that fails keeps the pairing read before. */
  async refresh(): Promise<void> {
    await this.read("phone.pairing");
  }

  /** Turns the LAN listener on or off; a failure is told in a toast and the state kept. */
  async set(enable: boolean): Promise<void> {
    if (this.state.kind !== "ready" || this.state.busy) return;
    this.state = { ...this.state, busy: true };
    this.changed();
    try {
      await this.read(enable ? "phone.enable" : "phone.disable", true);
    } finally {
      if (this.state.kind === "ready") this.state = { ...this.state, busy: false };
      this.changed();
    }
  }

  /** Reads now and then every POLL_MS; `stop` ends it. */
  start(): void {
    this.stop();
    void this.refresh();
    this.timer = setInterval(() => {
      if (this.state.kind === "ready" && this.state.busy) return;
      void this.refresh();
    }, POLL_MS);
  }

  stop(): void {
    if (this.timer !== null) clearInterval(this.timer);
    this.timer = null;
  }

  private async read(method: "phone.pairing" | "phone.enable" | "phone.disable", told = false): Promise<void> {
    const s = this.words();
    let failure: string | null = null;
    try {
      const pairing = readPairing(await call(`papote:${method}`));
      if (pairing === null) throw new Error(s.t("unreadable"));
      this.state = { kind: "ready", pairing, busy: this.state.kind === "ready" && this.state.busy };
      if (told) toast(s.t(pairing.enabled ? "turnedOn" : "turnedOff"), { id: "phone-change" });
    } catch (error) {
      failure = reason(error);
    }
    if (failure !== null) {
      if (told) toast(s.t("changeFailed", { reason: failure }), { id: "phone-change", tone: "danger" });
      else if (this.state.kind !== "ready") this.state = { kind: "failed", message: s.t("readFailed", { reason: failure }) };
    }
    this.changed();
  }
}
