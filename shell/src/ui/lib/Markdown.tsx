// `ui-markdown`: a Markdown document (a README, a wiki page) drawn from the safe tree of
// state/markdown.ts, never from an HTML string: the HTML a README uses (`<div align>`, `<img
// width>`, `<details>`…) is read into that same tree (state/markdownHtml.ts), any other tag shown
// as text. An `https:` link opens as a web link (state/external.ts; an `http:` one too
// with `httpLinks`, its tooltip saying it is not encrypted); a `#anchor` of a
// heading of this document is scrolled to here; any other local link (a relative path, an
// anchor of no heading here) goes to `onLink`, resolved against `path`. An image that is a file
// of the workspace (a relative path, read from `path`'s folder) is loaded at once, through the
// Files plugin; an `https:` one on a click of its placeholder; any other never (state/markdown.ts).
// While it scrolls itself, `onPlace` hears where (markdownScroll.ts) and `scrollTo` goes back there.
// With `wikiLinks`, `[[target]]` links and Markdown links to a plugin's scheme (`[words](file:x)`)
// are drawn as link chips, all of the document resolved in one batch (state/wikiLinks.ts). A fenced block of a language a plugin draws (`shell.fence`, the Diagrams plugin's `mermaid` and
// `salt`) is drawn by that plugin's render frame (diagrams/); any other stays code. With `keep`,
// its scroll, its folds and its diagrams' zoom are kept (markdownKept.ts names each by its place).

import type { MarkdownScroll, MarkdownScrollTo } from "@papote/plugin";
import { Show, createEffect, createMemo, createUniqueId, on, onCleanup, onMount, splitProps } from "solid-js";
import { wikiHrefs, wikiLinkOf } from "../../state/wikiLinks";
import { LinkChip } from "../links/LinkChip";
import { useLinkResolution } from "../links/LinkedText";
import { useFenceDiagrams } from "./diagrams/fenceDiagrams";
import { throttle } from "../../editor/throttle";
import { MAX_DOCUMENT } from "../../state/markdown";
import { createParsedMarkdown } from "../../state/parsedMarkdown";
import { followLocal, type LocalTarget } from "../../state/markdownLinks";
import { MdFileImage } from "./MarkdownFileImage";
import { MarkdownPlain } from "./MarkdownPlain";
import { MdBlocks, type MdDraw } from "./MarkdownTree";
import { mdt } from "./markdownStrings";
import { DOC_BODY, DOC_CUT, DOC_LOOK, DOC_ROOT, wikiSource } from "./markdownLook";
import { blockBoxes, placeOf, scrollTopOf } from "./markdownScroll";
import { keptPlaces } from "./markdownKept";
import { useKeptScroll } from "./keptScroll";
import { classes, type Native } from "./native";

/** A local link followed: as written, and what it names (state/markdownLinks.ts). */
export type MarkdownLink = LocalTarget & { href: string };

export interface MarkdownProps extends Native<HTMLDivElement> {
  text: string;
  /** The document's own path (`docs/README.md`): relative links resolve against its folder. */
  path?: string;
  /** Added to each heading's level, at most h6: 0 in a tab (a `#` is the page's h1). */
  headingOffset?: number;
  onLink?: ((link: MarkdownLink) => void);
  /** Draws `[[target]]` and `[[target|label]]` outside code as link chips. */
  wikiLinks?: boolean;
  /** The scheme a target without one resolves through (the hosting plugin's, `wiki`); none leaves it as text. */
  linkScheme?: string | null;
  /** A `[[target]]` chip was followed, after the shell opened it: `href` the target as written. */
  onWikiLink?: ((href: string) => void);
  /** `http:` links open too, their tooltip saying "not encrypted"; off by default (`https:` only). Never images. */
  httpLinks?: boolean;
  /** Followed once per `seq`: `block` (and `top`) when given, else the heading `anchor` (and `top`). */
  scrollTo?: MarkdownScrollTo;
  /** Where it is scrolled to, at most every 100 ms; asked only while it is given. */
  onPlace?: ((place: MarkdownScroll) => void);
  /** The write a code block's copy button makes, as `MdDraw.copyCode`; absent: no button (a plugin's text copies only through its grant). */
  copyCode?: MdDraw["copyCode"];
  /**
   * The owner's name (useKept.ts): the scroll place (a `scrollTo` wins), each `<details>` the
   * person folded or opened and each diagram's zoom are kept under it, by their place in the text.
   */
  keep?: string;
}

/** How often `onPlace` is told, as the code editor's `scroll`. */
const PLACE_MS = 100;

