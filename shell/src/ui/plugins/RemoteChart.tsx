// The bridge of the chart family: `ui-chart` and `ui-legend` read their node's props into the
// library's drawing (ui/lib/charts). Neither sends anything: a chart's tooltip is the shell's own.

import { createMemo } from "solid-js";
import { Chart as LibChart } from "../lib/charts/Chart";
import { chartOf, legendEntriesOf } from "../lib/charts/chartModel";
import { Legend as LibLegend } from "../lib/charts/Legend";
import { textOf } from "../../plugins/components";
import type { Part } from "./remoteCtx";

export const Chart: Part = (props) => {
  const model = createMemo(() => chartOf(props.node.props));
  return <div data-node={props.node.id}><LibChart model={model()} /></div>;
};

export const Legend: Part = (props) => (
  <div data-node={props.node.id}>
    <LibLegend label={textOf(props.node.props.label)} items={legendEntriesOf(props.node.props.items)} vertical={props.node.props.vertical === true} />
  </div>
);
