// The add-plugin card of a plugin not installed yet (`data.install`; wiki: Core tools and cards ›
// `add-plugin`, mockup core-cards.html #k-add-plugin): "It will be installed from <source>, then
// added", no lends or grant rows (only the package holds them), and its logo from the source's
// listing as the Marketplace draws a remote plugin. **Add** runs the Marketplace's source install
// for this card alone (state/sourceInstall.ts's createSourceInstall): the download, its
// confirmation (InstallConfirmDialog, the one the install view opens), `plugin.install`, then
// `plugin.addPlan`, and answers with that plan, at once or once the Add dialog confirmed it
// (state/addPluginInstall.ts). A refusal or failure keeps the card pending, with Try again.

import type { InstallFrom as Source } from "@bindings/InstallFrom";
import type { AddPlan } from "@bindings/AddPlan";
import type { CardAnswer } from "@bindings/CardAnswer";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { PluginSourcePlanResult } from "@bindings/PluginSourcePlanResult";
import { Match, Show, Switch, createMemo, createSignal, onCleanup } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { answerAfterInstall, addWithPlan, type CardInstallStep } from "../../state/addPluginInstall";
import { remoteOf, useRemoteLogo, watchRemote } from "../../state/remotePlugins";
import { createSourceInstall } from "../../state/sourceInstall";
import { six } from "../../state/sourceInstallStrings";
import { InstallConfirmDialog } from "../settings/InstallConfirmDialog";
import { InstallProblems } from "../settings/InstallSections";
import { PluginChangeDialog } from "../settings/PluginChangeDialog";
import { PluginLogo } from "../settings/PluginLogo";
import { Downloading, refusedWords } from "../settings/SourceInstallParts";
import { LINE, LINE_MUTED } from "./look";

/** The plugin's logo as the Marketplace draws it before it is installed: the listing's, else the puzzle. */
export function ListedLogo(props: { plugin: string; name: string; source: string }) {
  onCleanup(watchRemote());
  const listed = () => {
    const r = remoteOf(props.plugin);
    if (r === null) return null;
    if (r.source === props.source) return { version: r.version, hasLogo: r.hasLogo };
    const offer = r.offers.find((o) => o.source === props.source);
    return offer === undefined ? null : { version: offer.version, hasLogo: false };
  };
  const logo = useRemoteLogo(() => {
    const l = listed();
    return l === null ? null : { source: props.source, plugin: props.plugin, version: l.version, hasLogo: l.hasLogo };
  });
  const src = () => { const l = logo(); return l.status === "ready" ? l.url : null; };
  return <PluginLogo plugin={props.plugin} name={props.name} logo={src() ?? undefined} size="sm" />;
}

/** The lines in the place of the grant rows: where it is installed from, and when its permissions show. */
export function InstallLines(props: { install: Source }) {
  return (
    <>
      <p class={LINE} data-part="install-from">
        It will be installed from <b>{props.install.sourceName}</b>, then added.
      </p>
      <span class={LINE_MUTED}>What it lends and the permissions it asks for are read from its package, and shown before installing.</span>
    </>
  );
}

/**
 * The install flow of one card: what **Add** starts, whether it is under way or failed (for the
 * button's label), and its status lines and dialogs (`view`).
 */
