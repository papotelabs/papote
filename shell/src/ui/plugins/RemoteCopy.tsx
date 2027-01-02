// The bridge for `ui-copy-button` and `ui-code-block` (drawn by ui/lib/copy/Copy.tsx; wiki: UI lib
// gaps › Copy). A view has no clipboard: it sets `text`, and the person's press has the shell write
// it, only when the plugin's grant, as the core serves it (`PluginView.host`), holds
// `clipboard.write`. The view hears `copied` or `error`; no text comes back.

import { usePlugins } from "../../state/plugins";
import { textOf, toneOf } from "../../plugins/components";
import { CodeBlock as LibCodeBlock, CopyButton as LibCopyButton } from "../lib/copy/Copy";
import { copyTextOf, copyWithGrant, mayCopy, type CopyFailure } from "../lib/copy/copyModel";
import type { CodeCopy } from "../lib/MarkdownTree";
import { sizeOf } from "./RemoteControls";
import { bind, flag, keepOf, type Ctx, type Part } from "./remoteCtx";
import { pluginOf } from "./viewHelpers";

type PartProps = Parameters<Part>[0];

/** Whose text it is: a plugin, in a workspace (none: no plugin is added there, so no grant holds). */
export interface GrantOwner {
  workspace: string | null;
  plugin: string;
}

/**
 * The clipboard as a plugin may use it: `granted`, whether its grant holds `clipboard.write`
 * now (reactive), and `copy`, the write of a press, which checks the grant again.
 * `owner`: the view's context, or the plugin whose text the shell draws; read when asked.
 */
export function useGrantCopy(owner: () => Pick<Ctx, "workspace" | "plugin"> | GrantOwner): { granted: () => boolean; copy: CodeCopy } {
  const plugins = usePlugins(() => owner().workspace);
  const host = () => pluginOf(plugins().data?.plugins, owner().plugin)?.host;
  return {
    granted: () => mayCopy(host()),
    copy: (text) => copyWithGrant(host(), text, typeof navigator === "undefined" ? undefined : navigator.clipboard),
  };
}

/**
 * A Markdown code block's copy (MdDraw.copyCode) for a text a plugin wrote: its write through the
 * plugin's grant while that grant holds `clipboard.write`, else none, so no button is drawn (a
 * plugin not added in `owner`'s workspace has no grant there). Read it in a tracking scope.
 */
export function useGrantCodeCopy(owner: () => GrantOwner): () => CodeCopy | undefined {
  const clipboard = useGrantCopy(owner);
  return () => (clipboard.granted() ? clipboard.copy : undefined);
}

/** The write a node's press makes, and the events it sends. */
function copying(props: PartProps) {
  return {
    copy: useGrantCopy(() => props.ctx).copy,
    onCopied: () => { props.ctx.rt.event(props.node.id, "copied"); },
    onError: (failure: CopyFailure) => { props.ctx.rt.event(props.node.id, "error", { code: failure.code, message: failure.message }); },
  };
}

export const CopyButton: Part = (props) => {
  const own = copying(props);
  return (
    <LibCopyButton
      ref={(el) => { bind(el, props.node.id, props.ctx); }}
      data-node={props.node.id}
      text={copyTextOf(props.node.props.text)}
      label={textOf(props.node.props.label) || undefined}
      copyLabel={textOf(props.node.props.copyLabel) || undefined}
      copiedLabel={textOf(props.node.props.copiedLabel) || undefined}
      size={sizeOf(props.node.props.size)}
      tone={toneOf(props.node.props.tone)}
      disabled={flag(props.node.props.disabled)}
      {...own}
    />
  );
};

export const CodeBlock: Part = (props) => {
  const own = copying(props);
  return (
    <LibCodeBlock
      ref={(el) => { bind(el, props.node.id, props.ctx); }}
      data-node={props.node.id}
      text={copyTextOf(props.node.props.text)}
      language={textOf(props.node.props.language) || undefined}
      label={textOf(props.node.props.label) || undefined}
      wrap={flag(props.node.props.wrap)}
      keep={keepOf(props.node)}
      copyLabel={textOf(props.node.props.copyLabel) || undefined}
      copiedLabel={textOf(props.node.props.copiedLabel) || undefined}
      {...own}
    />
  );
};
