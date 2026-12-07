// The bridge for `ui-copy-button` and `ui-code-block` (drawn by ui/lib/copy/Copy.tsx; wiki: UI lib
// gaps › Copy). A view has no clipboard: it sets `text`, and the person's press has the shell write
// it, only when the plugin's grant, as the core serves it (`PluginView.host`), holds
// `clipboard.write`. The view hears `copied` or `error`; no text comes back.

import type { PluginView } from "@bindings/PluginView";
import { usePlugins } from "../../state/plugins";
import { textOf, toneOf } from "../../plugins/components";
import { CodeBlock as LibCodeBlock, CopyButton as LibCopyButton } from "../lib/copy/Copy";
import { copyTextOf, copyWithGrant, type CopyFailure } from "../lib/copy/copyModel";
import { sizeOf } from "./RemoteControls";
import { bind, flag, type Part } from "./remoteCtx";

/** The plugin's view in its workspace's snapshot, own keys only. */
function pluginOf(plugins: Record<string, PluginView | null> | undefined, id: string): PluginView | undefined {
  return plugins !== undefined && Object.hasOwn(plugins, id) ? (plugins[id] ?? undefined) : undefined;
}

type PartProps = Parameters<Part>[0];

/** The write a node's press makes, and the events it sends. */
function copying(props: PartProps) {
  const plugins = usePlugins(() => props.ctx.workspace);
  const host = () => pluginOf(plugins().data?.plugins, props.ctx.plugin)?.host;
  return {
    copy: (text: string) => copyWithGrant(host(), text, typeof navigator === "undefined" ? undefined : navigator.clipboard),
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
      copyLabel={textOf(props.node.props.copyLabel) || undefined}
      copiedLabel={textOf(props.node.props.copiedLabel) || undefined}
      {...own}
    />
  );
};
