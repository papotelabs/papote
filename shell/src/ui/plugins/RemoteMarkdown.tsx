// `ui-markdown` of a view: the library's Markdown (ui/lib/Markdown.tsx) with the node's `text` and
// `path`. A local link the shell does not follow itself (a relative path, an anchor of no heading
// here) is sent to the view as `link`, if it listens; the view decides what it opens. Where it is
// scrolled to goes as `scroll` to a view that listens, and its `scrollTo` prop goes back there.
// With `wikiLinks`, `[[target]]` links and Markdown links to a plugin's scheme (`[words](file:x)`)
// are chips resolved through `shell.link`, a target with no scheme through the first scheme the
// view's plugin owns; one followed is reported as `link { href }`, after the shell opened it.
// With `httpLinks`, `http:` links open outside Papote as `https:` ones do (never images).
// The text is the plugin's, so a code block's copy button is a write of the plugin's, as a
// `ui-code-block`'s (RemoteCopy.tsx): drawn only while its grant holds `clipboard.write`, and
// written through that grant.

import type { MarkdownLinkPayload, MarkdownScroll } from "@papote/plugin";
import { MAX_PATH_PROP } from "../../plugins/components";
import { pluginScheme } from "../../state/wikiLinks";
import { useLinkScope } from "../links/LinkChip";
import { Markdown } from "../lib/Markdown";
import { markdownScrollToOf } from "../lib/markdownScroll";
import { useGrantCodeCopy } from "./RemoteCopy";
import { bind, keepOf, type Part } from "./remoteCtx";

/** A `path` prop as text within the file selectors' cap; none otherwise. */
function documentPath(value: unknown): string | undefined {
  return typeof value === "string" && value !== "" && value.length <= MAX_PATH_PROP ? value : undefined;
}

export const RemoteMarkdown: Part = (props) => {
  const scope = useLinkScope();
  const sendLink = (payload: MarkdownLinkPayload) => { props.ctx.rt.event(props.node.id, "link", payload); };
  // Read where the button is drawn: none while the grant lacks `clipboard.write`; its press checks the grant again.
  const copyCode = useGrantCodeCopy(() => props.ctx);
  return (
    <Markdown
      ref={(el) => { bind(el, props.node.id, props.ctx); }}
      data-node={props.node.id}
      text={typeof props.node.props.text === "string" ? props.node.props.text : ""}
      path={documentPath(props.node.props.path)}
      headingOffset={props.ctx.headingOffset}
      wikiLinks={props.node.props.wikiLinks === true}
      httpLinks={props.node.props.httpLinks === true}
      linkScheme={pluginScheme(scope.plugins(), props.ctx.plugin)}
      scrollTo={markdownScrollToOf(props.node.props.scrollTo)}
      keep={keepOf(props.node)}
      onPlace={props.ctx.rt.tree.listens(props.node.id, "scroll")
        ? (place) => {
            const payload: MarkdownScroll = place;
            props.ctx.rt.event(props.node.id, "scroll", payload);
          }
        : undefined}
      onLink={(link) => { sendLink(link); }}
      onWikiLink={(href) => { sendLink({ href }); }}
      copyCode={copyCode()}
    />
  );
};