export function createCardInstall(o: {
  plugin: () => string;
  name: () => string;
  /** Where it is installed from; null for an installed plugin's card, whose Add is not this. */
  install: () => Source | null;
  workspace: () => string | null;
  workspaceName: () => string;
  /** The plugin is installed (since the card was proposed, or by this card). */
  installed: () => boolean;
  send: (answer: CardAnswer) => Promise<void>;
}) {
  const source = createSourceInstall();
  onCleanup(source.forget);
  const [step, setStep] = createSignal<CardInstallStep>({ kind: "idle" });
  const plan = createMemo(() => {
    const s = source.state();
    return step().kind === "confirm" && s.status === "ready" ? s.result : null;
  });
  const refused = () => {
    const s = source.state();
    return step().kind === "confirm" && s.status === "refused" ? s : null;
  };
  const downloading = () => step().kind === "confirm" && source.state().status === "downloading";
  const blocked = () => (plan()?.plan.problems.length ?? 0) > 0;
  const failed = () => step().kind === "installFailed" || refused() !== null || blocked();
  const busy = () => downloading() || step().kind === "planning";

  const addInstalled = async (shown: PluginPermissions | null) => {
    const ws = o.workspace();
    if (ws === null) return;
    setStep({ kind: "planning" });
    const next = await answerAfterInstall(ws, o.plugin(), shown, o.send);
    // Answered: the card settles, or stays pending with the answer's error and Add to try again.
    setStep(next === "ask" ? { kind: "ask" } : { kind: "idle" });
  };
  /** What this card's confirmation showed once it installed: a retry (busy, say) answers at once again. */
  let shownHere: PluginPermissions | null = null;
  const start = () => {
    if (busy()) return;
    if (o.installed() || shownHere !== null) {
      void addInstalled(shownHere);
      return;
    }
    const from = o.install();
    if (from === null) return;
    setStep({ kind: "confirm" });
    void source.prepare({ source: from.source, plugin: o.plugin() });
  };
  const cancel = () => {
    // After an expiry the refusal stays shown, with Try again.
    if (source.state().status === "ready") {
      source.forget();
      setStep({ kind: "idle" });
    }
  };

  const confirmDialog = (result: PluginSourcePlanResult, ws: string) => (
    <InstallConfirmDialog
      confirm={{
        planId: result.planId,
        plan: result.plan,
        from: { kind: "source", source: result.source, replacesOrigin: result.replacesOrigin },
        permissions: result.details.permissions,
        workspace: { slug: ws, name: o.workspaceName() },
      }}
      forCard={{
        onFailed: (message) => {
          source.forget();
          setStep({ kind: "installFailed", message });
        },
      }}
      onDone={() => {
        source.forget();
        shownHere = result.details.permissions;
        void addInstalled(shownHere);
      }}
      onExpired={source.expire}
      onClose={cancel}
    />
  );

  const sourceId = () => o.install()?.source ?? "";
  const view = () => (
    <Switch>
      <Match when={downloading()}>
        <Downloading name={o.name()} version={null} source={sourceId()} />
      </Match>
      <Match when={refused()}>
        {(r) => {
          const words = () => refusedWords({ name: o.name(), source: sourceId(), ...r() });
          return (
            <p class="m-0 text-xs text-bad-text" role="alert" data-install-refused={r().unknownSource ? "unknown-source" : (r().refusal?.reason ?? "error")}>
              <b>{words().title}</b> {six("err.nothing")}
              <Show when={words().detail}>{(d) => <span class="block text-muted [overflow-wrap:anywhere]">{d()}</span>}</Show>
              <InvestigateError
                class="mt-1 flex flex-wrap items-center gap-2"
                surface="install"
                area="Add plugin card: install"
                message={[words().title, words().detail].filter((t) => typeof t === "string" && t !== "").join("\n")}
                details={{ Plugin: o.name(), ...(r().refusal ? { Refusal: r().refusal?.reason ?? "" } : {}) }}
              />
            </p>
          );
        }}
      </Match>
      <Match when={blocked() ? plan() : null}>{(p) => <InstallProblems plan={p().plan} />}</Match>
      <Match when={(() => { const s = step(); return s.kind === "installFailed" ? s.message : null; })()}>
        {(m) => <><p class="m-0 text-xs text-bad-text" role="alert" data-install-failed="true">{m()} {six("err.nothing")}</p><InvestigateError surface="install" area="Add plugin card: install" message={m()} details={{ Plugin: o.name() }} /></>}
      </Match>
      <Match when={step().kind === "planning"}>
        <output class={LINE_MUTED} data-part="planning">Installed: reading what adding {o.name()} grants in {o.workspaceName()}…</output>
      </Match>
      <Match when={!blocked() ? plan() : null}>
        {(p) => <Show when={o.workspace()}>{(ws) => confirmDialog(p(), ws())}</Show>}
      </Match>
      <Match when={step().kind === "ask" ? o.workspace() : null}>
        {(ws) => (
          <PluginChangeDialog
            change={{
              mode: "add",
              workspace: ws(),
              workspaceName: o.workspaceName(),
              plugin: o.plugin(),
              name: o.name(),
              nameOf: (id) => (id === o.plugin() ? o.name() : id),
            }}
            onConfirmPlan={(confirmed: AddPlan) => void o.send(addWithPlan(confirmed))}
            onClose={() => setStep({ kind: "idle" })}
          />
        )}
      </Match>
    </Switch>
  );

  return { start, busy, failed, view };
}
