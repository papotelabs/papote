// The listing of a folder (wiki: Wiki plugin › The tab): the folder's name
// (Wiki at the top), a breadcrumb, a card per subfolder, a card per page with its description, its
// sources and whether it is written, and Edit, Settings and Delete; the delete is asked in the card.
// At the top level, the unlisted pages follow. A right-click on a folder's card or an unlisted page's
// row asks the tab to open a menu there (drawn by the helpers here). Pure drawing: the tab holds the
// state and acts.

import { el, workspaceLink, type ElementNode } from "@papote/plugin/view";
import type { DocSummary, Orphan } from "../shared/types.ts";
import { countDocs, crumbs, folderPath, type Folder } from "./model.ts";
import type { Words } from "./strings.ts";

export interface ListingActions {
  openSettings(id: string): void;
  askDelete(id: string | null): void;
  confirmDelete(id: string): Promise<void>;
  adopt(path: string): Promise<void>;
  askDeleteOrphan(path: string | null): void;
  confirmDeleteOrphan(path: string): Promise<void>;
  /** A right-click on a folder's card: its menu opens at the point. */
  folderMenu(path: string, at: MenuAt): void;
  /** A right-click on an unlisted page's row: its menu opens at the point. */
  orphanMenu(orphan: Orphan, at: MenuAt): void;
}

/** Where a view-drawn menu opens: the point of the `contextmenu` event. */
export interface MenuAt {
  x: number;
  y: number;
}

export interface ListingState {
  folder: Folder;
  /** The wiki's folder and index, relative to the workspace: `.papote/wiki`, `.papote/wiki.json`. */
  wikiFolder: string;
  file: string;
  orphans: readonly Orphan[];
  confirming: string | null;
  confirmingOrphan: string | null;
}

/** The menu place the Wiki offers on a page. */
export const PAGE_MENU = "wiki.page";

/** A link to a page of this tab: the listing of `folder`, or a page. */
export function folderHref(folder: string): string {
  return workspaceLink(["wiki", ...folderPath(folder)]);
}

export function pageHref(id: string, heading?: string): string {
  return workspaceLink(heading ? ["wiki", id, heading] : ["wiki", id]);
}

/** The breadcrumb from All pages down to `folder`, each a link but the last when `current`. */
export function breadcrumb(w: Words, folder: string, current: boolean): ElementNode {
  const parts = crumbs(folder);
  const items: ElementNode[] = [current && parts.length === 0 ? el("ui-text", { emphasis: "low" }, [w.t("allPages")]) : el("ui-link", { href: folderHref("") }, [w.t("allPages")])];
  parts.forEach((part, i) => {
    const last = current && i === parts.length - 1;
    items.push(el("ui-text", { emphasis: "low" }, ["›"]), last ? el("ui-text", { emphasis: "low" }, [part.name]) : el("ui-link", { href: folderHref(part.path) }, [part.name]));
  });
  return el("ui-row", { gap: 1, wrap: true }, items);
}

function folderCard(w: Words, folder: Folder, actions: ListingActions): ElementNode {
  const pages = w.plural("pages", countDocs(folder));
  const counts = folder.folders.length === 0 ? pages : w.t("both", { first: pages, second: w.plural("folders", folder.folders.length) });
  return el("ui-panel", { label: w.t("folderOpen", { name: folder.name }) }, [
    el("ui-row", { gap: 2, pad: 2, wrap: true, align: "center" }, [el("ui-badge", { icon: "folder" }, []), el("ui-link", { href: folderHref(folder.path) }, [folder.name]), el("ui-text", { emphasis: "low" }, [counts])], {
      contextmenu: (e) => actions.folderMenu(folder.path, { x: e.x, y: e.y }),
    }),
  ]);
}

/** The menu of a folder's card: Open, and New page here. */
export function folderMenuNode(w: Words, name: string, at: MenuAt, act: { open(): void; newPage(): void; close(): void }): ElementNode {
  return el("ui-menu", { open: true, at, label: w.t("menuOf", { name }) }, [
    el("ui-menu-item", { label: w.t("menuOpen"), icon: "folder-open" }, [], { select: () => act.open() }),
    el("ui-menu-item", { label: w.t("menuNewHere"), icon: "plus" }, [], { select: () => act.newPage() }),
  ], { close: () => act.close() });
}

/** The menu of an unlisted page's row: Open file, Add to the wiki, Delete…. */
export function orphanMenuNode(w: Words, orphan: Orphan, at: MenuAt, act: { openFile(): void; adopt(): void; remove(): void; close(): void }): ElementNode {
  return el("ui-menu", { open: true, at, label: w.t("menuOf", { name: orphan.title }) }, [
    el("ui-menu-item", { label: w.t("menuOpenFile"), icon: "file-text" }, [], { select: () => act.openFile() }),
    el("ui-menu-item", { label: w.t("addToWiki"), icon: "plus" }, [], { select: () => act.adopt() }),
    el("ui-menu-item", { label: w.t("menuDelete"), icon: "trash-2", danger: true }, [], { select: () => act.remove() }),
  ], { close: () => act.close() });
}

/** The place `wiki.page` on a page's whole card, and on the whole open page: a right-click anywhere there
 * opens the shell's menu, and the wand sits in the tools row; both carry the page's facts, as plugin.json declares them (wiki: Prepared
 * conversations › New places). `path` is the page's Markdown file, relative to the workspace. */
