// The bridge for `ui-path-field` and `ui-file-dialog` (drawn by ui/lib/PathField.tsx and
// FileDialog.tsx; wiki: File selector). The listing never crosses to the worker: the shell lists
// and checks paths itself, through the plugin's own browser, whose workspace and plugin come from
// the view's context (`Ctx`), never from a prop, so a view cannot ask for another plugin's folders
// or the whole machine. Only the chosen path goes back, as `change { path }`.

import { createMemo } from "solid-js";
import { extensionsOf, pathModeOf, pathPropOf, textOf } from "../../plugins/components";
import { pluginBrowser } from "../../state/fs";
import { FileDialog as LibFileDialog } from "../lib/FileDialog";
import { PathField as LibPathField } from "../lib/PathField";
import { ft } from "../lib/fileStrings";
import { closeOverlay, flag, keepOf, type Part } from "./remoteCtx";

export const PathField: Part = (props) => {
  const browser = createMemo(() => pluginBrowser(props.ctx.workspace, props.ctx.plugin));
  return (
    <LibPathField
      label={textOf(props.node.props.label) || ft("dialog.path")}
      mode={pathModeOf(props.node.props.mode)}
      browser={browser()}
      value={pathPropOf(props.node.props.value)}
      placeholder={textOf(props.node.props.placeholder) || undefined}
      disabled={flag(props.node.props.disabled)}
      extensions={extensionsOf(props.node.props.extensions)}
      writable={flag(props.node.props.writable)}
      start={pathPropOf(props.node.props.start) || undefined}
      keep={keepOf(props.node)}
      data-node={props.node.id}
      onChange={(pick) => {
        // Shown at once, as a text field's value; the view may set it back.
        props.ctx.rt.tree.local(props.node.id, "value", pick.path);
        props.ctx.rt.event(props.node.id, "change", { path: pick.path });
      }}
    />
  );
};

export const FileDialog: Part = (props) => {
  const browser = createMemo(() => pluginBrowser(props.ctx.workspace, props.ctx.plugin));
  return (
    <LibFileDialog
      open={flag(props.node.props.open)}
      title={textOf(props.node.props.title) || undefined}
      mode={pathModeOf(props.node.props.mode)}
      browser={browser()}
      value={pathPropOf(props.node.props.value) || undefined}
      start={pathPropOf(props.node.props.start) || undefined}
      extensions={extensionsOf(props.node.props.extensions)}
      writable={flag(props.node.props.writable)}
      confirm={textOf(props.node.props.confirm) || undefined}
      keep={keepOf(props.node)}
      data-node={props.node.id}
      onChoose={(path) => {
        // Closed at once, as Escape closes a dialog; the view hears the choice.
        props.ctx.rt.tree.local(props.node.id, "open", false);
        props.ctx.rt.event(props.node.id, "change", { path });
      }}
      onClose={(reason) => { closeOverlay(props.ctx, props.node.id, reason); }}
    />
  );
};
