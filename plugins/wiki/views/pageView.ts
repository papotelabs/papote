// A page open (wiki: Wiki plugin › The tab): a `ui-page-header` with its name, its description
// and tools (Edit, Settings, Delete), then the breadcrumb of its folder, its Markdown through
// `ui-markdown` (its own `# ` heading stays in it), then its Sources, folded by default: each a
// link (a file opens in Files, a URL outside Papote) or a note, with Remove; Add source and Edit
// sources (the index, in Files). `ui-markdown` draws `[[links]]` as chips, and `mermaid` and
// `salt` blocks when the Diagrams plugin is added (wiki: Diagrams plugin).

import { el, navigate, segmentsOf, workspaceLink, type ElementNode, type ToolbarItem } from "@papote/plugin/view";
import type { DocRecord, Source } from "../shared/types.ts";
import { breadcrumb, deleteAsk, type ListingActions } from "./listing.ts";
import { sourceHref, sourceName } from "./model.ts";
import type { Words } from "./strings.ts";

export interface PageActions extends ListingActions {
  toggleSources(): void;
  addSource(): void;
  removeSource(index: number): Promise<void>;
  markdownLink(href: string, path: string | undefined, anchor: string | undefined): void;
}

export interface PageState {
  doc: DocRecord;
  /** The heading the address names, and whether the page has it. */
  heading: string | null;
  /** The heading's anchor, as `ui-markdown` makes it: what is scrolled to. */
  anchor: string | null;
  headingMissing: boolean;
  /** Raised for each new heading to scroll to. */
  scrollSeq: number;
  sourcesOpen: boolean;
  confirming: string | null;
  /** The index, relative to the workspace: where the sources are kept. */
  file: string;
}

const SOURCE_ICONS: Record<Source["kind"], string> = { file: "file", url: "globe", text: "message-square" };

function sourceRow(w: Words, source: Source, index: number, actions: PageActions): ElementNode {
  const name = sourceName(source, 4000);
  const href = sourceHref(source);
  const shown: ElementNode[] = [];
  if (href !== null) shown.push(el("ui-link", { href }, [sourceName(source)]));
  else shown.push(el("ui-text", {}, [name]));
  if (source.kind === "url" && source.title) shown.push(el("ui-text", { emphasis: "low", size: "small" }, [source.url]));
  return el("ui-row", { gap: 2, align: "start", justify: "between" }, [
    el("ui-row", { gap: 2, align: "start" }, [el("ui-badge", { icon: SOURCE_ICONS[source.kind] }, []), el("ui-stack", { gap: 0 }, shown)]),
    el("ui-icon-button", { icon: "x", label: w.t("removeSource", { name: sourceName(source, 40) }), size: "small" }, [], { press: () => void actions.removeSource(index) }),
  ]);
}

/** Sources (N): a fold, then the list, Add source and Edit sources. */
function sourcesSection(w: Words, state: PageState, actions: PageActions): ElementNode {
  const sources = state.doc.sources;
  // A folded section sends no children: the rows are drawn only once it opens.
  const body = state.sourcesOpen
    ? [
        el("ui-stack", { gap: 2 }, [
          ...(sources.length === 0 ? [el("ui-text", { emphasis: "low" }, [w.t("noSources")])] : sources.map((source, i) => sourceRow(w, source, i, actions))),
          el("ui-row", { gap: 2, wrap: true, align: "center" }, [
            el("ui-button", { icon: "plus" }, [w.t("addSource")], { press: () => actions.addSource() }),
            el("ui-link", { href: `file:${state.file}` }, [w.t("editSources")]),
          ]),
        ]),
      ]
    : [];
  return el("ui-disclosure", { label: w.t("sourcesHeading", { count: sources.length }), open: state.sourcesOpen }, body, { toggle: () => actions.toggleSources() });
}

/**
 * The page's header: its name and description, Edit (its file in Files), Settings and Delete. The
 * toolbar's control is the wand's slot: the shell draws there the wand of the place `wiki.page`
 * around the page, beside the tools, as it did in the tools row.
 */
export function pageHeader(w: Words, doc: DocRecord, actions: PageActions): ElementNode {
  const items: ToolbarItem[] = [
    { key: "edit", label: w.t("edit"), icon: "pencil", show: "auto" },
    { key: "settings", label: w.t("settingsOf", { name: doc.name }), icon: "settings", iconOnly: true, show: "auto" },
    { key: "delete", label: w.t("deleteOf", { name: doc.name }), icon: "trash-2", tone: "danger", iconOnly: true },
  ];
  const act: Record<string, () => void> = {
    edit: () => navigate(workspaceLink(["files", ...segmentsOf(doc.page)], { view: "text" })),
    settings: () => actions.openSettings(doc.id),
    delete: () => actions.askDelete(doc.id),
  };
  return el("ui-page-header", { title: doc.name, icon: "file-text", ...(doc.description === "" ? {} : { meta: doc.description }) }, [
    el("ui-page-toolbar", { label: w.t("pageActions", { name: doc.name }), overflowLabel: w.t("moreActions"), items }, [el("ui-row", { gap: 0, wandSlot: true })], {
      press: ({ key }) => act[key]?.(),
    }),
  ]);
}

/** The page's body: its folder's breadcrumb, its Markdown, its sources. */
export function pageBody(w: Words, state: PageState, actions: PageActions): ElementNode[] {
  const doc = state.doc;
  const body: ElementNode[] = [breadcrumb(w, doc.dir, false)];
  if (state.confirming === doc.id) body.push(deleteAsk(w, doc, actions));
  if (state.headingMissing && state.heading !== null) body.push(el("ui-text", { tone: "warning" }, [w.t("noHeading", { page: doc.name, heading: state.heading })]));
  if (doc.documentation === "") {
    body.push(el("ui-empty", { title: w.t("notWritten"), text: doc.description === "" ? w.t("noDescription") : doc.description, icon: "file-text" }, [el("ui-link", { href: `file:${doc.page}` }, [w.t("edit")])]));
  } else {
    const scrollTo = state.anchor !== null && !state.headingMissing ? { scrollTo: { anchor: state.anchor, seq: state.scrollSeq } } : {};
    body.push(
      el("ui-markdown", { text: doc.documentation, path: doc.page, wikiLinks: true, ...scrollTo }, [], {
        link: ({ href, path, anchor }) => actions.markdownLink(href, path, anchor),
      }),
    );
  }
  body.push(sourcesSection(w, state, actions));
  return body;
}
