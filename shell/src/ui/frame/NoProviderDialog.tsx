// "No AI provider found" (mockup generic/no-provider.html, -detecting, -again, -ready): over Home
// after the boot while new conversations would start on the demo. One row per provider (Claude
// Code, the easiest, the Anthropic API, then Gemini CLI) with its state, how it was found, how to set it up
// and its official guide; Detect again; Continue with the demo. Once a provider is found the
// dialog says so and waits for Start. Mounted once (App.tsx); the logic is state/noProvider.ts,
// the words state/providerStrings.ts (`np.`). Its setup lines say where to act: this computer,
// or the server's machine when the server is remote (`serverPlace`).

import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { For, Match, Show, Switch, createEffect, on, onCleanup, type JSX } from "solid-js";
import { connection, messageOf } from "../../state/client";
import { onExternalClick } from "../../state/external";
import { launchHost, launchSaysRemote } from "../../api/launch";
import { createNoProvider, envKey, howKey, kindLine, offeredRows, serverPlace, serverWords, SETUP_GUIDES, statusLine, type NpPhase, type NpProvider, type ServerPlace } from "../../state/noProvider";
import { stateLabel } from "../../state/providers";
import { pt, ptParts, type ProviderStringKey } from "../../state/providerStrings";
import { currentAddress, settingsHref } from "../../state/router";
import { provDot } from "../dock/look";
import { providerDot } from "../../state/pame";
import { Badge, Button, ButtonLink, Code, Dialog, Link } from "../lib";
import { cx } from "../lib/native";
import { NMAIN } from "../look";
import { BADGE_NON } from "../settings/look";
import * as L from "./noProviderLook";
import { NpUnlock } from "./NpUnlock";

const LEAD_ID = "np-lead";

export function NoProviderDialog() {
  const np = createNoProvider({
    list: () => connection.request("providers.list", {}),
    detect: () => connection.request("providers.detect", {}),
    setDefault: (provider) => connection.request("providers.setDefault", { provider }),
    messageOf,
  });
  // A change of the list made elsewhere (Settings, another window, a plugin's check): shown here too.
  onCleanup(connection.onProvidersChanged(np.take));
  np.start();
  // Where the server runs follows the launch's address (loopback: this machine); its host name comes with `hello`.
  const place = (): ServerPlace => {
    const s = connection.status();
    return serverPlace({ sidecar: false, host: launchHost(), helloHost: s.kind === "ready" ? s.server.host : null, remote: launchSaysRemote() });
  };
  // The settings link follows its route itself; the dialog closes once the address moves.
  createEffect(on(currentAddress, () => { np.close(); }, { defer: true }));
  // Not answered yet (the socket was down): asked again once it is up.
  onCleanup(connection.onReady(np.start));

  const phase = () => np.phase();
  const ready = () => {
    const p = phase();
    return p?.kind === "ready" ? p.provider : null;
  };
  const detecting = () => phase()?.kind === "detecting";
  const status = () => {
    const p = phase();
    return p === null ? "" : statusLine(p, np.state.view?.detectedAt ?? null, place());
  };
  let detectButton: HTMLButtonElement | undefined;

  return (
    <Dialog
      open={np.open() && np.state.view !== null}
      title={ready() === null ? pt("np.title") : pt("np.readyTitle", { provider: ready()?.label ?? "" })}
      mark={<span class={ready() === null ? L.NP_MARK_WARN : L.NP_MARK_OK} aria-hidden="true">{ready() === null ? "!" : "✓"}</span>}
      size="wide"
      closable={false}
      aria-describedby={LEAD_ID}
      aria-busy={detecting()}
      data-dialog="no-provider"
      data-np-phase={phase()?.kind}
      onClose={(reason) => { if (reason !== "outside") np.close(); }}
    >
      <div class={L.NP_BODY}>
        <Show when={ready()} fallback={<p class={L.NP_LEAD} id={LEAD_ID}><Sentence key="np.lead" parts={{ demo: () => <b>{pt("np.demo")}</b> }} /></p>}>
          {(r) => (
            <p class={L.NP_LEAD} id={LEAD_ID}>
              <Sentence key="np.readyLead" parts={{ provider: () => <b>{r().label}</b>, kind: () => kindLine(r().id) ?? "" }} />
            </p>
          )}
        </Show>

        <ul class={detecting() ? L.NP_LIST_BUSY : L.NP_LIST} aria-label={pt("list.label")}>
          <For each={np.state.view === null ? [] : offeredRows(np.state.view)}>
            {(row) => (
              <Row
                row={row}
                id={row.id}
                ready={ready() !== null}
                place={place()}
                view={() => np.state.view}
                onUnlocked={np.detect}
                onGone={() => { detectButton?.focus(); }}
              />
            )}
          </For>
        </ul>

        <p class={statusLook(phase())} role="status" aria-live="polite" data-np="status">
          <Show when={detecting()}><span class={L.NP_SPIN} aria-hidden="true" /></Show>
          {status()}
        </p>

        <Show when={ready() === null}>
          <p class={L.NP_ENV} data-np="env" data-server={place().kind}>
            <Sentence
              key={envKey(place())}
              parts={{ server: () => serverWords(place()), path: () => <Code>PATH</Code>, claude: () => <Code>claude</Code>, bin: () => <Code>~/.local/bin</Code>, login: () => <Code>claude auth login</Code> }}
            />
          </p>
        </Show>

        <div class={L.NP_ACTS}>
          <span class={L.NP_ACTS_LINK} data-np="settings">
            <Link href={settingsHref("agents/providers")}>{pt("np.settings")}</Link>
          </span>
          <div class={L.NP_ACTS_BUTTONS}>
            <Show
              when={ready() === null}
              fallback={
                <Button tone="primary" size="large" data-np="start" autofocus ref={(el: HTMLButtonElement) => { queueMicrotask(() => { el.focus(); }); }} onPress={np.close}>
                  {pt("np.start")}
                </Button>
              }
            >
              <Button size="large" emphasis="low" data-np="continue" onPress={np.close}>{pt("np.continue")}</Button>
              <Button
                tone="primary"
                size="large"
                data-np="detect"
                title={pt("np.detectTitle")}
                autofocus
                ref={(el: HTMLButtonElement) => { detectButton = el; }}
                disabled={detecting()}
                aria-busy={detecting()}
                onPress={() => { np.detect(); detectButton?.focus(); }}
              >
                <Show when={detecting()}><span class={L.NP_SPIN} aria-hidden="true" /></Show>
                {detecting() ? pt("detect.busy") : pt("np.detect")}
              </Button>
            </Show>
          </div>
        </div>
      </div>
    </Dialog>
  );
}

