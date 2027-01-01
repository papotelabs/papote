// The Terminal tab's error line, above the screen (`tab.ts`): why the last action failed, in words.
// A start the core refused because the workspace has no folder (a person's session starts in it
// unless its profile names a folder of its own) says so plainly, with a link to Settings › This
// workspace, where the Folder setting is, as the Wiki and the Dashboard do; one refused because its
// folder is no longer there (a Restart of a tab whose folder was deleted or moved) names the folder
// and says what to do. The core's text is written for an agent.

import { el, insert, remove, setText, text, workspaceLink, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { reasonOf } from "./model.ts";
import type { Strings } from "./strings.ts";

/** Settings › This workspace, at its Folder setting (the shell rings the row a fragment names). */
export const FOLDER_SETTING = `${workspaceLink(["settings", "this-workspace"])}#workspace-folder`;

/** Whether `terminal.create` was refused because the workspace has no folder (the core's refusal, `requests_terminal_create.rs`). */
export function noFolder(error: unknown): boolean {
  return /this workspace has no folder/i.test(reasonOf(error));
}

/**
 * The folder `terminal.create` found missing (the core's `terminal.create: no folder <path>`, `check_cwd` in
 * `requests_terminal_create.rs`), else null. The backend's `restart:` prefix, if any, is allowed before it.
 */
export function goneFolder(error: unknown): string | null {
  const found = /^(?:restart: )?terminal\.create: no folder (.+)$/s.exec(reasonOf(error).trim());
  return found?.[1]?.trim() || null;
}

export class ErrorLine {
  readonly node: ElementNode<"ui-stack">;
  private readonly said = text("");
  private readonly link: ElementNode<"ui-link">;
  private linked = false;

  constructor(words: Strings) {
    this.link = el("ui-link", { href: FOLDER_SETTING }, [words.t("noFolder.link")]);
    this.node = el("ui-stack", { gap: 0, padInline: 2, padBlock: 1 }, [el("ui-text", { tone: "danger", size: "small" }, [this.said])]);
  }

  /** Says `message` ("" clears the line); `folder`: with the link to the Folder setting. */
  records(message: string, folder = false): MutationRecord[] {
    const out = [setText(this.said, message)];
    if (folder !== this.linked) out.push(folder ? insert(this.node, 1, this.link) : remove(this.node, 1));
    this.linked = folder;
    return out;
  }

  /** Why a session could not start: the folder's words (with the link when the workspace has none), or the core's reason. */
  startFailed(error: unknown, words: Strings): MutationRecord[] {
    if (noFolder(error)) return this.records(words.t("noFolder.text"), true);
    const gone = goneFolder(error);
    if (gone !== null) return this.records(words.t("goneFolder.create", { folder: gone }));
    return this.records(words.t("failed.create", { reason: reasonOf(error) }));
  }

  /** Why the tab `name` could not be restarted; `error` null: the answer named no session. */
  restartFailed(error: unknown, name: string, words: Strings): MutationRecord[] {
    if (error === null) return this.records(words.t("failed.restart", { name, reason: words.t("otherAnswer") }));
    if (noFolder(error)) return this.records(words.t("noFolder.text"), true);
    const gone = goneFolder(error);
    if (gone !== null) return this.records(words.t("goneFolder.restart", { name, folder: gone }));
    return this.records(words.t("failed.restart", { name, reason: reasonOf(error) }));
  }
}
