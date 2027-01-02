// A plugin's Markdown (`about`, `releaseNotes`), from the safe tree of state/markdown.ts, drawn by
// the library's MarkdownTree: no HTML string is ever parsed. Links open as web links (the Browser tab or the system browser)
// (`target=_blank`, no opener, no referrer; in the desktop app through openExternal); images load
// through `plugin.asset`. A store page keeps no local link (renderableMarkdown drops them). The
// folds the person set are kept on this machine (ui/lib/markdownKept.ts).

import { Match, Show, Switch, createMemo } from "solid-js";
import { renderableMarkdown } from "../../state/markdown";
import { parsesInline } from "../../state/markdownJob";
import { createParsedMarkdown } from "../../state/parsedMarkdown";
import { ZoomableImg } from "../lib/diagrams/ZoomableImg";
import { MarkdownPlain } from "../lib/MarkdownPlain";
import { usePluginAsset } from "../../state/pluginDetails";
import { MdBlocks, type CodeCopy, type MdDraw, type MdLook } from "../lib/MarkdownTree";
import { MD_PICTURE, MD_TABLE, MD_TABLE_WRAP, MD_TASK, MD_TD, MD_TH } from "../lib/markdownLook";
import { keptPlaces } from "../lib/markdownKept";
import {
  MD_CODE,
  MD_H3,
  MD_H4,
  MD_HR,
  MD_IMG,
  MD_IMG_MISSING,
  MD_LIST,
  MD_P,
  MD_PRE,
  MD_PRE_CODE,
  MD_QUOTE,
  MD_ROOT,
  type MarkdownLook,
} from "./storeLook";

/** The classes of a store page's Markdown, where it shows; its headings are h3 and h4 only. */
function lookOf(where: MarkdownLook): MdLook {
  return {
    p: MD_P,
    heading: { 1: MD_H3, 2: MD_H3, 3: MD_H3, 4: MD_H4, 5: MD_H4, 6: MD_H4 },
    pre: MD_PRE,
    preCode: MD_PRE_CODE,
    quote: MD_QUOTE,
    list: MD_LIST[where],
    task: MD_TASK,
    code: MD_CODE,
    // The page's own link colour (base.css), as before.
    link: "",
    hr: MD_HR,
    tableWrap: MD_TABLE_WRAP,
    table: MD_TABLE,
    th: MD_TH,
    td: MD_TD,
    picture: MD_PICTURE,
  };
}

/**
 * `look`: where it shows (storeLook.ts's MD_ROOT); a store page's About when absent. `copyCode`:
 * the write of a code block's copy button, as MdDraw's; absent, no button. A plugin's text gives
 * its grant's (RemoteCopy.tsx's useGrantCodeCopy) or nothing, never the shell's own write.
 */
export function MarkdownView(props: { text: string; plugin: string; aboutImages?: readonly string[]; look?: MarkdownLook; copyCode?: CodeCopy }) {
  // Parsed on the page when small, else in a worker (state/parsedMarkdown.ts).
  const parsed = createParsedMarkdown(() => ({ kind: "store", text: props.text, aboutImages: props.aboutImages ?? [] }));
  const look = () => props.look ?? "about";
  // Each `<details>` the person folds or opens is kept on this machine, per plugin and place, by its place in the text.
  const places = createMemo(() => keptPlaces(parsed().blocks));
  const keep = () => `store.${look()}:${props.plugin}`;
  const draw = createMemo((): MdDraw => ({
    look: lookOf(look()),
    image: (path, alt) => <MdImage plugin={props.plugin} path={path} alt={alt} />,
    // renderableMarkdown keeps no local link.
    local: () => undefined,
    // Read where the button is drawn and at its press: a grant given or taken back shows at once.
    get copyCode() {
      return props.copyCode;
    },
    kept: (block) => {
      const at = places().get(block);
      return at === undefined ? undefined : { keep: keep(), at };
    },
  }));
  return (
    <div class={MD_ROOT[look()]} data-markdown={look()} aria-busy={parsed().ready ? undefined : "true"}>
      <Show when={parsed().plain} fallback={<MdBlocks blocks={parsed().blocks} draw={draw()} />}>
        {(plain) => <MarkdownPlain reason={plain().reason} text={plain().text} />}
      </Show>
    </div>
  );
}

function MdImage(props: { plugin: string; path: string; alt: string }) {
  const asset = usePluginAsset(() => props.plugin, () => props.path);
  return (
    <Switch fallback={<span class={MD_IMG_MISSING} role="img" aria-label={props.alt || "Image"}>{props.alt || "Image"}</span>}>
      <Match when={asset().status === "loading"}>
        <span class={MD_IMG_MISSING} aria-busy="true">{props.alt || "Image"}…</span>
      </Match>
      <Match when={(() => { const a = asset(); return a.status === "ready" ? a.url : null; })()}>
        {(src) => <ZoomableImg class={MD_IMG} src={src()} alt={props.alt} loading="lazy" />}
      </Match>
    </Switch>
  );
}

/**
 * Whether a Markdown text draws anything at all (a text of definitions only does not). Only a text
 * small enough to parse on the page is parsed here; a larger one draws something unless blank.
 */
export function hasMarkdown(text: string | null | undefined): boolean {
  if (typeof text !== "string") return false;
  return parsesInline(text) ? renderableMarkdown(text).length > 0 : text.trim() !== "";
}
