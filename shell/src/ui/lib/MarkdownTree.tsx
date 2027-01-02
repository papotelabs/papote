// Draws the safe Markdown tree of state/markdown.ts with Solid: every node is an element or a
// text, no HTML string is ever parsed. What differs by where it shows (a store page's About,
// a view's `ui-markdown`) comes in `draw`: the classes, the heading levels, how an image and a
// local link are handled. An `https:` link opens in the Browser tab or the system browser
// (`onExternalClick`), an `http:`
// one too where `draw.httpLinks` is on, its tooltip saying it is not encrypted; a local link
// (relative, `#anchor`) never navigates the page: it goes to `draw.local`. A file of the workspace
// is an image `draw.fileImage` fetches; an `https:` image loads on a click of its placeholder
// where `draw.webImages` is on (in a browser tab, a link and a note: the server's page policy blocks
// web images there); any other image is a placeholder with its alt text. A code block
// that stays code (no diagram) has a copy button in its corner only where the caller gives
// `draw.copyCode`, the write its press makes: the clipboard is the caller's choice, never a
// default. The shell's own text (a settled reply) gives `copyShownCode`; a text a plugin wrote,
// the plugin's grant (ui/plugins/RemoteCopy.tsx) or nothing. The button copies the block's source
// as written; the corner is no part of the text (shownText.ts), nor is the block's language, named
// in the band above its lines. A table scrolls sideways in its own box, shaded at the ends that
// hide more (scrollEdges.ts), its columns no narrower than their text asks (state/markdownTable.ts).
// A link chip is drawn with the punctuation written against it (state/chipGlue.ts). What a document's HTML adds
// (state/markdownHtml.ts) is drawn here as elements too: an aligned `<div>`, `<details>`, `<sub>`,
// `<sup>`, `<kbd>`, an image's asked size, and a GitHub alert as a labelled note.

import { For, Index, Match, Show, Switch, createMemo, createSignal, onCleanup, onMount, untrack, type JSX } from "solid-js";
import { SCROLL_FOCUS } from "./scrollFocus";
import { Dynamic } from "solid-js/web";
import { glueChips } from "../../state/chipGlue";
import { externalTitle, onExternalClick } from "../../state/external";
import type { MdAlign, MdBlock, MdHeadingLevel, MdImageSize, MdInline, MdItem, MdTextAlign } from "../../state/markdown";
import { columnMinWidths } from "../../state/markdownTable";
import { GluedChip } from "../links/GluedChip";
import { CopyButton } from "./copy/Copy";
import { clipboardFailed, copyShown, type CopyFailure } from "./copy/copyModel";
import { Glyph } from "./Icon";
import { lib } from "./libStrings";
import { isBrowserMode } from "../../api/launch";
import { MdPicture, MdWebImage, MdWebImageLink } from "./MarkdownImages";
import { mdt } from "./markdownStrings";
import { MD_ALERT, MD_ALERT_KIND, MD_ALERT_TONE, MD_DETAILS, MD_DIV, MD_KBD, MD_TABLE_BOX, MD_TABLE_SHADE, wikiSource } from "./markdownLook";
import { cx } from "./native";
import { readOpen, type KeptAt } from "./markdownKept";
import { watchScrollEdges, type ScrollEdges } from "./scrollEdges";
import { useKept } from "./useKept";

/** The classes of each node. */
export interface MdLook {
  p: string;
  heading: Record<MdHeadingLevel, string>;
  pre: string;
  preCode: string;
  quote: string;
  list: string;
  /** A task list's item: its box, then its text. */
  task: string;
  code: string;
  link: string;
  hr: string;
  tableWrap: string;
  table: string;
  th: string;
  td: string;
  /** An image's placeholder: one that is not loaded, or not yet. */
  picture: string;
}

