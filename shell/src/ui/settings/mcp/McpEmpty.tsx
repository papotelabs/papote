// No MCP server yet (mockup mcp-links/servers-empty.html): what one is for, Add server, a few
// example addresses, and that an agent can propose one in a conversation.

import { For } from "solid-js";
import { followLink } from "../../../state/router";
import { ButtonLink, Glyph } from "../../lib";
import { RichText } from "../WithPart";
import { EMPTY, EMPTY_RING, EXAMPLE, EXAMPLES } from "./look";
import { mcx } from "./mcpStrings";

/** Addresses of public MCP servers, shown as examples (not links: nothing is contacted). */
const EXAMPLE_ADDRESSES = ["mcp.linear.app/mcp", "mcp.sentry.dev/mcp", "mcp.stripe.com"] as const;

export function McpEmpty(props: { addHref: string }) {
  return (
    <section class={EMPTY} aria-labelledby="mcp-empty-h" data-mcp-empty="">
      <span class={EMPTY_RING}><Glyph name="plug" /></span>
      <h2 id="mcp-empty-h">{mcx("empty.title")}</h2>
      <p>{mcx("empty.lead")}</p>
      <ButtonLink tone="primary" href={props.addHref} data-action="mcp-add" onPress={(e) => { followLink(e, props.addHref); }}>
        <Glyph name="plus" /> {mcx("page.add")}
      </ButtonLink>
      <ul class={`m-0 list-none p-0 ${EXAMPLES}`} aria-label={mcx("empty.examples")}>
        <For each={EXAMPLE_ADDRESSES}>{(a) => <li class={EXAMPLE}>{a}</li>}</For>
      </ul>
      <p class="text-xs">
        <RichText text={mcx("empty.agent")} parts={{ test: () => <b>{mcx("empty.test")}</b>, link: () => <b>{mcx("empty.link")}</b> }} />
      </p>
    </section>
  );
}
