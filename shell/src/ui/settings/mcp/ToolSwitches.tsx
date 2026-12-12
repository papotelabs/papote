// The tools a Test found, each with a switch (mockup mcp-links/add.html, `.mc-tools`): the name
// Papote offers, the server's own name when different, its title and first line of description
// marked "from the server", what the server says of it, and the switch. Shared with the
// `link-mcp` card, which ticks the same way.

import type { LinkTool } from "@bindings/LinkTool";
import { For, Show } from "solid-js";
import { firstLine } from "../../../state/mcpLinkRules";
import { SwitchControl } from "../../lib";
import { NMAIN, NMETA } from "../../look";
import { FROM_SERVER, TOOL, TOOL_HEAD, TOOL_NAME, TOOLS } from "./look";
import { HintChips } from "./McpParts";
import { mcx } from "./mcpStrings";

/** What the server says a tool is: its own name when it differs, its title and first line. */
export function ToolSays(props: { tool: LinkTool }) {
  return (
    <span class={NMETA}>
      <Show when={props.tool.serverName !== props.tool.name}>
        {mcx("tool.serverName", { name: props.tool.serverName })}{" · "}
      </Show>
      <span class={FROM_SERVER}>{mcx("tool.from")}</span>{" "}
      <Show when={props.tool.title}>{(t) => <><b>{t()}</b>{" · "}</>}</Show>
      {firstLine(props.tool.description)}
    </span>
  );
}

export function ToolSwitches(props: {
  /** The link's id: the tools are offered as `<link>.<tool>`. */
  link: string;
  tools: readonly LinkTool[];
  ticked: (name: string) => boolean;
  onTick: (name: string, on: boolean) => void;
  disabled?: boolean;
  label: string;
}) {
  return (
    <ul class={TOOLS} aria-label={props.label} data-mcp-tools="">
      <For each={props.tools}>
        {(tool) => {
          const offered = () => `${props.link}.${tool.name}`;
          return (
            <li class={TOOL} data-tool={tool.name}>
              <div class={NMAIN}>
                <div class={TOOL_HEAD}>
                  <span class={TOOL_NAME}>{offered()}</span>
                  <HintChips hints={tool.hints} />
                </div>
                <ToolSays tool={tool} />
              </div>
              <SwitchControl
                checked={props.ticked(tool.name)}
                label={mcx("tool.on", { tool: offered() })}
                labelHidden
                disabled={props.disabled ?? false}
                data-action="mcp-tool-tick"
                onChange={(on) => { props.onTick(tool.name, on); }}
              />
            </li>
          );
        }}
      </For>
    </ul>
  );
}
