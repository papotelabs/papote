// What the shell says about the provider that runs a conversation (wiki: Claude Code provider ›
// What the person sees, and its As built note): the demo strip above a composer, "Demo" beside
// the chip's dot (AgentChip), the outside agent's model and notice lines under the conversation's head, "est."
// beside an estimated cost, and the plan's usage in the chip's panel. The words are in
// state/providerStrings.ts, the logic in state/outside.ts.

import type { PlanUsage } from "@bindings/PlanUsage";
import type { ProviderStatus } from "@bindings/ProviderStatus";
import { For, Match, Show, Switch, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";
import { choices } from "../../state/choices";
import { providerDot } from "../../state/pame";
import { costEstimated, demoNotice, noticeLine, planParts, ranLine, type ProviderOf } from "../../state/outside";
import { loadProviderRows, providerRows, unusableNotice, whyUnusable } from "../../state/providerRows";
import { pt, ptParts } from "../../state/providerStrings";
import { followLink, settingsHref } from "../../state/router";
import { useSecrets } from "../../state/secrets";
import { Code, Link } from "../lib";
import { cx } from "../lib/native";
import * as L from "./look";

/**
 * The demo announced, above a composer or Home's prompt, when `provider` is the demo: no model is
 * called, why the demo runs, and how to get a real provider.
 */
export function DemoStrip(props: { provider: string; id?: string; /** Its place in the parent. */ class?: string }) {
  const notice = () => demoNotice(choices.options, props.provider);
  return (
    <Show when={notice()}>
      {(n) => (
        <div class={cx(L.DEMO_STRIP, props.class)} role="note" aria-label={pt("demo.label")} id={props.id} data-notice="demo">
          <span class={cx(L.provDot("p-demo"), L.DEMO_DOT_PLACE)} aria-hidden="true" />
          <p class={L.DEMO_TEXT}>
            <b class={L.DEMO_LEAD}>{pt("demo.lead")}</b>{" "}
            <Show when={n().reason}>{(r) => <>{pt("demo.reason", { reason: r() })} </>}</Show>
            <Show when={n().isDefault} fallback={pt("demo.choose")}>
              <For each={ptParts("demo.connect")}>{(part) => <ConnectPart part={part} />}</For>
            </Show>
          </p>
        </div>
      )}
    </Show>
  );
}

/**
 * The strip above a composer, in the demo strip's place and look, when `provider` is listed but not
 * set up (no key, a key its API refused, not found): it says why a message would fail, and where to
 * set the provider up. The rows come from `providers.list`, read again here.
 */
export function UnusableStrip(props: { provider: string; id?: string; /** Its place in the parent. */ class?: string }) {
  const secrets = useSecrets();
  // The key the strip's reading follows: the store's state and whether Anthropic's key is set. A
  // string, so that `on` runs again only when it changes, not at each patch of the topic.
  const secretsKey = createMemo(() => {
    const s = secrets();
    const data = s.status === "ready" ? s.data : undefined;
    return data === undefined ? "unknown" : `${data.status.locked ? "locked" : "open"}/${data.status.created ? "created" : "none"}/${data.set.anthropic?.includes("apiKey") === true ? "key" : "nokey"}`;
  });
  // Read again when the provider changes, and when the store is unlocked, locked or its key saved,
  // maybe from another window: the server applies such a change after answering it
  // (anthropic_key_watch.rs), so this read can come before it and show the older rows until the next one.
  createEffect(on([() => props.provider, secretsKey], () => { loadProviderRows(); }));
  const notice = () => unusableNotice(providerRows.view, props.provider);
  return (
    <Show when={notice()}>
      {(n) => (
        <div
          class={cx(L.DEMO_STRIP, props.class)}
          role="note"
          aria-label={pt("unusable.strip.label", { provider: n().label })}
          id={props.id}
          data-notice="unusable"
        >
          <span class={cx(L.provDot(providerDot(props.provider)), L.DEMO_DOT_PLACE)} aria-hidden="true" />
          <p class={L.DEMO_TEXT}>
            <b class={L.DEMO_LEAD}>{pt("unusable.strip.lead", { provider: n().label, why: n().why })}</b>{" "}
            {pt("unusable.strip.tail")}{" "}
            <Link href={settingsHref("agents/providers")} data-notice-link="providers">{pt("unusable.setup")}</Link>
          </p>
        </div>
      )}
    </Show>
  );
}

/** The Provider row's notes in the chip's panel: each provider not set up with why, and the way to set it up. */
export function UnusableNotes(props: { rows: readonly ProviderStatus[]; onLeave: () => void }) {
  return (
    <Show when={props.rows.length > 0}>
      <div data-pp="provider-unusable">
        <For each={props.rows}>
          {(row) => <p class={L.PP_WHY} data-unusable={row.id}>{pt("unusable.note", { provider: row.label, why: whyUnusable(row) })}</p>}
        </For>
        <p class={L.PP_WHY}>
          <a
            class={L.TOOL_LINK}
            href={settingsHref("agents/providers")}
            data-action="provider-setup"
            onClick={(e) => { followLink(e, settingsHref("agents/providers")); props.onLeave(); }}
          >
            {pt("unusable.setup")}
          </a>
        </p>
      </div>
    </Show>
  );
}

/** A piece of "To connect one…": its words, the command and the variable as code, Detect as a link to its page. */
function ConnectPart(props: { part: string | { name: string } }) {
  return (
    <Switch>
      <Match when={typeof props.part === "string" ? props.part : null}>{(text) => text()}</Match>
      <Match when={typeof props.part === "string" ? null : props.part.name}>
        {(name) => (
          <Switch fallback={<Code>ANTHROPIC_API_KEY</Code>}>
            <Match when={name() === "login"}><Code>claude auth login</Code></Match>
            <Match when={name() === "detect"}>
              <Link href={settingsHref("agents/providers")} data-notice-link="providers">{pt("demo.detect")}</Link>
            </Match>
          </Switch>
        )}
      </Match>
    </Switch>
  );
}

/**
 * Under the conversation's head, while its outside agent has said them: the model it ran ("Claude
 * Code ran claude-opus-5-5") and the running turn's notice (retrying, paid extra usage, the session
 * replaced). The notice is a live region: it is announced when it appears.
 */
export function RunLines(props: { conversation: ProviderOf }) {
  const ran = () => ranLine(choices.options, props.conversation);
  const notice = () => noticeLine(props.conversation);
  return (
    // The live region stays in the page, so that a notice appearing in it is announced.
    <div class={ran() || notice() ? L.RUN_LINES : L.RUN_LINES_EMPTY} data-run-lines>
      <Show when={ran()}>{(r) => <span class={L.RUN_RAN} data-run="model">{r()}</span>}</Show>
      <output class={L.RUN_NOTICE} data-run="notice">
        <Show when={notice()}>{(m) => m()}</Show>
      </output>
    </div>
  );
}

/** "est." after a cost that is an estimate at list price (an outside agent's), with why on hover. */
export function CostEstimate(props: { conversation: ProviderOf }) {
  return (
    <Show when={costEstimated(choices.options, props.conversation)}>
      {" "}<abbr class={L.EST} title={pt("est.title")} data-cost="estimate">{pt("est")}</abbr>
    </Show>
  );
}

/** How often the plan line rereads the clock: its reset times and "reset since" follow it. */
const PLAN_TICK_MS = 30_000;

/** The plan's usage in the chip's panel: "Plan: 5-hour window 53%, resets 18:30 · 7-day 15%". */
export function PlanLine(props: { plan: PlanUsage | null }) {
  const [now, setNow] = createSignal(Date.now());
  const timer = setInterval(() => setNow(Date.now()), PLAN_TICK_MS);
  onCleanup(() => { clearInterval(timer); });
  const parts = () => (props.plan === null ? [] : planParts(props.plan, now()));
  return (
    <p class={props.plan?.status === "rejected" ? L.PLAN_LINE_LIMITED : L.PLAN_LINE} data-pp="plan">
      <b>{pt("plan.label")}</b>{" "}
      <Show when={parts().length > 0} fallback={pt("plan.none")}>
        <For each={parts()}>
          {(part, i) => <><Show when={i() > 0}>{" · "}</Show><span class={L.PLAN_PART}>{part}</span></>}
        </For>
      </Show>
    </p>
  );
}
