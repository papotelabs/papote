// The bridge of the scroll box, the table, the progress bar, the empty state and the avatar: each
// reads its node's props into the library's part (ui/lib/display.tsx). A table row draws one cell
// per column, from its children in order. The grid's bridge is RemoteGrid.tsx.

import { createMemo } from "solid-js";
import { MAX_SCROLL_CONTENT_WIDTH } from "@papote/plugin";
import { textOf, toneOf } from "../../plugins/components";
import { barOf } from "../lib/meters/meterModel";
import { Avatar as LibAvatar, Empty as LibEmpty, Panel as LibPanel, Progress as LibProgress, Scroll as LibScroll } from "../lib/display";
import { sizeOf } from "./RemoteControls";
import { FramedContext, flag, keepOf, type Part } from "./remoteCtx";
import { RemoteChildren } from "./RemoteNodes";

/** A labelled panel is the region of what it frames: a lent view in a `ui-slot` inside it adds no second one. */
export const Panel: Part = (props) => {
  const label = () => textOf(props.node.props.label) || undefined;
  const framed = () => label() !== undefined;
  return (
    <LibPanel label={label()} lent={flag(props.node.props.lent)} missing={flag(props.node.props.missing)} tone={toneOf(props.node.props.tone)} data-node={props.node.id}>
      <FramedContext.Provider value={framed}>
        <RemoteChildren ids={props.node.children} ctx={props.ctx} />
      </FramedContext.Provider>
    </LibPanel>
  );
};

/** A `ui-scroll`'s `contentWidth`: a positive finite number of px, at most MAX_SCROLL_CONTENT_WIDTH; anything else none. */
export function contentWidthOf(value: unknown): number | undefined {
  if (typeof value !== "number" || !Number.isFinite(value) || value <= 0) return undefined;
  return Math.min(Math.ceil(value), MAX_SCROLL_CONTENT_WIDTH);
}

export const Scroll: Part = (props) => (
  <LibScroll label={textOf(props.node.props.label)} contentWidth={contentWidthOf(props.node.props.contentWidth)} keep={keepOf(props.node)} data-node={props.node.id}>
    <RemoteChildren ids={props.node.children} ctx={props.ctx} />
  </LibScroll>
);

export { Table } from "./RemoteTable";

export const Progress: Part = (props) => {
  const bar = createMemo(() => barOf(props.node.props));
  return (
    <LibProgress
      label={textOf(props.node.props.label)}
      progress={bar().progress}
      segments={bar().segments}
      mark={bar().mark}
      valueText={textOf(props.node.props.valueText) || undefined}
      tone={toneOf(props.node.props.tone)}
      data-node={props.node.id}
    />
  );
};

export const Empty: Part = (props) => (
  <LibEmpty
    title={textOf(props.node.props.title)}
    text={textOf(props.node.props.text) || undefined}
    icon={textOf(props.node.props.icon) || undefined}
    level={Math.min(6, 2 + props.ctx.headingOffset) as 2 | 3 | 4 | 5 | 6}
    compact={flag(props.node.props.compact)}
    actions={props.node.children.length > 0 ? <RemoteChildren ids={props.node.children} ctx={props.ctx} /> : undefined}
  />
);

export const Avatar: Part = (props) => (
  <LibAvatar
    name={textOf(props.node.props.name)}
    label={textOf(props.node.props.label) || undefined}
    shape={props.node.props.shape === "square" ? "square" : "circle"}
    size={sizeOf(props.node.props.size)}
  />
);
