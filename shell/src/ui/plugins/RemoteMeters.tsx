// The bridge of the meters and status family: `ui-meter`, `ui-gauge`, `ui-status-dot`, `ui-status`
// and `ui-time` read their node's props into the library's drawing (ui/lib/meters). None sends
// anything; `ui-time` ticks here in the shell, so a view never redraws for a clock.

import { Show, createMemo } from "solid-js";
import { textOf, toneOf } from "../../plugins/components";
import { Gauge as LibGauge, Meter as LibMeter, Status as LibStatus, StatusDot as LibStatusDot, Time as LibTime } from "../lib/meters/Meters";
import { barOf, stateOf } from "../lib/meters/meterModel";
import { timeSpecOf } from "../lib/meters/timeModel";
import type { Part } from "./remoteCtx";
import { RemoteChildren } from "./RemoteNodes";

export const Meter: Part = (props) => {
  const bar = createMemo(() => barOf(props.node.props));
  return (
    <div data-node={props.node.id}>
      <LibMeter
        label={textOf(props.node.props.label)}
        bar={bar()}
        tone={toneOf(props.node.props.tone)}
        text={textOf(props.node.props.text) || undefined}
        size={props.node.props.size === "small" ? "small" : "regular"}
      />
    </div>
  );
};

export const Gauge: Part = (props) => {
  const bar = createMemo(() => barOf({ ...props.node.props, segments: undefined }));
  const size = () => (props.node.props.size === "small" || props.node.props.size === "large" ? props.node.props.size : "regular");
  return (
    <LibGauge
      label={textOf(props.node.props.label)}
      bar={bar()}
      tone={toneOf(props.node.props.tone)}
      text={textOf(props.node.props.text) || undefined}
      showLabel={props.node.props.showLabel === true}
      size={size()}
    />
  );
};

export const StatusDot: Part = (props) => (
  <LibStatusDot label={textOf(props.node.props.label)} state={stateOf(props.node.props.state)} tone={toneOf(props.node.props.tone)} />
);

/** A node whose `state` is no state of the vocabulary draws nothing: a neutral guess would be a wrong word. */
export const Status: Part = (props) => (
  <Show when={stateOf(props.node.props.state)}>
    {(state) => (
      <LibStatus state={state()} detail={textOf(props.node.props.detail) || undefined} icon={textOf(props.node.props.icon) || undefined}>
        <Show when={props.node.children.length > 0}><RemoteChildren ids={props.node.children} ctx={props.ctx} /></Show>
      </LibStatus>
    )}
  </Show>
);

/** A node whose `at` is no moment draws nothing. */
export const Time: Part = (props) => {
  const spec = createMemo(() => timeSpecOf(props.node.props));
  return <Show when={spec()}>{(s) => <LibTime spec={s()} />}</Show>;
};