export interface MdDraw {
  look: MdLook;
  /** The DOM id of the heading whose anchor is `slug`; none where anchors are not kept. */
  headingId?: (slug: string) => string | undefined;
  /** An image the tree may show (a store page's listed `aboutImages`). */
  image: (path: string, alt: string) => JSX.Element;
  /** A file of the workspace shown as an image, `path` from its root (MarkdownFileImage.tsx); without it, a placeholder. `size`: what a document's `<img>` asked for. */
  fileImage?: (path: string, alt: string, size?: MdImageSize) => JSX.Element;
  /** Whether an `https:` image's placeholder loads it on a click (MarkdownImages.tsx); else it is a plain placeholder. */
  webImages?: boolean;
  /** Whether an `http:` link opens (a `ui-markdown` with `httpLinks`); without it a click on one opens nothing. */
  httpLinks?: boolean;
  /** A local link was followed (click, Enter); the page does not navigate. */
  local: (href: string) => void;
  /** A `[[target]]` link (with `wikiLinks`); without it, the brackets are drawn as written. */
  wiki?: (href: string, label: string | null) => JSX.Element;
  /** Fenced blocks of the languages in `langs` (`mermaid`, `salt`) drawn as pictures by `draw`; others stay code. `kept`: where the picture keeps its zoom. */
  diagram?: { langs: ReadonlySet<string>; draw: (lang: string, source: string, kept?: KeptAt) => JSX.Element };
  /** Where a fold or a fenced block keeps what the person did to it (markdownKept.ts); none: nothing is kept. */
  kept?: (block: MdBlock) => KeptAt | undefined;
  /**
   * The write a code block's copy button makes; absent: no button. The shell's own text gives
   * {@link copyShownCode}; a text a plugin wrote gives the plugin's grant (RemoteCopy.tsx's
   * useGrantCodeCopy), or nothing. Read where the button is drawn and again at its press.
   */
  copyCode?: CodeCopy;
}

/** The write a code block's copy button makes: `null` when the text is on the clipboard, else why not. */
export type CodeCopy = (text: string) => Promise<CopyFailure | null>;

const ALIGN: Record<Exclude<MdAlign, null>, string> = { start: "text-start", center: "text-center", end: "text-end" };
const alignOf = (a: MdAlign | undefined) => (a ? ALIGN[a] : "text-start");
/** A block's own alignment (a document's `align`); none where it is not set, so it follows its box. */
const blockAlign = (a: MdTextAlign | undefined) => (a ? ALIGN[a] : undefined);

export function MdBlocks(props: { blocks: MdBlock[]; draw: MdDraw }) {
  const look = () => props.draw.look;
  return (
    <For each={props.blocks}>
      {(b) => (
        <Switch>
          <Match when={b.t === "p" && b}>{(p) => <p class={cx(look().p, blockAlign(p().align))}><MdInlines nodes={p().children} draw={props.draw} /></p>}</Match>
          <Match when={b.t === "heading" && b}>
            {(h) => {
              const id = () => (h().slug === "" ? undefined : props.draw.headingId?.(h().slug));
              return (
                <Dynamic component={`h${h().level}`} class={cx(look().heading[h().level], blockAlign(h().align))} id={id()} tabindex={id() === undefined ? undefined : -1}>
                  <MdInlines nodes={h().children} draw={props.draw} />
                </Dynamic>
              );
            }}
          </Match>
          <Match when={b.t === "pre" && b.lang !== null && props.draw.diagram?.langs.has(b.lang.toLowerCase()) === true && b}>
            {(c) => {
              const lang = (c().lang ?? "").toLowerCase();
              const kept = props.draw.kept?.(c());
              // With no name, drawn with the two arguments it always had.
              return kept === undefined ? props.draw.diagram?.draw(lang, c().value) : props.draw.diagram?.draw(lang, c().value, kept);
            }}
          </Match>
          <Match when={b.t === "pre" && b}>{(c) => <MdCode code={c()} draw={props.draw} />}</Match>
          <Match when={b.t === "quote" && b}>{(q) => <blockquote class={look().quote}><MdBlocks blocks={q().children} draw={props.draw} /></blockquote>}</Match>
          <Match when={b.t === "list" && b}>
            {(l) => (
              <Dynamic component={l().ordered ? "ol" : "ul"} class={look().list} start={l().start ?? undefined}>
                <For each={l().items}>{(item) => <MdListItem item={item} draw={props.draw} />}</For>
              </Dynamic>
            )}
          </Match>
          <Match when={b.t === "table" && b}>{(t) => <MdTable table={t()} draw={props.draw} />}</Match>
          <Match when={b.t === "hr"}><hr class={look().hr} /></Match>
          <Match when={b.t === "div" && b}>{(d) => <div class={cx(MD_DIV, ALIGN[d().align])}><MdBlocks blocks={d().children} draw={props.draw} /></div>}</Match>
          <Match when={b.t === "details" && b}>{(d) => <MdDetails details={d()} draw={props.draw} />}</Match>
          <Match when={b.t === "alert" && b}>{(a) => <MdAlert alert={a()} draw={props.draw} />}</Match>
        </Switch>
      )}
    </For>
  );
}

