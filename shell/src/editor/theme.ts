// The editor's look, from the shell's theme tokens (base.css, theme.css): CSS variables, so a
// switch between light and dark restyles it without rebuilding anything. Syntax colours reuse
// the tone tokens (accent, ok, bad, pending) rather than adding a palette of their own.

import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import type { Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { tags } from "@lezer/highlight";

const look = EditorView.theme({
  // It fills the widget's host below the find bar, and scrolls inside it (look.ts's CM_HOST).
  "&": { color: "var(--text)", backgroundColor: "var(--surface)", fontSize: "0.8125rem", blockSize: "100%", flex: "1", minBlockSize: "0" },
  "&.cm-focused": { outline: "2px solid var(--accent)", outlineOffset: "-2px" },
  ".cm-scroller": { fontFamily: "var(--font-mono)", lineHeight: "1.6", overflow: "auto" },
  ".cm-content": { caretColor: "var(--text)", paddingBlock: "var(--space-2)" },
  ".cm-cursor, .cm-dropCursor": { borderInlineStartColor: "var(--text)" },
  "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, ::selection": {
    backgroundColor: "var(--accent-soft)",
  },
  ".cm-gutters": { backgroundColor: "var(--surface)", color: "var(--muted)", borderInlineEnd: "1px solid var(--border)" },
  ".cm-activeLine": { backgroundColor: "color-mix(in srgb, var(--surface-2) 60%, transparent)" },
  ".cm-activeLineGutter": { backgroundColor: "var(--surface-2)", color: "var(--text)" },
  ".cm-find-match": { backgroundColor: "var(--pending-bg)", boxShadow: "0 0 0 1px var(--pending-border)", borderRadius: "2px" },
  ".cm-find-current": { backgroundColor: "var(--pending-border)", color: "var(--text)" },
  ".cm-ring": { outline: "2px solid var(--accent)", outlineOffset: "-1px", borderRadius: "2px" },
  ".cm-matchingBracket": { backgroundColor: "var(--surface-2)", outline: "1px solid var(--border-strong)" },
});

const syntax = HighlightStyle.define([
  { tag: [tags.keyword, tags.modifier, tags.controlKeyword, tags.operatorKeyword], color: "var(--accent-text)" },
  { tag: [tags.string, tags.special(tags.string), tags.regexp], color: "var(--ok-text)" },
  { tag: [tags.comment, tags.lineComment, tags.blockComment, tags.docComment], color: "var(--muted)", fontStyle: "italic" },
  { tag: [tags.number, tags.bool, tags.null, tags.atom], color: "var(--bad-text)" },
  { tag: [tags.typeName, tags.className, tags.namespace, tags.macroName], color: "var(--pending-text)" },
  { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], color: "var(--text)", fontWeight: "600" },
  { tag: [tags.heading], color: "var(--text)", fontWeight: "700" },
  { tag: [tags.link, tags.url], color: "var(--accent-text)", textDecoration: "underline" },
  { tag: [tags.emphasis], fontStyle: "italic" },
  { tag: [tags.strong], fontWeight: "700" },
  { tag: [tags.propertyName, tags.attributeName], color: "var(--text-2)" },
  { tag: [tags.invalid], color: "var(--bad-text)" },
]);

/** The theme and the syntax colours, as one extension. */
export const editorTheme: Extension = [look, syntaxHighlighting(syntax)];
