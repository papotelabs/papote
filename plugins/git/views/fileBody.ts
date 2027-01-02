// The body of one file's page in the Git tab (gitTab.ts): a spinner while it is read, what is
// missing when it could not be, what stands in place of a diff that is not drawn (a submodule, a
// binary file, no change under the whitespace option, a diff too large: diffLimit.ts), or the diff.

import { el, type ElementNode } from "@papote/plugin/view";
import type { FileDiff } from "../shared/types.ts";
import type { Outcome } from "./data.ts";
import { heldBack, tooLargeNote } from "./diffLimit.ts";
import { notLoaded } from "./failures.ts";
import { isWhitespace, onDisk } from "./model.ts";
import type { Words } from "./strings.ts";

/** What the body asks of the tab. */
export interface FileBodyHooks {
  /** Its diff, too large, was asked for anyway (Load the diff). */
  forced: boolean;
  /** Reads the repository again (Retry). */
  retry(): void;
  /** Show all: whitespace counted again. */
  showAll(): void;
  /** Load the diff of a file over `maxDiffKB`. */
  load(): void;
  /** The diff itself. */
  diff(f: FileDiff): ElementNode;
}

export function fileBody(w: Words, path: string, file: Outcome<FileDiff> | null, h: FileBodyHooks): ElementNode[] {
  if (file === null) return [el("ui-spinner", { label: w.t("loading") })];
  if (!file.ok) return [notLoaded(w, "missing.diff", () => h.retry())];
  const f = file.value;
  if (f.submodule) return [el("ui-text", { emphasis: "low" }, [w.t("submoduleFile", { path })])];
  if (f.binary) return [el("ui-text", { emphasis: "low" }, [w.t("binaryFile", { path })])];
  if (f.noChange) {
    const option = w.t(`ws.${isWhitespace(f.whitespace) ? f.whitespace : "all"}`);
    return [el("ui-text", {}, [w.t("noChangeWs", { path, option })]), el("ui-row", {}, [el("ui-button", { size: "small" }, [w.t("showAll")], { press: () => h.showAll() })])];
  }
  if (heldBack(f, h.forced)) return tooLargeNote(w, path, f, () => h.load(), onDisk(f) ? path : null);
  return [h.diff(f)];
}