/**
 * A document's `<details>`: the browser's own disclosure, so the keyboard folds it; without a
 * summary, the shell's word. Where the document is kept (`draw.kept`), the fold the person set is
 * kept and wins over the document's `open`.
 */
function MdDetails(props: { details: Extract<MdBlock, { t: "details" }>; draw: MdDraw }) {
  const place = () => props.draw.kept?.(props.details);
  const [kept, setKept] = useKept<boolean | null>(() => place()?.keep, `${untrack(place)?.at ?? ""}open`, null, readOpen);
  return (
    <details
      class={MD_DETAILS.box}
      open={kept() ?? props.details.open}
      onToggle={(e) => {
        const open = e.currentTarget.open;
        setKept(open === props.details.open ? null : open);
      }}
    >
      <summary class={MD_DETAILS.summary}>
        <Show when={props.details.summary.length > 0} fallback={mdt("details")}>
          <MdInlines nodes={props.details.summary} draw={props.draw} />
        </Show>
      </summary>
      <div class={MD_DETAILS.body}><MdBlocks blocks={props.details.children} draw={props.draw} /></div>
    </details>
  );
}

/** A GitHub alert: a note with its kind's mark and label first, in the kind's tone. */
function MdAlert(props: { alert: Extract<MdBlock, { t: "alert" }>; draw: MdDraw }) {
  const kind = () => MD_ALERT_KIND[props.alert.kind];
  const tone = () => MD_ALERT_TONE[kind().tone];
  return (
    <div class={cx(MD_ALERT.box, tone().box)} role="note" data-md-alert={props.alert.kind} data-tone={kind().tone}>
      <p class={cx(MD_ALERT.label, tone().label)}><Glyph name={kind().icon} />{mdt(`alert.${props.alert.kind}`)}</p>
      <MdBlocks blocks={props.alert.children} draw={props.draw} />
    </div>
  );
}

/** A code block's box: what its copy button is placed in (`data-md-code`: the streaming caret, tailwind.css). */
const CODE_BOX = "group/code relative min-inline-0";
/** Room after the lines for the button: text is under it only in a block that scrolls sideways, and scrolls clear of it. */
const CODE_ROOM = "pe-[2.25rem]";
/** The button's corner: shown while the block is hovered or holds the focus, always where nothing hovers (touch). */
const CODE_COPY =
  "absolute inset-bs-1 inset-e-1 flex rounded-sm border border-border bg-surface opacity-0 transition-opacity select-none group-hover/code:opacity-100 group-focus-within/code:opacity-100 motion-reduce:transition-none [@media(hover:none)]:opacity-100";
/** A block with a language: a band above its lines for the language's name, as a drawn block has (diagrams/MarkdownDiagram.tsx). */
const CODE_LANG_ROOM = "pbs-5";
/** The language, in that band's corner: above the lines, so never over the code; never selected nor clicked. */
const CODE_LANG = "pointer-events-none absolute inset-bs-[0.3rem] inset-e-[0.6rem] max-inline-[60%] truncate font-mono text-xs leading-[1.2] text-muted select-none";
/** In a block with a copy button: faded out while the button shows; before the button where nothing hovers and it always shows. */
const CODE_LANG_COPY = "transition-opacity motion-reduce:transition-none [@media(hover:hover)]:group-hover/code:opacity-0 [@media(hover:hover)]:group-focus-within/code:opacity-0 [@media(hover:none)]:inset-e-[2.5rem]";

/**
 * The shell's own write of a code block's text, for a text the shell itself writes or an agent's
 * settled reply: what the person sees, so no grant is asked (copyModel.ts). Never for a text a
 * plugin wrote.
 */
export const copyShownCode: CodeCopy = (text) => copyShown(text, typeof navigator === "undefined" ? undefined : navigator.clipboard);

/**
 * A fenced or indented code block, with a button that copies its source as written: `source`
 * where the parser's safeguards changed the text drawn (state/markdownSource.ts), else `value`.
 */
