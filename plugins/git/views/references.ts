// The answer of Find references on a diff's working copy, in the Git tab (gitTab.ts): the places in
// a dialog, each a link to Files at that line (the References side is Files' own view's, which the
// tab cannot fill); none, a toast. The dialog is the last child of the page's root while it is open.

import { el, insert, remove, send, toast, type DiffEvents, type ElementNode } from "@papote/plugin/view";
import { editorHref } from "./model.ts";
import type { Words } from "./strings.ts";

export class ReferencesDialog {
  private node: ElementNode<"ui-dialog"> | null = null;
  /** The dialog's index in the page's root: after the header and the body's nodes. */
  private at = 0;

  /** The page is drawn again: the dialog went with it. */
  forget(): void {
    this.node = null;
  }

  /** Opens the dialog of `found` as child `end` of `root` (the index just past the page's body). */
  show(w: Words, root: ElementNode | null, end: number, found: DiffEvents["references"]): void {
    const word = found.word === "" ? found.path : found.word;
    if (found.items.length === 0) {
      toast(w.t("referencesNone"), { id: "git-references", tone: "warning" });
      return;
    }
    if (root === null) return;
    this.close(root);
    const links = found.items.map((i) => el("ui-link", { href: editorHref(i.path, i.line) }, [w.t("referencesPlace", { path: i.path, line: i.line })]));
    this.node = el("ui-dialog", { open: true, title: w.t("referencesTo", { word }), size: "regular" }, [el("ui-stack", { gap: 1 }, links)], { close: () => { this.close(root); } });
    this.at = end;
    send(insert(root, end, this.node));
  }

  private close(root: ElementNode): void {
    if (this.node === null) return;
    this.node = null;
    send(remove(root, this.at));
  }
}
