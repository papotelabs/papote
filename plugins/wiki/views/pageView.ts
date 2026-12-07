// A page open (wiki: Wiki plugin › The tab): the breadcrumb of its folder, its name and tools
// (Edit, Settings, Delete), its Markdown through `ui-markdown`, then its Sources, folded by
// default: each a link (a file opens in Files, a URL outside Papote) or a note, with Remove; Add
// source and Edit sources (the index, in Files). `ui-markdown` draws `[[links]]` as chips, and
// `mermaid` and `salt` blocks when the Diagrams plugin is added (wiki: Diagrams plugin).

import { el, type ElementNode } from "@papote/plugin/view";
import type { DocRecord, Source } from "../shared/types.ts";
import { breadcrumb, deleteAsk, pageTools, type ListingActions } from "./listing.ts";
import { headings, sourceHref, sourceName } from "./model.ts";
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

/** The page's body: its head, its Markdown, its sources. */
export function pageBody(w: Words, state: PageState, actions: PageActions): ElementNode[] {
  const doc = state.doc;
  // A page that opens with its own `# ` heading shows that one: the name is not drawn twice.
  const titled = headings(doc.documentation)[0]?.level === 1;
  const body: ElementNode[] = [
    el("ui-row", { gap: 2, justify: "between", align: "center", wrap: true }, [breadcrumb(w, doc.dir, false), pageTools(w, doc, actions)]),
  ];
  if (!titled) body.push(el("ui-heading", { level: 1 }, [doc.name]));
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
