// The commit message being written in the Changes pane, kept per folder in the plugin's `viewState`
// (`changes.drafts`): the pane's worker ends when the Git tab is left (QA: Set the commit author
// opened Settings, and the message was gone on the way back), and a worktree's draft is its own.

import { viewState } from "@papote/plugin/view";

/** The `viewState` key of the drafts: the folder's slug ("" for the main checkout) to its message. */
export const DRAFTS_KEY = "changes.drafts";

/** At most this many folders' drafts are kept: the newest written first. */
const FOLDERS_MAX = 20;

/** Under the store's 16 KiB for one value: older folders' drafts go first, then the draft itself is not kept. */
const BYTES_MAX = 15 * 1024;

/** The drafts as kept: the entries whose folder and message are strings, a message not empty. */
export function readDrafts(kept: unknown): Map<string, string> {
  const out = new Map<string, string>();
  if (typeof kept !== "object" || kept === null || Array.isArray(kept)) return out;
  for (const [folder, message] of Object.entries(kept)) if (typeof message === "string" && message !== "") out.set(folder, message);
  return out;
}

/** The value to keep: the newest first, as many folders as fit. */
export function draftsValue(drafts: ReadonlyMap<string, string>): Record<string, string> {
  const entries = [...drafts].slice(0, FOLDERS_MAX);
  while (entries.length > 0 && new TextEncoder().encode(JSON.stringify(Object.fromEntries(entries))).length > BYTES_MAX) entries.pop();
  return Object.fromEntries(entries);
}

export class CommitDrafts {
  private drafts = new Map<string, string>();
  /** A write is on its way: the next one waits for it, and only the last draft then goes. */
  private writing: Promise<void> | null = null;
  private dirty = false;

  /** Reads the drafts kept; never rejects. */
  async read(): Promise<void> {
    try {
      const kept = readDrafts(await viewState.get(DRAFTS_KEY));
      // A draft typed while the store answered wins over the one kept.
      for (const [folder, message] of this.drafts) kept.set(folder, message);
      this.drafts = kept;
    } catch (e) {
      // Without a store (no workspace) the draft lives as long as the pane.
      console.warn("git: commit drafts not read", e);
    }
  }

  /** The draft of `folder` (null: the main checkout); "" when there is none. */
  of(folder: string | null): string {
    return this.drafts.get(folder ?? "") ?? "";
  }

  /** Keeps `message` as the draft of `folder`, "" removing it. One write at a time: the last draft is the one kept. */
  keep(folder: string | null, message: string): Promise<void> {
    const key = folder ?? "";
    this.drafts.delete(key);
    // The newest first, so that the cut keeps it.
    if (message !== "") this.drafts = new Map([[key, message], ...this.drafts]);
    this.dirty = true;
    this.writing ??= this.flush();
    return this.writing;
  }

  private async flush(): Promise<void> {
    while (this.dirty) {
      this.dirty = false;
      await viewState.set(DRAFTS_KEY, draftsValue(this.drafts)).catch((e: unknown) => { console.warn("git: commit draft not kept", e); });
    }
    this.writing = null;
  }
}
