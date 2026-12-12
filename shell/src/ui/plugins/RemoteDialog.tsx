// The bridge for `ui-dialog` and `ui-tooltip` (drawn by ui/lib/Dialog.tsx). The view owns a
// dialog's `open`; Escape, a press on the backdrop and the close button close it at once and
// tell the view `close { reason }`.

import { textOf } from "../../plugins/components";
import { Dialog as LibDialog, Tooltip as LibTooltip } from "../lib/Dialog";
import { closeOverlay, flag, type Part } from "./remoteCtx";
import { RemoteChildren } from "./RemoteNodes";

export const Dialog: Part = (props) => (
  <LibDialog
    open={flag(props.node.props.open)}
    title={textOf(props.node.props.title) || "Dialog"}
    size={textOf(props.node.props.size) === "small" ? "small" : "regular"}
    data-node={props.node.id}
    onClose={(reason) => { closeOverlay(props.ctx, props.node.id, reason); }}
  >
    <RemoteChildren ids={props.node.children} ctx={props.ctx} />
  </LibDialog>
);

export const Tooltip: Part = (props) => (
  <LibTooltip target={props.ctx.el(textOf(props.node.props.for))} text={textOf(props.node.props.text)} data-node={props.node.id} />
);
