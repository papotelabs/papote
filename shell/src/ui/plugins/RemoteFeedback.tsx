// The bridge of the feedback family: `ui-callout`, `ui-confirm`, `ui-form-dialog` and
// `ui-disclosure` read their node's props into the library's drawing (ui/lib/feedback). The
// shell shows a toggle at once (the prop is written in the tree, then the event is sent); the view
// owns a dialog's `open` and a callout's presence.

import { textOf, toneOf } from "../../plugins/components";
import { Callout as LibCallout, Confirm as LibConfirm, Disclosure as LibDisclosure, FormDialog as LibFormDialog } from "../lib/feedback/Feedback";
import { closeOverlay, flag, keepOf, type Part } from "./remoteCtx";
import { RemoteChildren } from "./RemoteNodes";

export const Callout: Part = (props) => (
  <div data-node={props.node.id} class="contents">
    <LibCallout
      tone={toneOf(props.node.props.tone)}
      title={textOf(props.node.props.title) || undefined}
      icon={textOf(props.node.props.icon) || undefined}
      onDismiss={flag(props.node.props.dismissible) ? () => { props.ctx.rt.event(props.node.id, "dismiss"); } : undefined}
      details={textOf(props.node.props.details) || undefined}
      detailsOpen={flag(props.node.props.detailsOpen)}
      keep={keepOf(props.node)}
      dismissLabel={textOf(props.node.props.dismissLabel) || undefined}
      detailsLabel={textOf(props.node.props.detailsLabel) || undefined}
      hideDetailsLabel={textOf(props.node.props.hideDetailsLabel) || undefined}
      onToggleDetails={(open) => {
        props.ctx.rt.tree.local(props.node.id, "detailsOpen", open);
        props.ctx.rt.event(props.node.id, "toggle", { open });
      }}
    >
      <RemoteChildren ids={props.node.children} ctx={props.ctx} />
    </LibCallout>
  </div>
);

export const Confirm: Part = (props) => (
  <LibConfirm
    open={flag(props.node.props.open)}
    title={textOf(props.node.props.title) || "Confirm"}
    text={textOf(props.node.props.text) || undefined}
    confirmLabel={textOf(props.node.props.confirmLabel) || undefined}
    cancelLabel={textOf(props.node.props.cancelLabel) || undefined}
    tone={toneOf(props.node.props.tone)}
    busy={flag(props.node.props.busy)}
    data-node={props.node.id}
    onConfirm={() => { props.ctx.rt.event(props.node.id, "confirm"); }}
    onClose={(reason) => { closeOverlay(props.ctx, props.node.id, reason); }}
  >
    <RemoteChildren ids={props.node.children} ctx={props.ctx} />
  </LibConfirm>
);

export const FormDialog: Part = (props) => (
  <LibFormDialog
    open={flag(props.node.props.open)}
    title={textOf(props.node.props.title) || "Form"}
    size={textOf(props.node.props.size) === "small" ? "small" : "regular"}
    error={textOf(props.node.props.error) || undefined}
    cause={textOf(props.node.props.cause) || undefined}
    submitLabel={textOf(props.node.props.submitLabel) || undefined}
    cancelLabel={textOf(props.node.props.cancelLabel) || undefined}
    tone={toneOf(props.node.props.tone)}
    busy={flag(props.node.props.busy)}
    submitDisabled={flag(props.node.props.submitDisabled)}
    data-node={props.node.id}
    onSubmit={() => { props.ctx.rt.event(props.node.id, "submit"); }}
    onClose={(reason) => { closeOverlay(props.ctx, props.node.id, reason); }}
  >
    <RemoteChildren ids={props.node.children} ctx={props.ctx} />
  </LibFormDialog>
);

export const Disclosure: Part = (props) => (
  <div data-node={props.node.id} class="contents">
    <LibDisclosure
      label={textOf(props.node.props.label)}
      open={flag(props.node.props.open)}
      icon={textOf(props.node.props.icon) || undefined}
      detail={textOf(props.node.props.detail) || undefined}
      keep={keepOf(props.node)}
      onToggle={(open) => {
        props.ctx.rt.tree.local(props.node.id, "open", open);
        props.ctx.rt.event(props.node.id, "toggle", { open });
      }}
    >
      <RemoteChildren ids={props.node.children} ctx={props.ctx} />
    </LibDisclosure>
  </div>
);
