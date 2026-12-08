// The list of Settings › MCP servers (mockup mcp-links/servers.html, "Servers"): one row per link,
// how many need the person, which workspace the switches act on, and the note on sizes and tokens.

import type { McpLinkView } from "@bindings/McpLinkView";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { For } from "solid-js";
import { needsYou } from "../../../state/mcpLinkRules";
import { Glyph } from "../../lib";
import { CARD, NOTE_LINE } from "../look";
import { RichText } from "../WithPart";
import { HEAD_ROW, LIST } from "./look";
import { McpRow } from "./McpRow";
import { mcx, mcxCount } from "./mcpStrings";

export function McpList(props: { links: readonly McpLinkView[]; snapshot: WorkspaceSnapshot }) {
  const workspace = () => props.snapshot.workspace;
  const needs = () => props.links.filter(needsYou).length;
  const countLine = () => {
    const values = { workspace: workspace().name, needs: needs() };
    return needs() > 0 ? mcxCount("list.countNeeds", props.links.length, values) : mcxCount("list.count", props.links.length, values);
  };
  return (
    <section class={CARD} aria-labelledby="mcp-list-h" data-mcp-list="">
      <div class={HEAD_ROW}>
        <h2 id="mcp-list-h">{mcx("list.title")}</h2>
        <span class="me-auto text-xs text-muted">{countLine()}</span>
      </div>
      <ul class={LIST} aria-labelledby="mcp-list-h">
        <For each={props.links}>
          {(link) => <McpRow link={link} workspace={workspace().slug} workspaceName={workspace().name} />}
        </For>
      </ul>
      <p class={NOTE_LINE}>
        <Glyph name="shield" />
        <span><RichText text={mcx("list.note")} parts={{ medium: () => <b>{mcx("list.medium")}</b> }} /></span>
      </p>
    </section>
  );
}
