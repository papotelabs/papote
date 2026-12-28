// `ui-log`: the widget loads on demand (CodeMirror is in its chunk), but its feed route is set as the
// node is built, so notices that come before the chunk loads are kept for the log store.

import { createRenderEffect, lazy } from "solid-js";
import { textOf } from "../../plugins/components";
import { FEED_NAME, routeLogFeed } from "../../log/feedBuffer";
import type { Part } from "./remoteCtx";

const RemoteLog = lazy(() => import("../../log/RemoteLog").then((m) => ({ default: m.RemoteLog })));

export const RemoteLogNode: Part = (props) => {
  createRenderEffect(() => {
    const name = textOf(props.node.props.feed);
    if (FEED_NAME.test(name)) routeLogFeed(props.ctx.workspace, props.ctx.plugin, name);
  });
  return <RemoteLog node={props.node} ctx={props.ctx} />;
};
