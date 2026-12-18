// The editor's right-click items beyond the edit menu (editMenu.ts): Find and Replace, the
// proposal under the pointer, and a diff's Use a / Use b on the change under it. Built from plain
// facts so the tests read them; EditorSurface.tsx and diffEditors.ts declare them.

import type { EditorState } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { keyLabel, onMac } from "../plugins/keys";
import type { MenuEntry, MenuFacts } from "../ui/lib/contextMenu";
import { proposalAt, proposalsOf, type Proposal } from "./proposals";
import type { Settle } from "./proposalView";
import type { AskedLines } from "./askAbout";
import { selectionLines, selectionText } from "./selectionFacts";
import { t } from "./strings";

/** Find (Ctrl F), Replace (Ctrl H); Replace greyed where the find bar cannot replace. */
export function findEntries(canReplace: boolean, open: (replace: boolean) => void, mac = onMac()): MenuEntry[] {
  return [
    { id: "editor.find", label: t("menu.find"), keys: keyLabel("Mod+F", mac), run: () => { open(false); } },
    { id: "editor.replace", label: t("menu.replace"), keys: keyLabel("Mod+H", mac), disabled: !canReplace, run: () => { open(true); } },
  ];
}

/**
 * What F12, Ctrl+F12 and Shift+F12 run, and the menu: each acts at a text position and answers
 * false when the node does not offer its slot. `offers` says whether a slot is offered.
 */
export interface LanguageActions {
  offers: (name: "definition" | "typeDefinition" | "implementation" | "references") => boolean;
  definition: (view: EditorView, pos: number) => boolean;
  typeDefinition: (view: EditorView, pos: number) => boolean;
  implementation: (view: EditorView, pos: number) => boolean;
  references: (view: EditorView, pos: number) => boolean;
}

/** Go to definition (F12), type definition, implementations (Ctrl F12), Find references (Shift F12): each when offered, at `pos`. */
export function languageEntries(view: EditorView, actions: LanguageActions | null, pos: number, mac = onMac()): MenuEntry[] {
  if (!actions) return [];
  const all = [
    { slot: "definition", id: "editor.go-definition", label: t("menu.goDefinition"), keys: keyLabel("F12", mac) },
    { slot: "typeDefinition", id: "editor.go-type-definition", label: t("menu.goTypeDefinition"), keys: undefined },
    { slot: "implementation", id: "editor.go-implementations", label: t("menu.goImplementations"), keys: keyLabel("Mod+F12", mac) },
    { slot: "references", id: "editor.find-references", label: t("menu.findReferences"), keys: keyLabel("Shift+F12", mac) },
  ] as const;
  return all.filter((e) => actions.offers(e.slot)).map((e): MenuEntry => ({
    id: e.id,
    label: e.label,
    ...(e.keys === undefined ? {} : { keys: e.keys }),
    run: () => { actions[e.slot](view, pos); },
  }));
}

/**
 * "Ask about these lines" on a selection of `view`'s main selection (none when it is empty, or
 * when the view offers no `ask`): `ask` gets the file lines and the selected text, read now.
 */
export function askEntries(view: EditorView, path: string, ask: ((lines: AskedLines) => void) | null): MenuEntry[] {
  if (ask === null) return [];
  const lines = selectionLines(view.state, path);
  if (lines === null) return [];
  const text = selectionText(view.state);
  return [{ id: "editor.ask-about", label: t("menu.askAbout"), run: () => { ask({ path, from: lines.from, to: lines.to, text }); } }];
}

/** Accept, Reject for a proposal; Dismiss once it is out of date. */
export function proposalEntries(p: Pick<Proposal, "id" | "changes">, settle: Settle, readOnly: boolean, mac = onMac()): MenuEntry[] {
  if (p.changes === null) {
    return [{ id: "proposal.dismiss", label: t("proposal.dismiss"), keys: keyLabel("Mod+Shift+Enter", mac), run: () => { settle(p.id, "dismiss"); } }];
  }
  return [
    { id: "proposal.accept", label: t("proposal.accept"), keys: keyLabel("Mod+Enter", mac), disabled: readOnly, run: () => { settle(p.id, "accept"); } },
    { id: "proposal.reject", label: t("proposal.reject"), keys: keyLabel("Mod+Shift+Enter", mac), run: () => { settle(p.id, "reject"); } },
  ];
}

/** Use a, Use b on change `index` (none when the pointer is on no change). */
export function diffUseEntries(index: number, labels: { a: string; b: string }, use: (index: number, side: "a" | "b") => void): MenuEntry[] {
  if (index < 0) return [];
  return [
    { id: "diff.use-a", label: t("diff.use", { label: labels.a }), run: () => { use(index, "a"); } },
    { id: "diff.use-b", label: t("diff.use", { label: labels.b }), run: () => { use(index, "b"); } },
  ];
}

/** The text position the menu is about: under the pointer, or the cursor for the Menu key. */
export function menuPos(view: EditorView, facts: MenuFacts): number {
  if (facts.via === "mouse") {
    const pos = view.posAtCoords(facts.at, false);
    return Math.min(pos, view.state.doc.length);
  }
  return view.state.selection.main.head;
}

/** The proposal the menu is about: its head under the pointer, else the one on the line. */
export function proposalOf(state: EditorState, facts: MenuFacts, pos: number): Proposal | null {
  const head = facts.target.closest<HTMLElement>("[data-proposal]");
  const id = head?.dataset.proposal;
  if (id) return proposalsOf(state).find((p) => p.id === id) ?? null;
  return proposalAt(state, pos);
}