function statusLook(phase: NpPhase | null): string {
  switch (phase?.kind) {
    case "again": return L.NP_STATUS_AGAIN;
    case "ready": return L.NP_STATUS_DONE;
    case "failed": return L.NP_STATUS_BAD;
    default: return L.NP_STATUS_PLAIN;
  }
}

/**
 * One provider: dot, name, kind, "easiest" or "Default", its state and how it was found; before one
 * is ready, how to set it up and its guide, and Unlock… when the locked secret store hides its key.
 */
function Row(props: {
  row: ProviderStatus;
  id: NpProvider;
  ready: boolean;
  place: ServerPlace;
  view: () => ProvidersView | null;
  onUnlocked: () => void;
  onGone: () => void;
}) {
  const guide = () => SETUP_GUIDES[props.id];
  return (
    <li class={props.id === "claude-code" ? L.NP_ROW_REC : L.NP_ROW_PLAIN} data-provider={props.id} data-state={props.row.state}>
      <span class={cx(provDot(providerDot(props.id)), L.NP_DOT_PLACE)} aria-hidden="true" />
      <div class={NMAIN}>
        <div class={L.NP_NAME}>
          <b>{props.row.label}</b>
          <span class={L.NP_KIND}>{kindLine(props.id)}</span>
          <Switch>
            <Match when={props.ready && props.row.isDefault}><Badge>{pt("default.mark")}</Badge></Match>
            <Match when={!props.ready && props.id === "claude-code"}><Badge tone="primary">{pt("np.easiest")}</Badge></Match>
          </Switch>
        </div>
        <p class={L.NP_FOUND} data-np="detail">
          <Show when={props.row.state === "available"} fallback={<span class={BADGE_NON}>{stateLabel(props.row.state)}</span>}>
            <Badge tone="success">{stateLabel(props.row.state)}</Badge>
          </Show>
          <span>{props.row.detail}</span>
        </p>
        <Show when={!props.ready}>
          <p class={L.NP_HOW} data-np="how">
            <Sentence
              key={howKey(props.id, props.place, props.row.problem)}
              parts={{
                server: () => serverWords(props.place), login: () => <Code>claude auth login</Code>, update: () => <Code>claude update</Code>, version: () => <Code>claude --version</Code>, key: () => <Code>ANTHROPIC_API_KEY</Code>,
                install: () => <Code>npm install -g @google/gemini-cli</Code>, gemini: () => <Code>gemini</Code>, geminiKey: () => <Code>GEMINI_API_KEY</Code>,
              }}
            />
          </p>
          <Show when={props.row.problem === "locked"}>
            <NpUnlock row={props.row} view={props.view} onUnlocked={props.onUnlocked} onGone={props.onGone} />
          </Show>
        </Show>
      </div>
      <Show when={!props.ready}>
        <ButtonLink
          href={guide()}
          class={L.NP_DOC}
          target="_blank"
          rel="noopener noreferrer"
          aria-label={pt(`np.guideLabel.${props.id}` satisfies ProviderStringKey)}
          data-np="guide"
          onPress={(e) => { onExternalClick(e, guide()); }}
          onAuxClick={(e) => { onExternalClick(e, guide()); }}
        >
          {pt("np.guide")}
        </ButtonLink>
      </Show>
    </li>
  );
}

/** A sentence of the catalogue with some placeholders drawn as elements (a command as code, a word in bold). */
function Sentence(props: { key: ProviderStringKey; parts: Record<string, () => JSX.Element> }) {
  return (
    <For each={ptParts(props.key)}>
      {(part) => (typeof part === "string" ? part : (props.parts[part.name]?.() ?? `{${part.name}}`))}
    </For>
  );
}
