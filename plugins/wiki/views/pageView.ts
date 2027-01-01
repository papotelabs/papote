// A page open (wiki: Wiki plugin › The tab): a `ui-page-header` with its name, its description
// and tools (Edit in Files, Page settings, Delete page), then the breadcrumb of its folder, its
// Markdown through `ui-markdown` (its own `# ` heading stays in it), or, unwritten, a way to write
// it; then its Sources, folded by default: in a box that scrolls past a few, each a link (a file
// opens in Files, a URL outside Papote) or a note, with Remove; Add source and Edit list in Files
// (the index). `ui-markdown` draws `[[links]]` as chips, and `mermaid` and `salt` blocks when the
// Diagrams plugin is added (wiki: Diagrams plugin).

import { el, navigate, segmentsOf, workspaceLink, type ElementNode, type ToolbarItem } from "@papote/plugin/view";
import type { DocRecord, DocSummary, Source } from "../shared/types.ts";
import { keepOf } from "./drafts.ts";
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
  /** Whether the delete asked runs. */
  busy: boolean;
  /** The index, relative to the workspace: where the sources are kept. */
  file: string;
}

/** Opens `doc`'s file in Files as Text (not Rendered): its Markdown is what is edited. */
export function openAsText(doc: DocSummary): void {
  navigate(workspaceLink(["files", ...segmentsOf(doc.page)], { view: "text" }));
}

/** A URL's and a note's icon: a file's link is a chip that has its own. */
const SOURCE_ICONS: Record<Exclude<Source["kind"], "file">, string> = { url: "globe", text: "message-square" };

function sourceRow(w: Words, source: Source, index: number, actions: PageActions): ElementNode {
  const href = sourceHref(source);
  const shown: ElementNode[] = [href === null ? el("ui-text", {}, [sourceName(source, 4000)]) : el("ui-link", { href, truncate: true }, [sourceName(source)])];
  if (source.kind === "url" && source.title) shown.push(el("ui-text", { emphasis: "low", size: "small", truncate: true }, [source.url]));
  const what = source.kind === "file" ? [] : [el("ui-badge", { icon: SOURCE_ICONS[source.kind] }, [])];
  return el("ui-row", { gap: 2, align: "start", justify: "between" }, [
    el("ui-row", { gap: 2, align: "start" }, [...what, el("ui-stack", { gap: 0 }, shown)]),
    el("ui-icon-button", { icon: "x", label: w.t("removeSource", { name: sourceName(source, 40) }), size: "small" }, [], { press: () => void actions.removeSource(index) }),
  ]);
}

/** Sources (N): a fold, then the list in a box that scrolls, Add source and Edit list in Files. */
function sourcesSection(w: Words, state: PageState, actions: PageActions): ElementNode {
  const sources = state.doc.sources;
  const list =
    sources.length === 0
      ? el("ui-text", { emphasis: "low" }, [w.t("noSources")])
      : el("ui-scroll", { label: w.t("sourcesList", { name: state.doc.name }), keep: keepOf("sources:", state.doc.id) }, [el("ui-stack", { gap: 2 }, sources.map((source, i) => sourceRow(w, source, i, actions)))]);
  // A folded section sends no children: the rows are drawn only once it opens.
  const body = state.sourcesOpen
    ? [
        el("ui-stack", { gap: 2 }, [
          list,
          el("ui-row", { gap: 2, wrap: true, align: "center" }, [
            el("ui-button", { icon: "plus" }, [w.t("addSource")], { press: () => actions.addSource() }),
            el("ui-button", { icon: "file-pen" }, [w.t("editSources")], { press: () => navigate(workspaceLink(["files", ...segmentsOf(state.file)], { view: "text" })) }),
          ]),
        ]),
      ]
    : [];
  return el("ui-disclosure", { label: w.t("sourcesHeading", { count: sources.length }), open: state.sourcesOpen }, body, { toggle: () => actions.toggleSources() });
}

/**
 * The page's header: its name and description, Edit in Files, Page settings and Delete page, each
 * folding into the overflow menu when narrow, Edit in Files last. The header is the wand's slot:
 * the shell draws there the wand of the place `wiki.page` around the page, after the actions.
 */
export function pageHeader(w: Words, doc: DocRecord, actions: PageActions): ElementNode {
  const items: ToolbarItem[] = [
    { key: "edit", label: w.t("edit"), icon: "file-pen", show: "auto" },
    { key: "settings", label: w.t("pageSettings"), icon: "settings", iconOnly: true, show: "auto" },
    { key: "delete", label: w.t("deletePage"), icon: "trash-2", tone: "danger", iconOnly: true, show: "auto" },
  ];
  const act: Record<string, () => void> = {
    edit: () => void actions.editInFiles(doc),
    settings: () => actions.openSettings(doc.id),
    delete: () => actions.askDelete(doc.id),
  };
  return el("ui-page-header", { title: doc.name, icon: "file-text", wandSlot: true, ...(doc.description === "" ? {} : { meta: doc.description }) }, [
    el("ui-page-toolbar", { label: w.t("pageActions", { name: doc.name }), overflowLabel: w.t("moreActions"), items }, [], {
      press: ({ key }) => act[key]?.(),
    }),
  ]);
}

/** The page's body: its folder's breadcrumb, its Markdown (or a way to write it), its sources. */
export function pageBody(w: Words, state: PageState, actions: PageActions): ElementNode[] {
  const doc = state.doc;
  const body: ElementNode[] = [breadcrumb(w, doc.dir, false)];
  if (state.confirming === doc.id) body.push(deleteAsk(w, doc, state.busy, actions));
  if (state.headingMissing && state.heading !== null) body.push(el("ui-text", { tone: "warning" }, [w.t("noHeading", { page: doc.name, heading: state.heading })]));
  if (doc.documentation === "") {
    const write = el("ui-button", { tone: "primary", icon: "file-pen" }, [w.t("writeInFiles")], { press: () => void actions.editInFiles(doc) });
    body.push(el("ui-empty", { title: w.t("unwrittenTitle"), text: doc.description === "" ? w.t("unwrittenText") : doc.description, icon: "file-text" }, [write]));
  } else {
    const scrollTo = state.anchor !== null && !state.headingMissing ? { scrollTo: { anchor: state.anchor, seq: state.scrollSeq } } : {};
    body.push(
      // `keep`: the shell brings back where this page was read, and its folds.
      el("ui-markdown", { text: doc.documentation, path: doc.page, wikiLinks: true, keep: keepOf("page:", doc.id), ...scrollTo }, [], {
        link: ({ href, path, anchor }) => actions.markdownLink(href, path, anchor),
      }),
    );
  }
  body.push(sourcesSection(w, state, actions));
  return body;
}