export function pageMenu(doc: DocSummary): { menu: string; menuContext: Record<string, unknown> } {
  return { menu: PAGE_MENU, menuContext: { id: doc.id, name: doc.name, dir: doc.dir, path: doc.page } };
}

/** Edit, Settings and Delete of a page: Edit opens its file in Files through a `file:` link. The row is
 * the wand's slot: the shell draws the wand of the enclosing `wiki.page` node as its last child, beside Delete. */
export function pageTools(w: Words, doc: DocSummary, actions: ListingActions): ElementNode {
  return el("ui-row", { gap: 1, align: "center", wrap: true, wandSlot: true }, [
    el("ui-link", { href: `file:${doc.page}` }, [w.t("edit")]),
    el("ui-icon-button", { icon: "settings", label: w.t("settingsOf", { name: doc.name }) }, [], { press: () => actions.openSettings(doc.id) }),
    el("ui-icon-button", { icon: "trash-2", label: w.t("deleteOf", { name: doc.name }), tone: "danger" }, [], { press: () => actions.askDelete(doc.id) }),
  ]);
}

/** Delete X? Its file is deleted too: Delete page / Keep, in place. */
export function deleteAsk(w: Words, doc: DocSummary, actions: ListingActions): ElementNode {
  return el("ui-stack", { gap: 1 }, [
    el("ui-text", { tone: "danger" }, [w.t("deleteAsk", { name: doc.name, file: doc.page })]),
    el("ui-row", { gap: 2, wrap: true }, [
      el("ui-button", { tone: "danger" }, [w.t("deletePage")], { press: () => void actions.confirmDelete(doc.id) }),
      el("ui-button", {}, [w.t("keep")], { press: () => actions.askDelete(null) }),
    ]),
  ]);
}

function pageCard(w: Words, doc: DocSummary, state: ListingState, actions: ListingActions): ElementNode {
  const meta = w.t("both", { first: w.plural("sources", doc.sources.length), second: doc.written ? w.t("written") : w.t("notWritten") });
  return el("ui-panel", { label: doc.name }, [
    el("ui-stack", { gap: 1, pad: 2, ...pageMenu(doc) }, [
      el("ui-row", { gap: 2, justify: "between", align: "center", wrap: true }, [el("ui-link", { href: pageHref(doc.id) }, [doc.name]), pageTools(w, doc, actions)]),
      doc.description === "" ? el("ui-text", { emphasis: "low" }, [w.t("noDescription")]) : el("ui-text", {}, [doc.description]),
      ...(state.confirming === doc.id ? [deleteAsk(w, doc, actions)] : []),
      el("ui-text", { emphasis: "low", size: "small" }, [meta]),
    ]),
  ]);
}

function orphanRow(w: Words, orphan: Orphan, state: ListingState, actions: ListingActions): ElementNode {
  const asking = state.confirmingOrphan === orphan.path;
  return el("ui-stack", { gap: 1 }, [
    el("ui-row", { gap: 2, align: "center", justify: "between", wrap: true }, [
      el("ui-row", { gap: 2, align: "center", wrap: true }, [el("ui-link", { href: `file:${orphan.page}` }, [orphan.title]), el("ui-text", { emphasis: "low", size: "small" }, [orphan.path])]),
      el("ui-row", { gap: 1 }, [
        el("ui-icon-button", { icon: "plus", label: w.t("addToWikiOf", { path: orphan.path }) }, [], { press: () => void actions.adopt(orphan.path) }),
        el("ui-icon-button", { icon: "trash-2", tone: "danger", label: w.t("deleteOrphanOf", { path: orphan.path }) }, [], { press: () => actions.askDeleteOrphan(orphan.path) }),
      ]),
    ]),
    ...(asking
      ? [
          el("ui-text", { tone: "danger" }, [w.t("deleteOrphanAsk", { path: orphan.path })]),
          el("ui-row", { gap: 2, wrap: true }, [
            el("ui-button", { tone: "danger" }, [w.t("delete")], { press: () => void actions.confirmDeleteOrphan(orphan.path) }),
            el("ui-button", {}, [w.t("keep")], { press: () => actions.askDeleteOrphan(null) }),
          ]),
        ]
      : []),
  ], { contextmenu: (e) => actions.orphanMenu(orphan, { x: e.x, y: e.y }) });
}

/** The unlisted pages: never added or deleted by themselves; the person does either. */
export function unlistedSection(w: Words, state: ListingState, actions: ListingActions): ElementNode[] {
  if (state.orphans.length === 0) return [];
  return [
    el("ui-panel", { label: w.t("unlistedHeading") }, [
      el("ui-stack", { gap: 2, pad: 3 }, [
        el("ui-heading", { level: 2 }, [w.t("unlistedHeading")]),
        el("ui-text", { emphasis: "low" }, [w.t("unlistedText", { folder: state.wikiFolder, file: state.file })]),
        ...state.orphans.map((orphan) => orphanRow(w, orphan, state, actions)),
      ]),
    ]),
  ];
}

/** The folder's subfolders and pages, then (at the top) the unlisted pages. */
export function listingBody(w: Words, state: ListingState, actions: ListingActions): ElementNode[] {
  const folder = state.folder;
  return [
    ...folder.folders.map((sub) => folderCard(w, sub, actions)),
    ...folder.docs.map((doc) => pageCard(w, doc, state, actions)),
    ...(folder.path === "" ? unlistedSection(w, state, actions) : []),
  ];
}
