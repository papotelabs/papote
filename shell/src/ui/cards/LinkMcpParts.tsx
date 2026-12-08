// The parts of the `link-mcp` card (mockup mcp-links/card.html): the address rows, the local
// address's confirmation, the sign-in choice with its header name and secret, and the tools:
// what the agent says it lends (unchecked: nothing was contacted), an existing link's own, or
// what a Test read from the server, with a switch each. The tool switches are Settings › MCP
// servers' (ToolSwitches); the rest is the card's own, compact for a conversation.

import type { ClaimedTool } from "@bindings/ClaimedTool";
import type { LinkMcpData } from "@bindings/LinkMcpData";
import type { LocalAddress } from "@bindings/LocalAddress";
import { For, Match, Show, Switch, createUniqueId } from "solid-js";
import type { LinkCard } from "../../state/linkMcpCard";
import { escapeHidden } from "../../state/escapeHidden";
import { Checkbox, Glyph, Spinner } from "../lib";
import { FieldNote, noteAttrs } from "../lib/FieldNote";
import { NMAIN, NMETA } from "../look";
import { PCHIP, PERMS, PGRANT, PGRANT_HEAD } from "../plugins/grantLook";
import { AUTH_CHOICES, AuthFields, type AuthWords } from "../settings/mcp/AuthFields";
import { secretReference } from "../settings/mcp/McpRemove";
import { ToolSwitches } from "../settings/mcp/ToolSwitches";
import { RichText } from "../settings/WithPart";
import { LINE_MUTED } from "./look";
import { lmc, lmcCount } from "./linkMcpWords";

const AUTHS = AUTH_CHOICES;
const LOCAL_BOX = "rounded-sm border border-pending-border bg-surface p-2 text-xs";
const TOOL_LIST = "m-0 flex list-none flex-col p-0";
const TOOL_ROW = "flex flex-col gap-[0.1rem] border-bs border-border py-[0.35rem] text-xs first:border-bs-0 [overflow-wrap:anywhere]";
const TOOL_NAME = "font-mono font-semibold";

/** Address and the names its tools would take. */
export function AddressRows(props: { data: LinkMcpData }) {
  return (
    <dl class={PERMS}>
      <dt>{lmc("address")}</dt>
      <dd>
        <b data-part="host">{props.data.host}</b>
        <span class={PCHIP} data-part="url">{props.data.url}</span>
      </dd>
      <dt>{lmc("tools")}</dt>
      <dd><span class={PCHIP}>{lmc("toolPattern", { id: props.data.id })}</span></dd>
    </dl>
  );
}

/** *Connect to <address> on this computer or my network*, unticked until the person ticks it. */
export function LocalConfirm(props: { local: LocalAddress; checked: boolean; error: string | undefined; disabled: boolean; onChange: (on: boolean) => void }) {
  const id = createUniqueId();
  const notes = () => (props.error === undefined ? {} : { error: props.error });
  return (
    <div class={LOCAL_BOX} data-mcp-local={props.local.kind}>
      <Checkbox
        label={lmc("local", { address: props.local.address })}
        checked={props.checked}
        disabled={props.disabled}
        data-field="mcp-local"
        onChange={props.onChange}
        {...noteAttrs(`${id}-note`, notes())}
      />
      <FieldNote id={`${id}-note`} {...notes()} />
    </div>
  );
}

/** The sign-in choice, drawn by Settings' AuthFields in the card's compact layout. */
export function SignIn(props: { card: LinkCard; data: LinkMcpData; agent: string; disabled: boolean; secretField: (el: HTMLInputElement) => void }) {
  const s = () => props.card.state;
  const words = (): AuthWords => ({
    choices: AUTHS.map((a) => ({ value: a, label: lmc(`auth.${a}`) })),
    bearerSecret: lmc("secret", { host: props.data.host }),
    headerName: lmc("headerName"),
    headerPlaceholder: lmc("headerPlaceholder"),
    headerSecret: lmc("secret", { host: props.data.host }),
    secretHint: lmc("secretHint", { reference: secretReference(props.data.id), agent: props.agent }),
  });
  return (
    <>
      <AuthFields
        compact
        heading={{ label: lmc("auth.label") }}
        auth={s().auth}
        headerName={s().headerName}
        errors={s().errors}
        onAuth={props.card.setAuth}
        onHeaderName={props.card.setHeaderName}
        secretField={props.secretField}
        onSecretInput={props.card.secretChanged}
        disabled={props.disabled}
        words={words()}
      />
      <span class={LINE_MUTED}>{lmc("auth.note", { agent: props.agent })}</span>
    </>
  );
}

