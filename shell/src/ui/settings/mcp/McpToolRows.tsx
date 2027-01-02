// A link's tools on its page (mockup mcp-links/detail.html, "Tools"; wiki: "Tools (the row
// opened)", "Cost line"): one row per tool with what the server says of it, its **Size** and its
// **On** switch; a tool not approved (added by the server, or whose description or schema changed)
// is marked, with **Review** opening its full description and schema read-only and **Approve this
// version**; **Approve all**; and the tokens the tools that are on add to each turn.

import type { LinkTool } from "@bindings/LinkTool";
import type { McpLinkView } from "@bindings/McpLinkView";
import type { Size } from "@bindings/Size";
import { For, Show, createSignal } from "solid-js";
import { InvestigateError } from "../../InvestigateButton";
import { messageOf } from "../../../state/client";
import { keptRead, keptStore } from "../../../state/kept";
import { costTokens, unapproved } from "../../../state/mcpLinkRules";
import { setLinkTool } from "../../../state/mcpLinks";
import { Button, Glyph, Segmented, SwitchControl } from "../../lib";
import { NMAIN } from "../../look";
import { CARD, NOTE_LINE } from "../look";
import { RichText } from "../WithPart";
import { HEAD_ROW, QUOTE, REVIEW, SCHEMA, TAG_NEW, TOOL, TOOL_CTL, TOOL_HEAD, TOOL_NAME, TOOLS } from "./look";
import { HintChips, mcpErrorText } from "./McpParts";
import { formatTime } from "./mcpTime";
import { mcx, mcxCount } from "./mcpStrings";
import { ToolSays } from "./ToolSwitches";

const SIZES: readonly Size[] = ["small", "medium", "large"];
const SIZE_WORD = { small: "size.small", medium: "size.medium", large: "size.large" } as const;

/** The schema as the review shows it: indented JSON, read only. */
export function schemaText(schema: unknown): string {
  return JSON.stringify(schema ?? null, null, 2);
}

/** The tools whose review is open, by `<link>/<tool>`. */
const reviewsOpen = keptStore("settings.mcp.review", false, keptRead.boolean, { scope: "window", max: 100 });

function ToolRow(props: { link: McpLinkView; tool: LinkTool; busy: boolean; run: (tool: string, change: { on?: boolean; size?: Size; approve?: boolean }) => void }) {
  const offered = () => `${props.link.id}.${props.tool.name}`;
  // A review left open stays open, on this machine, until closed.
  const reviewing = () => reviewsOpen.get(`${props.link.id}/${props.tool.name}`);
  const setReviewing = (v: boolean) => { reviewsOpen.set(`${props.link.id}/${props.tool.name}`, v); };
  return (
    <li class={TOOL} data-tool={props.tool.name} data-approved={props.tool.approved ? "true" : "false"}>
      <div class={NMAIN}>
        <div class={TOOL_HEAD}>
          <span class={TOOL_NAME}>{offered()}</span>
          <Show when={!props.tool.approved}>
            <span class={TAG_NEW}>{mcx("tool.new")}</span>
            <Button emphasis="low" aria-expanded={reviewing()} data-action="mcp-tool-review" onPress={() => { setReviewing(!reviewing()); }}>{mcx("tool.review")}</Button>
          </Show>
        </div>
        <ToolSays tool={props.tool} />
        <div class={TOOL_HEAD}><HintChips hints={props.tool.hints} /></div>
      </div>
      <div class={TOOL_CTL}>
        <Segmented
          label={mcx("tool.size", { tool: offered() })}
          value={props.tool.size}
          options={SIZES.map((s) => ({ value: s, label: mcx(SIZE_WORD[s]) }))}
          disabled={props.busy}
          data-action="mcp-tool-size"
          onChange={(v) => {
            const size = SIZES.find((s) => s === v);
            if (size !== undefined) props.run(props.tool.name, { size });
          }}
        />
        <SwitchControl
          checked={props.tool.on}
          label={mcx("tool.on", { tool: offered() })}
          labelHidden
          disabled={props.busy}
          data-action="mcp-tool-on"
          onChange={(on) => { props.run(props.tool.name, { on }); }}
        />
      </div>
      <Show when={reviewing() && !props.tool.approved}>
        <div class={REVIEW} data-tool-review="">
          <b>{mcx("tool.unapproved")}</b>
          <p class={QUOTE}>{props.tool.description}</p>
          <pre class={SCHEMA} aria-label={mcx("tool.schema")}>{schemaText(props.tool.inputSchema)}</pre>
          <div class="flex gap-2">
            <Button tone="primary" disabled={props.busy} data-action="mcp-tool-approve" onPress={() => { props.run(props.tool.name, { approve: true }); }}>{mcx("tool.approve")}</Button>
            <Button emphasis="low" data-action="mcp-tool-review-close" onPress={() => { setReviewing(false); }}>{mcx("tool.close")}</Button>
          </div>
        </div>
      </Show>
    </li>
  );
}

