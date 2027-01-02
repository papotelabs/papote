// A text block of an agent's reply, drawn as Markdown from the safe tree of state/markdown.ts
// (messageMarkdown), never from HTML. `https:` links open as web links (state/external.ts); a plugin's links
// (`[[file:src/main.rs]]`, `[words](file:src/main.rs)`) are link chips, which the message asks for
// in one go (MessageView.tsx); fenced blocks of a language a plugin draws (`shell.fence`) are drawn once settled.
// Once settled too, an image that is a file of the workspace is loaded (its path read from the
// workspace's root), and an `https:` image on a click of its placeholder; any other never.
// While it streams (`streaming`), the text is parsed again at most every PARSE_MS, not on every
// append, diagrams stay code, and the caret follows its last block (tailwind.css, data-md-streaming).
// The wrapper carries `data-message-text`, so the message's Copy text reads it as shown, less the
// code blocks' copy buttons (ui/lib/shownText.ts).

import { Show, createEffect, createMemo, createSignal, onCleanup, untrack } from "solid-js";
import { createParsedMarkdown } from "../../state/parsedMarkdown";
import { secretStatus } from "../../state/secretConversation";
import { wikiLinkOf } from "../../state/wikiLinks";
import { LinkChip } from "../links/LinkChip";
import { useFenceDiagrams } from "../lib/diagrams/fenceDiagrams";
import { MdFileImage } from "../lib/MarkdownFileImage";
import { MarkdownPlain } from "../lib/MarkdownPlain";
import { MdBlocks, copyShownCode, type MdDraw } from "../lib/MarkdownTree";
import { keptPlaces } from "../lib/markdownKept";
import { KeptScopeContext, type KeptElementScope } from "../lib/useKept";
import { MSG_MD, MSG_MD_LOOK } from "./look";

/** How often a streaming text is parsed again, at most. */
const PARSE_MS = 80;

/** A wiki link that cannot be drawn as a chip: its source, as written. */
function wikiLinkText(href: string, label: string | null): string {
  return label === null ? `[[${href}]]` : `[[${href}|${label}]]`;
}

const STREAMING: MdDraw = {
  look: MSG_MD_LOOK,
  // No code copy button: drawn again many times a second, a press would miss it. A settled text has it.
  // A store page's image: messageMarkdown makes none. While the text streams it is drawn again
  // many times a second: every image is a placeholder until it settles.
  image: () => null,
  // messageMarkdown keeps no local link.
  local: () => undefined,
  wiki: (href, label) => (
    <Show when={wikiLinkOf(href, null)} fallback={wikiLinkText(href, label)}>
      {(link) => <LinkChip link={link()} label={label} />}
    </Show>
  ),
};
/**
 * Where a message's parts keep what the person did to them: `conversation`'s kept scope, only while
 * it is known not secret (its status unknown counts as secret, as the storage rule says); else null,
 * and nothing is kept.
 */
export function messageKeptScope(conversation: string | undefined): KeptElementScope | null {
  return conversation !== undefined && secretStatus(conversation) === false ? { scope: "conversation", id: conversation } : null;
}

/**
 * `conversation` and `keep` (`msg:<message>.<block>`): where the settled text keeps its folds and
 * its diagrams' zoom, in the conversation's kept scope (a secret conversation keeps nothing, a
 * deleted one is pruned). Either missing: nothing is kept.
 */
export function MessageMarkdown(props: { text: string; streaming?: boolean; conversation?: string; keep?: string }) {
  // Once settled, fenced blocks are drawn: by the workspace's plugins (`shell.fence`) or the shell.
  const diagrams = useFenceDiagrams();
  const settled: MdDraw = {
    ...STREAMING,
    // An agent's reply, which the person reads and could select: the shell's own write, no grant.
    copyCode: copyShownCode,
    // A file of the workspace, its path read from the workspace's root (a reply has no folder).
    fileImage: (path, alt) => <MdFileImage class={MSG_MD_LOOK.picture} path={path} alt={alt} />,
    webImages: true,
    get diagram() {
      return diagrams();
    },
    kept: (block) => {
      const at = places().get(block);
      const keep = props.keep;
      return at === undefined || keep === undefined || scope() === null ? undefined : { keep, at };
    },
  };
  // Chosen here, in the message's owner: a link's click reads `draw`, and `streaming` may be a
  // condition its writer's getter makes a memo for at each read (MessageView's `last`), which in a
  // click handler has no owner (Solid: "computations created outside a `createRoot`").
  const draw = createMemo(() => (props.streaming === true ? STREAMING : settled));
  // The text parsed: the latest when settled, else the latest at most PARSE_MS old.
  const [shown, setShown] = createSignal(untrack(() => props.text));
  let timer: ReturnType<typeof setTimeout> | undefined;
  createEffect(() => {
    const text = props.text;
    if (props.streaming !== true) {
      clearTimeout(timer);
      timer = undefined;
      setShown(text);
    } else {
      timer ??= setTimeout(() => { timer = undefined; setShown(props.text); }, PARSE_MS);
    }
  });
  onCleanup(() => { clearTimeout(timer); });
  // Parsed on the page when small, else in a worker (state/parsedMarkdown.ts).
  // A stream's partial texts stay out of the cache of parsed texts.
  const parsed = createParsedMarkdown(() => ({ kind: "message", text: shown() }), undefined, { cache: () => props.streaming !== true });
  const places = createMemo(() => keptPlaces(parsed().blocks));
  const scope = () => messageKeptScope(props.conversation);
  return (
    <div
      class={MSG_MD}
      data-message-text=""
      data-select-scope=""
      data-md-streaming={props.streaming === true ? "" : undefined}
      aria-busy={parsed().ready ? undefined : "true"}
    >
      <Show when={parsed().plain} fallback={
        <KeptScopeContext.Provider value={scope}>
          <MdBlocks blocks={parsed().blocks} draw={draw()} />
        </KeptScopeContext.Provider>
      }>
        {(plain) => <MarkdownPlain reason={plain().reason} text={plain().text} />}
      </Show>
    </div>
  );
}
