// The tab's actions on Ollama, each one call of the backend: start and stop the server, load,
// unload, update and delete a model, start and cancel a download. What is pressed is marked busy
// until the answer comes, so its button is held; a failure is a toast in the danger tone (never
// text in the page), with Retry where trying again makes sense. What lasts longer than the call
// (the download, a start, a slow load, a delete) is followed by the backend's timer, whose events
// the tab listens to (ollama.ts).

import { sentence } from "@papote/plugin/provider";
import { ask, fail, isObject, started } from "@papote/plugin/view";
import { downloadOf, type Download } from "../shared/types.ts";
import type { Strings } from "./strings.ts";

const OTHER = "the plugin's backend answered something else";
const anyObject = (v: unknown): Record<string, unknown> | null => (isObject(v) ? v : null);

/** What the tab gives the actions: its words, and what to do once one is done. */
export interface ActionHost {
  strings(): Strings;
  /** Draw again: a busy mark changed. */
  redraw(): void;
  /** Read Ollama again: an action changed it. */
  refresh(): void;
  /** A download began or changed. */
  downloaded(d: Download): void;
}

export class Actions {
  /** What runs now: `start`, `stop`, `cancel`, `load:<name>`, `unload:<name>`, `delete:<name>`, `download`. */
  private readonly busy = new Set<string>();

  private readonly host: ActionHost;

  constructor(host: ActionHost) {
    this.host = host;
  }

  isBusy(key: string): boolean {
    return this.busy.has(key);
  }

  /** What runs now, as one text: a part of the page is drawn again when it changes. */
  busyKey(): string {
    return [...this.busy].sort((a, b) => a.localeCompare(b)).join("\n");
  }

  /** Runs `handler` as `key` (once at a time); `failure` words its failure; `retry` offers Retry in the toast. */
  private async run(key: string, handler: string, args: Record<string, unknown>, failure: (reason: string) => string, retry?: () => void): Promise<Record<string, unknown> | null> {
    if (this.busy.has(key)) return null;
    this.busy.add(key);
    this.host.redraw();
    try {
      const got = await ask(handler, args, anyObject, OTHER);
      if (!got.ok) {
        const s = this.host.strings();
        fail(sentence(failure(got.reason)), { id: `ollama:${key}`, ...(retry ? { action: { label: s.t("retry"), run: retry } } : {}) });
        return null;
      }
      return got.value;
    } finally {
      this.busy.delete(key);
      this.host.redraw();
      this.host.refresh();
    }
  }

  start = async (): Promise<void> => {
    const s = this.host.strings();
    await this.run("start", "server.start", {}, (reason) => s.t("startFailed", { reason }), () => void this.start());
  };

  stop = async (): Promise<void> => {
    const s = this.host.strings();
    await this.run("stop", "server.stop", {}, (reason) => s.t("stopFailed", { reason }));
  };

  load = async (name: string): Promise<void> => {
    const s = this.host.strings();
    await this.run(`load:${name}`, "model.load", { name }, (reason) => s.t("loadFailed", { name, reason }));
  };

  unload = async (name: string): Promise<void> => {
    const s = this.host.strings();
    await this.run(`unload:${name}`, "model.unload", { name }, (reason) => s.t("unloadFailed", { name, reason }));
  };

  remove = async (name: string): Promise<boolean> => {
    const s = this.host.strings();
    return (await this.run(`delete:${name}`, "model.delete", { name }, (reason) => s.t("deleteFailed", { name, reason }))) !== null;
  };

  /** Downloads `name`, or pulls it again (`update`); answers whether it began. */
  download = async (name: string, update = false): Promise<boolean> => {
    const s = this.host.strings();
    const answer = await this.run("download", "download.start", update ? { name, update } : { name }, (reason) => s.t("downloadStartFailed", { model: name, reason }));
    const d = downloadOf(answer);
    if (!d) return false;
    started(s.t(update ? "updating" : "downloading", { model: d.model }), { id: "ollama:download" });
    this.host.downloaded(d);
    return true;
  };

  cancel = async (): Promise<void> => {
    const s = this.host.strings();
    await this.run("cancel", "download.cancel", {}, (reason) => s.t("cancelFailed", { reason }));
  };
}
