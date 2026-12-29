// The `ui-code-editor` of the file pane (filePane.ts): a file of the root shown, with the editor's
// extension points and the selection's menu, or a text a reply was sent (sent.ts), read-only and
// with none of them.

import { el, type ElementNode } from "@papote/plugin/view";
import { editorEvents, sentEvents, type EditorHost } from "./editorEvents.ts";
import { docId, editorSource } from "./root.ts";
import { isSent, sentEditorProps } from "./sent.ts";

/** The place of the selection's menu (the prepared conversations of plugin.json). */
const SELECTION_MENU = "files.editor-selection";

/**
 * A new editor on `path`. `menu` names the selection's place: the shell gives its facts, the
 * selected text included. `extensions`: the slots and live options (editorExtensions.ts).
 */
export function editorNode(host: EditorHost, path: string, extensions: Record<string, unknown>): ElementNode<"ui-code-editor"> {
  const self = () => node;
  const node: ElementNode<"ui-code-editor"> = isSent(path)
    ? el("ui-code-editor", sentEditorProps(path), [], sentEvents(host, path, self))
    : el("ui-code-editor", { doc: docId(path), path, source: editorSource(), menu: SELECTION_MENU, ...extensions }, [], editorEvents(host, path, self));
  return node;
}
