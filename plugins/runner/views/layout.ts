// Which shape the Runner tab takes (wiki: Runner plugin, The Runner tab; the mockup's pages `tab`
// and `empty`): the list and the selected script side by side, or one of them at a time at the
// compact size (master-detail), the form alone (compact, or no script yet), or a whole-tab state:
// reading, no folder, the file unreadable, no scripts yet, or the list not loaded (the reason is
// the tab's toast, failures.ts).

import { el, type ElementNode } from "@papote/plugin/view";
import { notLoadedPage } from "./failures.ts";
import type { Listing } from "./model.ts";
import type { Strings } from "./strings.ts";

/** Settings › This workspace, at its folder (the shell rings the row a fragment names). */
const FOLDER_SETTING = "papote:settings/this-workspace#workspace-folder";

export interface LayoutInput {
  listing: Listing | null;
  loadError: string | null;
  compact: boolean;
  formOpen: boolean;
  selected: boolean;
}

/** A whole-tab state: its node, given the words and what its button does. */
export interface WholeTab {
  kind: "loading" | "no-folder" | "failed" | "unreadable" | "empty";
  /** What it says beyond its kind (an error, a path): the tab builds it again when this changes. */
  text: string;
  node: (w: Strings, newScript: () => void, retry: () => void) => ElementNode;
}

export type Layout = { kind: "split"; panes: "both" | "list" | "detail" | "form" } | WholeTab;

/**
 * Whether a failed read says the workspace has no folder: the plugin does not start in such a
 * workspace (its grant names `${workspace}`), and the core's refusal says so in words.
 */
export function isNoFolder(error: string): boolean {
  return /\bno folder\b|workspace'?s? folder/i.test(error);
}

export function layoutOf(s: LayoutInput): Layout {
  const l = s.listing;
  if (!l) {
    if (s.loadError === null) return { kind: "loading", text: "", node: (w) => el("ui-empty", { title: w.t("reading") }, [el("ui-spinner", { label: w.t("reading") })]) };
    const error = s.loadError;
    if (isNoFolder(error)) {
      return { kind: "no-folder", text: "", node: (w) => el("ui-empty", { title: w.t("noFolder.title"), text: w.t("noFolder.text"), icon: "folder" }, [el("ui-link", { href: FOLDER_SETTING }, [w.t("noFolder.choose")])]) };
    }
    return { kind: "failed", text: "", node: (w, _n, retry) => notLoadedPage(w, "scriptsNotLoaded", retry) };
  }
  if (l.file === "unreadable") {
    const text = (w: Strings) => w.t("unreadable.text", { path: l.path, problem: l.problem ?? "" });
    const node = (w: Strings) => el("ui-empty", { title: w.t("unreadable.title"), text: text(w), icon: "triangle-alert" }, [el("ui-link", { href: `file:${l.path}` }, [w.t("unreadable.open")])]);
    return { kind: "unreadable", text: `${l.path}\n${l.problem ?? ""}`, node };
  }
  if (l.scripts.length === 0 && !s.formOpen) {
    return {
      kind: "empty",
      text: l.path,
      node: (w, newScript) => el("ui-empty", { title: w.t("empty.title"), text: w.t("empty.text", { path: l.path }), icon: "play" }, [el("ui-button", { tone: "primary", icon: "plus" }, [w.t("newScript")], { press: newScript })]),
    };
  }
  // The form alone: its column is the tab's body, so its fields scroll and Save stays in sight.
  if (s.formOpen && (l.scripts.length === 0 || s.compact)) return { kind: "split", panes: "form" };
  if (s.compact && s.selected) return { kind: "split", panes: "detail" };
  return { kind: "split", panes: s.compact ? "list" : "both" };
}