export function Markdown(props: MarkdownProps) {
  const [own, rest] = splitProps(props, ["text", "path", "headingOffset", "onLink", "wikiLinks", "linkScheme", "onWikiLink", "httpLinks", "scrollTo", "onPlace", "copyCode", "keep", "class", "ref"]);
  const keptRef = useKeptScroll(() => own.keep);
  const prefix = `md${createUniqueId()}`;
  let root: HTMLDivElement | undefined;
  let body: HTMLElement | undefined;
  // Parsed on the page when small, else in a worker (state/parsedMarkdown.ts).
  const parsed = createParsedMarkdown(() => ({ kind: "document", text: own.text, headingOffset: own.headingOffset ?? 0, wikiLinks: own.wikiLinks === true, path: own.path, httpLinks: own.httpLinks === true }));
  const tree = () => parsed().blocks;
  const places = createMemo(() => keptPlaces(tree()));
  const scheme = () => own.linkScheme ?? null;
  // Every link of the document, asked in one batch (and again when one is dropped from the cache).
  useLinkResolution(createMemo(() => {
    if (own.wikiLinks !== true) return [];
    const out: string[] = [];
    for (const href of wikiHrefs(tree())) {
      const link = wikiLinkOf(href, scheme());
      if (link !== null) out.push(link);
    }
    return out;
  }));
  // `shell.fence`: the fence languages the workspace's plugins draw (wiki: Diagrams plugin).
  const diagrams = useFenceDiagrams();
  const idOf = (slug: string) => `${prefix}-${slug}`;

  /** Scrolls to the heading of this document whose anchor is `anchor`; false when there is none. */
  const scrollTo = (anchor: string): boolean => {
    const heading = root?.ownerDocument.getElementById(idOf(anchor.toLowerCase()));
    if (!heading || !root?.contains(heading)) return false;
    heading.scrollIntoView({ block: "start" });
    heading.focus({ preventScroll: true });
    return true;
  };

  const headings = () => {
    const prefixed = `${prefix}-`;
    return Array.from(body?.querySelectorAll(`[id^="${prefixed}"]`) ?? [], (el) => ({ el, anchor: el.id.slice(prefixed.length) }));
  };
  /* eslint-disable-next-line solid/reactivity -- called from the scroll listener, as an onClick is */
  const sendPlace = throttle(() => { if (root && body) own.onPlace?.(placeOf(root, body, headings())); }, PLACE_MS, true);
  onMount(() => {
    const el = root;
    if (!el) return;
    const onScroll = () => { if (own.onPlace) sendPlace(undefined); };
    el.addEventListener("scroll", onScroll, { passive: true });
    onCleanup(() => { el.removeEventListener("scroll", onScroll); sendPlace.cancel(); });
  });
  /** Scrolls to a place a `scroll` event gave: `block` when given, else the heading `anchor`. */
  const goTo = (to: MarkdownScrollTo) => {
    if (!root || !body) return;
    const top = to.top ?? 0;
    let at: number | null = null;
    if (to.block !== undefined) at = scrollTopOf(blockBoxes(root, body), to.block, top);
    else if (to.anchor !== undefined) {
      const heading = headings().find((h) => h.anchor === to.anchor?.toLowerCase());
      if (heading) at = heading.el.getBoundingClientRect().top - root.getBoundingClientRect().top - root.clientTop + root.scrollTop + top;
    }
    if (at !== null) root.scrollTop = Math.max(0, at);
  };
  // After the blocks of this render are drawn: an effect runs once the DOM is up to date. A
  // document parsed in a worker has no blocks until it answers: its place is gone to then.
  createEffect(on(() => (parsed().ready ? own.scrollTo?.seq : undefined), () => {
    const to = own.scrollTo;
    if (!to) return;
    // The owner's place wins over the kept one.
    if (parsed().ready) keptRef.stop();
    goTo(to);
  }));

  const follow = (href: string) => {
    const { here, ...target } = followLocal(href, own.path);
    if (here && target.anchor !== undefined && scrollTo(target.anchor)) return;
    own.onLink?.({ href, ...target });
  };

  const draw: MdDraw = {
    look: DOC_LOOK,
    headingId: idOf,
    // A store page's image: documentMarkdown makes none.
    image: () => null,
    // A file of the workspace, its path already resolved against `path`'s folder by the parse.
    fileImage: (file, alt, size) => <MdFileImage class={DOC_LOOK.picture} path={file} alt={alt} width={size?.width} height={size?.height} />,
    webImages: true,
    // Read at each click: the parse above made `http:` links only while it is on.
    get httpLinks() {
      return own.httpLinks === true;
    },
    local: follow,
    wiki: (href, label) => (
      <Show when={wikiLinkOf(href, scheme())} fallback={wikiSource(href, label)}>
        {(link) => <LinkChip link={link()} label={label} onFollow={() => own.onWikiLink?.(href)} />}
      </Show>
    ),
    // Read in MdBlocks' tracking scope: a plugin added or removed draws its blocks or gives them back.
    get diagram() {
      return diagrams();
    },
    // Read where the button is drawn and at its press: a grant given or taken back shows at once.
    get copyCode() {
      return own.copyCode;
    },
    kept: (block) => {
      const keep = own.keep;
      const at = places().get(block);
      return keep === undefined || at === undefined ? undefined : { keep, at };
    },
  };

  return (
    <div
      {...rest}
      ref={(el) => {
        root = el;
        keptRef(el);
        if (typeof own.ref === "function") own.ref(el);
      }}
      class={classes(DOC_ROOT, own.class)}
    >
      <article class={DOC_BODY} ref={body} data-select-scope="" aria-busy={parsed().ready ? undefined : "true"}>
        <Show when={parsed().plain} fallback={<MdBlocks blocks={tree()} draw={draw} />}>
          {(plain) => <MarkdownPlain reason={plain().reason} text={plain().text} />}
        </Show>
        <Show when={own.text.length > MAX_DOCUMENT}>
          <p class={DOC_CUT} data-md-aside="">{mdt("cut", { size: MAX_DOCUMENT / 1024 })}</p>
        </Show>
      </article>
    </div>
  );
}
