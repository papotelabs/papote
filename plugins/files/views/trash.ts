// Delete, to the system trash, with Undo (decisions 8 and 28), for the Files tab (tab.ts).

import { toast } from "@papote/plugin/view";
import { nameOf, within } from "./address.ts";
import type { Explorer } from "./explorer.ts";
import type { OpenFiles } from "./openFiles.ts";
import { callAt, call, noticePath, rootKey } from "./root.ts";
import type { Strings } from "./strings.ts";
import { reason } from "./util.ts";

/** What the trash needs from the tab. */
export interface TrashDeps {
  strings(): Strings;
  open: OpenFiles;
  explorer: Explorer;
  /** The file has unsaved edits. */
  dirty(path: string): boolean;
  /** Shows the Explorer side. */
  showExplorer(): void;
  /** `path` went to the trash: the Search side drops its results. */
  gone(path: string): void;
}

/** What `file.trash` answers: `token` undoes it, null when the host kept no copy (too large). */
const isTrashed = (v: unknown): v is { path: string; token: string | null } =>
  typeof v === "object" && v !== null && typeof (v as { path?: unknown }).path === "string" && ((v as { token?: unknown }).token === null || typeof (v as { token?: unknown }).token === "string");

export class Trash {
  private readonly d: TrashDeps;

  constructor(deps: TrashDeps) {
    this.d = deps;
  }

  /**
   * Sends `path`, a file or a folder, to the system trash. Its open files close first, asking about
   * unsaved edits as closing a tab does; Cancel there deletes nothing. A toast offers Undo while
   * the host keeps its copy. The host never deletes for good: a drive with no trash is said.
   */
  async trashEntry(path: string): Promise<void> {
    const s = this.d.strings();
    const open = this.d.open;
    const key = rootKey();
    const name = nameOf(path);
    const inside = open.tabs.paths.filter((p) => within(p, path));
    if (inside.length > 0) {
      await open.close(inside);
      if (inside.some((p) => open.tabs.has(p))) return;
    }
    let done: unknown;
    try {
      done = await call<unknown>("file.trash", { path });
      if (!isTrashed(done)) throw new Error("the backend answered something else");
    } catch (error) {
      toast(s.t("trashFailed", { name, reason: reason(error) }), { id: "files-trash", tone: "danger" });
      return;
    }
    await this.trashed(done.path, done.token, key);
  }

  /**
   * The agent's delete sent a file to the trash (it is refused for a file with unsaved edits): its
   * tab closes without asking, and the toast offers the same Undo.
   */
  notice(data: unknown): void {
    const path = noticePath(data);
    const token = (data as { token?: unknown } | null)?.token;
    if (path === null) return;
    const key = rootKey();
    void (async () => {
      const inside = this.d.open.tabs.paths.filter((p) => within(p, path) && !this.d.dirty(p));
      if (inside.length > 0) await this.d.open.close(inside);
      await this.trashed(path, typeof token === "string" ? token : null, key);
    })();
  }

  /**
   * `path` of the root `key` went to the trash (from this tab, or the agent's delete): the tree
   * and the toast. The root is the one the delete named, taken before any wait: the tab may show
   * another by now, whose tree is not touched.
   */
  private async trashed(path: string, token: string | null, key: string): Promise<void> {
    const s = this.d.strings();
    const name = nameOf(path);
    if (rootKey() === key) {
      this.d.gone(path);
      await this.d.explorer.removed(path);
    }
    if (token === null) toast(s.t("trashedNoUndo", { name }), { id: "files-trash" });
    else toast(s.t("trashed", { name }), { id: "files-trash", action: { label: s.t("undo"), run: () => void this.restoreEntry(token, name, key) } });
  }

  /**
   * Undo of a delete: the host puts the item back from its copy, never over an entry (the token
   * names it: no root is needed). The tree shows it only while the root `key` it went from is shown.
   */
  private async restoreEntry(token: string, name: string, key: string): Promise<void> {
    const s = this.d.strings();
    try {
      const back = await callAt<unknown>(null, "file.restore", { token });
      const path = (back as { path?: unknown } | null)?.path;
      if (typeof path !== "string") throw new Error("the backend answered something else");
      if (rootKey() === key) {
        this.d.showExplorer();
        await this.d.explorer.restored(path);
      }
      toast(s.t("restored", { name }), { id: "files-trash", timeoutMs: 3000 });
    } catch (error) {
      toast(s.t("restoreFailed", { name, reason: reason(error) }), { id: "files-trash", tone: "danger" });
    }
  }
}