function MdCode(props: { code: Extract<MdBlock, { t: "pre" }>; draw: MdDraw }) {
  /** The caller's write, read at the press; nothing is written where the button is going (a grant just taken back). */
  const copy: CodeCopy = (text) => {
    const own = props.draw.copyCode;
    return own === undefined ? Promise.resolve(clipboardFailed()) : own(text);
  };
  return (
    <div class={CODE_BOX} data-md-code="">
      {/* The language as written, before the code for a screen reader; no part of the block's text (shownText.ts's NOT_TEXT). */}
      <Show when={props.code.lang}>
        {(lang) => <span class={cx(CODE_LANG, props.draw.copyCode !== undefined && CODE_LANG_COPY)} data-not-text="" data-md-lang="">{lang()}</span>}
      </Show>
      {/* Focusable, and a named group, so a long line scrolls by the keyboard too. */}
      <pre class={cx(props.draw.look.pre, CODE_ROOM, props.code.lang !== null && CODE_LANG_ROOM)} role="group" aria-label={mdt("code.block")} {...SCROLL_FOCUS} data-lang={props.code.lang ?? undefined}><code class={props.draw.look.preCode}>{props.code.value}</code></pre>
      <Show when={props.draw.copyCode !== undefined}>
        {/* The button and its status for a screen reader ("Copied") are no part of the block's text (shownText.ts's NOT_TEXT). */}
        <span class={CODE_COPY} data-not-text="">
          <CopyButton size="small" text={props.code.source ?? props.code.value} copy={copy} copyLabel={mdt("code.copy")} copiedLabel={mdt("code.copied")} />
        </span>
      </Show>
    </div>
  );
}

function MdListItem(props: { item: MdItem; draw: MdDraw }) {
  return (
    <Show when={props.item.checked !== null} fallback={<li><MdBlocks blocks={props.item.blocks} draw={props.draw} /></li>}>
      <li class={props.draw.look.task} data-checked={props.item.checked ? "true" : "false"}>
        <span role="img" aria-label={mdt(props.item.checked ? "task.done" : "task.open")}>
          <Glyph name={props.item.checked ? "square-check" : "square"} />
        </span>
        <div><MdBlocks blocks={props.item.blocks} draw={props.draw} /></div>
      </li>
    </Show>
  );
}

