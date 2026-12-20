// The states of the topic `mcpLinks` every page of Settings › MCP servers draws first: loading,
// or the list's error with **Try again**; nothing once the list is in.

import type { McpLinksSnapshot } from "@bindings/McpLinksSnapshot";
import { Match, Switch, type Accessor } from "solid-js";
import type { TopicState } from "../../../api/topics";
import { InvestigateError } from "../../InvestigateButton";
import { Button } from "../../lib";
import { LOADING_LINE, NOTICE_BAD } from "../../look";
import { mcx } from "./mcpStrings";

/** What a page of the category reads: the topic, and Try again after it failed. */
export interface LinksTopic {
  state: Accessor<TopicState<McpLinksSnapshot>>;
  retry: () => void;
}

/** The loading line, or the list's error with Try again; nothing once the list is in. */
export function TopicStates(props: { topic: LinksTopic }) {
  const s = () => props.topic.state();
  return (
    <Switch>
      <Match when={s().status === "error" && s().data === undefined}>
        <div class={NOTICE_BAD} role="alert" data-view-error="mcp-links">
          {mcx("list.failed", { error: s().error ?? "" })}{" "}
          <Button data-action="mcp-retry" onPress={() => { props.topic.retry(); }}>{mcx("list.retry")}</Button>
          <InvestigateError surface="settings" area="MCP servers" message={mcx("list.failed", { error: s().error ?? "" })} />
        </div>
      </Match>
      <Match when={s().data === undefined}>
        <output class={LOADING_LINE}>{mcx("list.loading")}</output>
      </Match>
    </Switch>
  );
}
