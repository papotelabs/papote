// The one-field dialog as the tab holds it (move scenarios, a new folder, a folder's new name): what
// was typed in it is a draft (keptUi.ts), so it opens again with its text after a tab switch or a
// restart, unless the scenarios or the folder it is about are gone; it is forgotten once answered
// or cancelled.

import type { ElementNode } from "@papote/plugin/view";
import type { ScenarioRow } from "../shared/types.ts";
import { createFolder, moveScenarios, renameFolder } from "./folderOps.ts";
import { promptOf, type PromptActs } from "./folderPrompts.ts";
import { keptPrompt, type PromptMemo } from "./keptUi.ts";
import { promptDialog, type Prompt } from "./promptDialog.ts";
import type { Strings } from "./strings.ts";

/** What the prompts need of the tab. */
export interface PromptHost {
  strings(): Strings;
  scenarios(): readonly ScenarioRow[];
  dirs(): readonly string[];
  /** Every folder, with those the scenarios are in. */
  folders(): readonly string[];
  /** Scenarios were moved: old id → new id, for the selection to follow. */
  moved(ids: Map<string, string>): void;
  refresh(): Promise<void>;
  render(): void;
}

export class PromptPart {
  /** The dialog open, numbered so each one draws anew. */
  open: { prompt: Prompt; id: number } | null = null;
  private count = 0;
  private readonly host: PromptHost;
  private readonly acts: PromptActs;

  constructor(host: PromptHost) {
    this.host = host;
    const s = (): Strings => host.strings();
    this.acts = {
      move: (rows, dir) => void (async () => {
        host.moved(await moveScenarios(s(), rows, dir));
        await host.refresh();
      })(),
      create: (made) => void this.then(createFolder(s(), made)),
      rename: (path, name) => void this.then(renameFolder(s(), path, name)),
    };
  }

  /** Opens the dialog `memo` names, and draws. */
  ask(memo: PromptMemo): void {
    keptPrompt.clear();
    const next = this.promptFor(memo);
    this.open = next === null ? null : { prompt: next, id: ++this.count };
    this.host.render();
  }

  /** The dialog left open with text typed comes back with it, unless what it is about is gone. Does not draw. */
  restore(): void {
    const left = keptPrompt.get();
    if (left === null) return;
    const next = this.promptFor(left);
    if (next === null) keptPrompt.clear();
    else this.open = { prompt: { ...next, value: left.value }, id: ++this.count };
  }

  /** What the place of the dialog holds: its key, and the dialog. */
  drawn(): { key: string; node: () => ElementNode | null } {
    const asking = this.open;
    if (!asking) return { key: "", node: () => null };
    const close = (): void => this.close();
    const typed = (value: string): void => keptPrompt.set({ ...asking.prompt.memo, value });
    return { key: `prompt:${asking.id}`, node: () => promptDialog(this.host.strings(), asking.prompt, close, close, typed) };
  }

  /** Answered or cancelled: what was typed is no longer kept. */
  private close(): void {
    this.open = null;
    keptPrompt.clear();
    this.host.render();
  }

  private promptFor(memo: PromptMemo): Prompt | null {
    const h = this.host;
    return promptOf(h.strings(), memo, h.scenarios(), h.dirs(), h.folders(), this.acts);
  }

  /** Runs a folder change, then reads again. */
  private async then(change: Promise<void>): Promise<void> {
    await change;
    await this.host.refresh();
  }
}
