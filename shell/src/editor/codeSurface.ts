// The code surface: what every CodeMirror view that shows a file's text shares, whatever holds the
// text (a document of the editor's store, a side of a diff): the theme and syntax colours, bracket
// matching, the language, and the IDE layer of the extension points (wiki: Code editor widget,
// "Extension points"): the marks of the contributors (diagnostics, gutter, lens, change bars), the
// hover, Ctrl+click / F12 / Ctrl+F12 / Shift+F12, the right-click menu's navigation items, and
// completion and signature help (codeAssist.tsx), rename and quick fixes (codeRefactor.tsx; an
// editable text only), the symbols (codeSymbols.ts: highlights, breadcrumbs, Go to symbol), Format
// document and selection (codeFormat.ts), inlay hints (codeHints.ts) and folding (codeFolding.ts; a
// document's editor only). What
// belongs to one kind of view (the editor's keys and find bar, a diff's hunks) stays with it:
// EditorSurface.tsx and diffEditors.ts build their views from this.

import { bracketMatching } from "@codemirror/language";
import type { Extension } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { SEPARATOR, type MenuEntry, type MenuFacts } from "../ui/lib/contextMenu";
import { codeAssist } from "./codeAssist";
import { codeFolding } from "./codeFolding";
import { codeFormat, formatEntries } from "./codeFormat";
import { codeHints } from "./codeHints";
import { codeRefactor, refactorEntries } from "./codeRefactor";
import { codeSymbols } from "./codeSymbols";
import { languageEntries, menuPos } from "./editorMenus";
import type { PlaceClient } from "./extensionClient";
import { extensionField } from "./extensionField";
import { extensionMarks } from "./extensionMarks";
import { extensionLook, extensionView, languageActionsOf } from "./extensionView";
import { editorTheme } from "./theme";

/** The IDE layer of one view: who answers at a place, and where the view's events go (`navigate`, `references`, `edits`, `error`). */
export interface IdeLayer {
  client: PlaceClient;
  emit: (name: string, payload: unknown) => void;
  /** A document's editor: it also has the breadcrumbs, Go to symbol in file and the `symbols` event (a diff side keeps its lines level and has none). */
  panels?: boolean;
}

export interface CodeSurface {
  /** The language: loaded, or a compartment the view fills when its pack is. */
  language: Extension;
  /** The extension points; null: none (a huge file's page, a side that shows a past revision). */
  ide: IdeLayer | null;
}

/** The IDE layer's extensions; the marks field comes with them (a document's state has it already: CodeMirror takes it once). */
export function ideLayer({ client, emit, panels }: IdeLayer): Extension {
  return [
    extensionField, extensionMarks, extensionView(client, emit), extensionLook, codeAssist(client), codeRefactor(client, emit),
    codeSymbols(client, emit, panels === true), codeFormat(client, emit), codeHints(), codeFolding(panels === true),
  ];
}

/** The extensions every code view has. */
export function codeSurface(s: CodeSurface): Extension {
  return [bracketMatching(), editorTheme, s.language, s.ide ? ideLayer(s.ide) : []];
}

/**
 * The right-click menu's navigation items (Go to definition, type definition, implementations, Find
 * references: each when its slot is offered) at the pointer, then a separator. Empty before
 * the separator when the view has no IDE layer.
 */
export function navigationEntries(view: EditorView, facts: MenuFacts): MenuEntry[] {
  const at = menuPos(view, facts);
  return [...languageEntries(view, languageActionsOf(view), at), ...refactorEntries(view, at), ...formatEntries(view), SEPARATOR];
}