export function McpToolRows(props: { link: McpLinkView; notSignedIn?: boolean }) {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const pending = () => unapproved(props.link.tools);

  const run = async (calls: readonly (() => Promise<unknown>)[]) => {
    if (busy()) return;
    setBusy(true);
    setError(null);
    try {
      for (const call of calls) await call();
    } catch (err) {
      setError(mcpErrorText(err, "", messageOf));
    } finally {
      setBusy(false);
    }
  };
  const change = (tool: string, c: { on?: boolean; size?: Size; approve?: boolean }) => {
    const link = props.link.id;
    void run([() => setLinkTool(link, tool, c)]);
  };
  const approveAll = () => {
    const link = props.link.id;
    void run(pending().map((t) => () => setLinkTool(link, t.name, { approve: true })));
  };
  const meta = () => {
    const at = props.link.checkedAt;
    return at === null ? null : mcxCount("detail.toolsMeta", props.link.tools.length, { when: formatTime(at) });
  };

  return (
    <section class={CARD} aria-labelledby="mcp-tools-h" data-mcp-section="tools">
      <div class={HEAD_ROW}>
        <h2 id="mcp-tools-h">{mcx("detail.tools")}</h2>
        <span class="me-auto text-xs text-muted">{meta()}</span>
        <Show when={pending().length > 0}>
          <Button disabled={busy()} data-action="mcp-approve-all" onPress={approveAll}>{mcx("detail.approveAll")}</Button>
        </Show>
      </div>
      <p class="m-0 text-xs text-muted">
        <RichText
          text={mcx("detail.toolsLead")}
          parts={{ size: () => <b>{mcx("detail.sizeWord")}</b>, small: () => <b>{mcx("size.small")}</b>, medium: () => <b>{mcx("size.medium")}</b>, large: () => <b>{mcx("size.large")}</b> }}
        />
      </p>
      <Show when={props.link.tools.length > 0} fallback={<NoTools notSignedIn={props.notSignedIn === true} />}>
        <ul class={TOOLS} aria-labelledby="mcp-tools-h">
          <For each={props.link.tools}>{(tool) => <ToolRow link={props.link} tool={tool} busy={busy()} run={change} />}</For>
        </ul>
        <p class="m-0 text-xs text-muted" data-mcp-cost="">{mcx("detail.cost", { tokens: costTokens(props.link.tools) })}</p>
      </Show>
      <Show when={error()}>
        {(m) => <><p class="m-0 text-xs text-bad-text" role="alert"><Glyph name="circle-alert" /> {m()}</p><InvestigateError surface="settings" area="MCP servers: tools" message={m()} details={{ Link: props.link.id }} /></>}
      </Show>
      <p class={NOTE_LINE}>
        <Glyph name="shield" />
        <span><RichText text={mcx("detail.toolsNote")} parts={{ off: () => <b>{mcx("detail.off")}</b> }} /></span>
      </p>
    </section>
  );
}

/** No tool listed: Test reads them, or, for an OAuth link not signed in, the sign-in does. */
function NoTools(props: { notSignedIn: boolean }) {
  return (
    <p class="m-0 text-sm text-muted" data-mcp-no-tools={props.notSignedIn ? "not-signed-in" : ""}>
      <Show when={props.notSignedIn} fallback={mcx("detail.noTools")}>
        <RichText text={mcx("detail.noToolsOauth")} parts={{ medium: () => <b>{mcx("size.medium")}</b>, off: () => <b>{mcx("detail.off")}</b> }} />
      </Show>
    </p>
  );
}