/** A tool as the agent or the link's record gives it: its name and what it says it does. */
function ToolRows(props: { tools: readonly ClaimedTool[]; label: string }) {
  return (
    <ul class={TOOL_LIST} aria-label={props.label} data-mcp-tools="">
      <For each={props.tools}>
        {(tool) => (
          <li class={TOOL_ROW} data-tool={tool.name}>
            <span class={TOOL_NAME}>{escapeHidden(tool.name)}</span>
            <Show when={tool.description?.trim()}>{(d) => <span class="text-muted">{escapeHidden(d())}</span>}</Show>
          </li>
        )}
      </For>
    </ul>
  );
}

/**
 * The tools block: the agent's claim (or an existing link's tools) until a Test; while testing,
 * a spinner; once connected, the server's tools with a switch each; a Test that found nothing to
 * use, its reason over the claim.
 */
export function ToolsBlock(props: { card: LinkCard; data: LinkMcpData; agent: string; disabled: boolean }) {
  const s = () => props.card.state;
  const connected = () => { const t = s().test; return t.kind === "connected" ? t.result : null; };
  const reason = () => { const t = s().test; return t.kind === "failed" || t.kind === "needsSignIn" ? t.reason : null; };
  const claimed = () => (
    <div class={PGRANT} data-mcp-claimed={props.data.existing ? "existing" : "agent"}>
      <div class={PGRANT_HEAD}>
        <Show
          when={!props.data.existing}
          fallback={<b>{lmcCount("existing", props.data.tools.length)}</b>}
        >
          <b>
            {props.data.tools.length === 0
              ? lmc("claimed.none", { agent: props.agent })
              : lmcCount("claimed", props.data.tools.length, { agent: props.agent })}
          </b>
          <span class="flex-1" />
          <span class={LINE_MUTED}>{lmc("claimed.unchecked")}</span>
        </Show>
      </div>
      <Show when={props.data.tools.length > 0}>
        <ToolRows tools={props.data.tools} label={lmc(props.data.existing ? "existing.label" : "claimed.label")} />
      </Show>
    </div>
  );
  return (
    <Switch fallback={claimed()}>
      <Match when={s().test.kind === "testing"}>
        <output class="flex items-center gap-2 text-xs text-muted" data-test-outcome="testing">
          <Spinner label={lmc("testing", { host: props.data.host })} /> {lmc("testing", { host: props.data.host })}
        </output>
      </Match>
      <Match when={connected()}>
        {(r) => (
          <div class={PGRANT} data-test-outcome="connected">
            <div class={PGRANT_HEAD}>
              <b>{lmcCount("tested", r().tools.length)}</b>
              <span class="flex-1" />
              <span class={LINE_MUTED}>{lmc("tested.meta", { host: props.data.host })}</span>
            </div>
            <Show when={r().faults.length > 0}>
              <span class={LINE_MUTED}>{r().faults.join("; ")}</span>
            </Show>
            <Show when={r().tools.length > 0} fallback={<span class={LINE_MUTED}>{lmc("tested.none")}</span>}>
              <ToolSwitches
                link={props.data.id}
                tools={r().tools}
                ticked={(name) => s().ticked[name] === true}
                onTick={props.card.tick}
                disabled={props.disabled}
                label={lmc("tested.label")}
              />
            </Show>
          </div>
        )}
      </Match>
      <Match when={reason()}>
        {(why) => (
          <>
            <div class="flex items-start gap-2 rounded-sm border border-bad-border bg-bad-bg p-2 text-xs text-bad-text" role="alert" data-test-outcome={s().test.kind === "needsSignIn" ? "needs-sign-in" : "failed"}>
              <Glyph name={s().test.kind === "needsSignIn" ? "lock" : "circle-alert"} />
              <div class={NMAIN}>
                <b>{lmc(s().test.kind === "needsSignIn" ? "needsSignIn" : "testFailed", { host: props.data.host })}</b>
                <span class={NMETA}>{why()}</span>
              </div>
            </div>
            {claimed()}
          </>
        )}
      </Match>
    </Switch>
  );
}

/** The line on what Papote contacts, and when. */
export function ContactNote(props: { data: LinkMcpData; workspaceName: string }) {
  return (
    <span class={LINE_MUTED}>
      <Show when={!props.data.existing} fallback={lmc("contactExisting", { workspace: props.workspaceName })}>
        <RichText
          text={lmc("contact", { workspace: props.workspaceName })}
          parts={{ test: () => <b>{lmc("test")}</b>, link: () => <b>{lmc("link")}</b>, medium: () => <b>{lmc("medium")}</b> }}
        />
      </Show>
    </span>
  );
}