function MdTable(props: { table: Extract<MdBlock, { t: "table" }>; draw: MdDraw }) {
  const look = () => props.draw.look;
  // Each column's least width, from its longest cell: set on the first row's cells, which size the column.
  const widths = createMemo(() => columnMinWidths(props.table.head, props.table.rows));
  const least = (column: number, sizes: boolean): JSX.CSSProperties | undefined => {
    const ch = sizes ? widths()[column] ?? 0 : 0;
    return ch === 0 ? undefined : { "min-inline-size": `${String(ch)}ch` };
  };
  const headed = () => props.table.head.length > 0;
  const [more, setMore] = createSignal<ScrollEdges>({ start: false, end: false });
  let wrap: HTMLDivElement | undefined;
  let table: HTMLTableElement | undefined;
  onMount(() => { if (wrap) onCleanup(watchScrollEdges(wrap, table ?? null, setMore)); });
  return (
    <div class={MD_TABLE_BOX} data-more-start={more().start ? "" : undefined} data-more-end={more().end ? "" : undefined}>
      {/* Scrolls sideways when wider than the text; focusable, and a named region, for the keyboard. */}
      <div class={look().tableWrap} role="region" aria-label={mdt("table")} {...SCROLL_FOCUS} ref={wrap}>
        <table class={look().table} ref={table}>
          {/* A document's `<table>` may have no header row. */}
          <Show when={headed()}>
            <thead>
              <tr>
                <Index each={props.table.head}>
                  {(cell, i) => <th scope="col" class={cx(look().th, alignOf(props.table.align[i]))} style={least(i, true)}><MdInlines nodes={cell()} draw={props.draw} /></th>}
                </Index>
              </tr>
            </thead>
          </Show>
          <tbody>
            <For each={props.table.rows}>
              {(row, r) => (
                <tr>
                  <Index each={row}>
                    {(cell, i) => <td class={cx(look().td, alignOf(props.table.align[i]))} style={least(i, !headed() && r() === 0)}><MdInlines nodes={cell()} draw={props.draw} /></td>}
                  </Index>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </div>
      {/* Over the cells, so no cell's background hides them; drawn only, no part of the text. */}
      <span class={MD_TABLE_SHADE.start} aria-hidden="true" data-not-text="" />
      <span class={MD_TABLE_SHADE.end} aria-hidden="true" data-not-text="" />
    </div>
  );
}

type Wiki = Extract<MdInline, { t: "wiki" }>;
const isWiki = (n: MdInline): n is Wiki => n.t === "wiki";

export function MdInlines(props: { nodes: MdInline[]; draw: MdDraw }) {
  const look = () => props.draw.look;
  const wiki = (w: Wiki) => props.draw.wiki?.(w.href, w.label) ?? wikiSource(w.href, w.label);
  return (
    // A chip keeps the punctuation written against it on its line (state/chipGlue.ts); nodes without a chip are drawn as they are.
    <For each={glueChips(props.nodes, isWiki)}>
      {(n) => (
        <Switch>
          <Match when={n.t === "text" && n}>{(t) => t().value}</Match>
          <Match when={n.t === "code" && n}>{(c) => <code class={look().code}>{c().value}</code>}</Match>
          <Match when={n.t === "strong" && n}>{(s) => <strong><MdInlines nodes={s().children} draw={props.draw} /></strong>}</Match>
          <Match when={n.t === "em" && n}>{(s) => <em><MdInlines nodes={s().children} draw={props.draw} /></em>}</Match>
          <Match when={n.t === "del" && n}>{(s) => <del><MdInlines nodes={s().children} draw={props.draw} /></del>}</Match>
          <Match when={n.t === "sub" && n}>{(s) => <sub><MdInlines nodes={s().children} draw={props.draw} /></sub>}</Match>
          <Match when={n.t === "sup" && n}>{(s) => <sup><MdInlines nodes={s().children} draw={props.draw} /></sup>}</Match>
          <Match when={n.t === "kbd" && n}>{(s) => <kbd class={MD_KBD}><MdInlines nodes={s().children} draw={props.draw} /></kbd>}</Match>
          <Match when={n.t === "link" && n.kind === "external" && n}>
            {(a) => (
              <a
                class={look().link}
                href={a().href}
                title={externalTitle(a().href, a().title)}
                target="_blank"
                rel="noopener noreferrer"
                onClick={(e) => { onExternalClick(e, a().href, { http: props.draw.httpLinks === true }); }}
                onAuxClick={(e) => { onExternalClick(e, a().href, { http: props.draw.httpLinks === true }); }}
              >
                <MdInlines nodes={a().children} draw={props.draw} />
                <span class="sr-only">{" "}{lib("link.outside")}</span>
              </a>
            )}
          </Match>
          <Match when={n.t === "link" && n.kind === "local" && n}>
            {(a) => (
              <a
                class={look().link}
                href={a().href}
                title={a().title ?? a().href}
                data-local-link=""
                onClick={(e) => {
                  e.preventDefault();
                  props.draw.local(a().href);
                }}
                // A middle click would open the shell's own address at that path: nothing happens.
                onAuxClick={(e) => { e.preventDefault(); }}
              >
                <MdInlines nodes={a().children} draw={props.draw} />
              </a>
            )}
          </Match>
          <Match when={n.t === "image" && n}>{(i) => props.draw.image(i().path, i().alt)}</Match>
          <Match when={n.t === "fileImage" && n}>
            {(i) => props.draw.fileImage?.(i().path, i().alt, { width: i().width, height: i().height }) ?? <MdPicture class={look().picture} alt={i().alt} />}
          </Match>
          <Match when={n.t === "webImage" && props.draw.webImages === true && isBrowserMode() && n}>
            {(i) => <MdWebImageLink class={look().link} src={i().src} alt={i().alt} />}
          </Match>
          <Match when={n.t === "webImage" && props.draw.webImages === true && n}>
            {(i) => <MdWebImage class={look().picture} src={i().src} host={i().host} alt={i().alt} width={i().width} height={i().height} />}
          </Match>
          <Match when={(n.t === "picture" || n.t === "webImage") && n}>
            {(i) => <MdPicture class={look().picture} alt={i().alt} />}
          </Match>
          <Match when={n.t === "wiki" && n}>{(w) => wiki(w())}</Match>
          <Match when={n.t === "glued" && n}>{(g) => <GluedChip glued={g()}>{(w) => wiki(w)}</GluedChip>}</Match>
          <Match when={n.t === "break"}><br /></Match>
        </Switch>
      )}
    </For>
  );
}
