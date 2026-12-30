// The editor's look, from the shell's theme tokens (base.css, theme.css): CSS variables, so a
// switch between light and dark restyles it without rebuilding anything. Syntax colours reuse
// the tone tokens (accent, ok, bad, pending) rather than adding a palette of their own.

import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import type { Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { tags } from "@lezer/highlight";
import { focusRing } from "./focusRing";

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
  // Completion (codeAssist.tsx): the list, its kind icons, and the documentation panel beside it.
  ".cm-tooltip.cm-tooltip-autocomplete": {
    backgroundColor: "var(--surface)", color: "var(--text)", border: "1px solid var(--border-strong)", borderRadius: "var(--radius-md)",
    boxShadow: "var(--pop-shadow)", overflow: "hidden",
  },
  ".cm-tooltip.cm-tooltip-autocomplete > ul": { fontFamily: "var(--font-mono)", fontSize: "0.78rem", maxBlockSize: "14rem", minInlineSize: "14rem" },
  ".cm-tooltip.cm-tooltip-autocomplete > ul > li": { display: "flex", alignItems: "center", gap: "0.35rem", padding: "0.1rem var(--space-2)", lineHeight: "1.5" },
  ".cm-tooltip.cm-tooltip-autocomplete > ul > li[aria-selected]": { backgroundColor: "var(--accent-soft)", color: "var(--text)" },
  ".cm-completionLabel": { whiteSpace: "nowrap" },
  ".cm-completionMatchedText": { textDecoration: "none", fontWeight: "700", color: "var(--accent-text)" },
  ".cm-completionDetail": { marginInlineStart: "auto", paddingInlineStart: "1rem", fontStyle: "normal", color: "var(--muted)", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" },
  ".cm-completionIcon": { flex: "none", inlineSize: "1em", opacity: "1", color: "var(--muted)", fontSize: "0.9em", textAlign: "center" },
  ".cm-completionIcon-function, .cm-completionIcon-method, .cm-completionIcon-keyword": { color: "var(--accent-text)" },
  ".cm-completionIcon-class, .cm-completionIcon-interface, .cm-completionIcon-enum, .cm-completionIcon-type, .cm-completionIcon-namespace": { color: "var(--pending-text)" },
  ".cm-completionIcon-constant": { color: "var(--bad-text)" },
  ".cm-completionIcon-snippet": { color: "var(--ok-text)" },
  ".cm-completionIcon-snippet::after": { content: "'\\22ef'" },
  ".cm-tooltip.cm-completionInfo": {
    backgroundColor: "var(--surface)", color: "var(--text)", border: "1px solid var(--border-strong)", borderRadius: "var(--radius-md)",
    boxShadow: "var(--pop-shadow)", fontFamily: "var(--font-sans)", fontSize: "0.75rem", lineHeight: "1.5", padding: "var(--space-2) var(--space-3)",
    maxInlineSize: "24rem", maxBlockSize: "16rem", overflow: "auto",
  },
  ".cm-ext-sr": { position: "absolute", inlineSize: "1px", blockSize: "1px", overflow: "hidden", clip: "rect(0 0 0 0)", whiteSpace: "nowrap" },
});

const syntax = HighlightStyle.define([
  { tag: [tags.keyword, tags.modifier, tags.controlKeyword, tags.operatorKeyword], color: "var(--accent-text)" },
  { tag: [tags.string, tags.special(tags.string), tags.regexp], color: "var(--ok-text)" },
  // `--code-comment`: a darker or lighter grey where `muted` lacks contrast (diffLook.ts's changed lines).
  { tag: [tags.comment, tags.lineComment, tags.blockComment, tags.docComment], color: "var(--code-comment, var(--muted))", fontStyle: "italic" },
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

/** The theme, the syntax colours and the focus ring's rule (focusRing.ts), as one extension. */
export const editorTheme: Extension = [look, syntaxHighlighting(syntax), focusRing];
