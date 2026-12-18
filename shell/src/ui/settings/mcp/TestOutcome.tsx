// What the last Test found (mockup mcp-links/add.html, `#t-idle`, `#t-ok`, `#t-fail`): what Test
// does, before one ran; connected, with the server, its protocol and the tools to tick; asks to
// sign in; could not connect, with the reason in words. A local address is asked about in the
// form, beside the address (DraftForm). The server's instructions are quoted, never sent on.

import type { LinkProtocol } from "@bindings/LinkProtocol";
import { Match, Show, Switch } from "solid-js";
import type { TestState } from "../../../state/mcpAddFlow";
import { InvestigateError } from "../../InvestigateButton";
import { Glyph, Spinner } from "../../lib";
import { NMAIN, NMETA } from "../../look";
import { RichText } from "../WithPart";
import { QUOTE, RING_BAD, RING_OK, RING_WAIT, TEST_BAD, TEST_OK, TEST_WAIT } from "./look";
import { mcx, mcxCount } from "./mcpStrings";
import { ToolSwitches } from "./ToolSwitches";

export function protocolWords(p: LinkProtocol): string {
  return mcx("add.protocol", { version: p.version, era: mcx(p.era === "modern" ? "add.era.modern" : "add.era.legacy") });
}

/** The server's own instructions, quoted for the person: never sent to the model. */
export function Instructions(props: { text: string }) {
  return (
    <div class="flex flex-col gap-1" data-mcp-instructions="">
      <b class="text-sm">{mcx("add.instructions")}</b>
      <p class={QUOTE}>{props.text}</p>
      <p class="m-0 text-xs text-muted">{mcx("add.instructionsNote")}</p>
    </div>
  );
}

export function TestOutcome(props: {
  test: TestState;
  link: string;
  ticked: (name: string) => boolean;
  onTick: (name: string, on: boolean) => void;
  disabled: boolean;
}) {
  const connected = () => (props.test.kind === "connected" ? props.test.result : null);
  const reason = () => (props.test.kind === "failed" || props.test.kind === "needsSignIn" ? props.test.reason : null);
  return (
    <Switch>
      <Match when={props.test.kind === "testing"}>
        <output class="flex items-center gap-2 text-sm text-muted"><Spinner label={mcx("add.testing")} /> {mcx("add.testing")}</output>
      </Match>
      <Match when={connected()}>
        {(r) => (
          <div class="flex flex-col gap-3" data-test-outcome="connected">
            <output class={TEST_OK}>
              <span class={RING_OK}><Glyph name="check" /></span>
              <div class={NMAIN}>
                <b>{mcx("add.connected", { server: r().serverName ?? props.link })}</b>
                <span class={NMETA}>{mcxCount("add.connectedMeta", r().tools.length, { protocol: protocolWords(r().protocol) })}</span>
                <Show when={r().faults.length > 0}>
                  <span class={NMETA}>{mcx("add.faults", { faults: r().faults.join("; ") })}</span>
                </Show>
              </div>
            </output>
            <Show when={r().tools.length > 0} fallback={<p class="m-0 text-sm text-muted">{mcx("add.noTools")}</p>}>
              <ToolSwitches link={props.link} tools={r().tools} ticked={props.ticked} onTick={props.onTick} disabled={props.disabled} label={mcx("add.toolsLabel")} />
              <p class="m-0 text-xs text-muted">
                <RichText text={mcx("add.toolsNote")} parts={{ medium: () => <b>{mcx("size.medium")}</b> }} />
              </p>
            </Show>
            <Show when={r().instructions}>{(text) => <Instructions text={text()} />}</Show>
          </div>
        )}
      </Match>
      <Match when={props.test.kind === "needsSignIn"}>
        <div class={TEST_WAIT} role="alert" data-test-outcome="needs-sign-in">
          <span class={RING_WAIT}><Glyph name="lock" /></span>
          <div class={NMAIN}><b>{mcx("add.needsSignIn")}</b><span class={NMETA}>{reason()}</span></div>
        </div>
      </Match>
      <Match when={props.test.kind === "failed"}>
        <div class={TEST_BAD} role="alert" data-test-outcome="failed">
          <span class={RING_BAD}><Glyph name="x" /></span>
          <div class={NMAIN}><b>{mcx("add.failed")}</b><span class={NMETA}>{reason()}</span></div>
          <InvestigateError surface="settings" area="MCP servers: connection test" message={`${mcx("add.failed")} ${reason()}`} />
        </div>
      </Match>
      <Match when={props.test.kind === "idle" || props.test.kind === "confirm"}>
        <p class="m-0 text-sm text-muted" data-test-outcome="idle">{mcx("add.testIdle")}</p>
      </Match>
    </Switch>
  );
}
