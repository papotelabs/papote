// A source's install view once the package is downloaded and checked (mockup
// marketplace-install-source, "Downloaded and checked"): built like the file's (InstallView) from
// `plugin.sourcePlan`'s `details`, with the source's badge, "From <source>" and, when it replaces a
// file install, that installing switches it (row 202 D4); the button of what installing would do,
// off while something blocks it; what blocks it; the permissions, dependencies and what it adds;
// and the Details the source owns (SourceDetails).
//
// Install… opens the shared confirmation (InstallFlow: Install, or Install and add to the
// workspace, row 203 D6). A new install then goes back to the Marketplace, its toast offering
// "Open its page"; an update, a reinstall or a downgrade opens its store page, its toast offering
// Undo. The plan expires `expiresInMs` after it arrived: the view then says so and offers to download again.

import type { PluginInstallResult } from "@bindings/PluginInstallResult";
import type { PluginSourcePlanResult } from "@bindings/PluginSourcePlanResult";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Show, createEffect, createMemo, createSignal, onCleanup } from "solid-js";
import { expiryLeftMs } from "../../state/installExpiry";
import { installActionLabel } from "../../state/installStrings";
import { remoteOf } from "../../state/remotePlugins";
import { marketplaceHref, navigate, storeHref } from "../../state/router";
import { expireSourceInstall } from "../../state/sourceInstall";
import { replacedLine } from "../../state/sourceInstallStrings";
import { imageDataUrl } from "../../plugins/imageData";
import { Button } from "../lib";
import { InstallFlow } from "./InstallFlow";
import { InstallPermissions, InstallPowers, InstallProblems, PlanNotes } from "./InstallSections";
import { SourceDetails, SourceHero } from "./SourceInstallParts";
import { AddsSection, DependenciesSection } from "./StoreSections";
import { MP_COLS, MP_MAIN, MP_STATELINE } from "./storeLook";

export function SourceInstallView(props: { result: PluginSourcePlanResult; snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  const wsName = () => props.snapshot.workspace.name;
  const plan = () => props.result.plan;
  const details = () => props.result.details;
  const source = () => props.result.source;
  const logo = createMemo(() => (props.result.logo ? imageDataUrl(props.result.logo) : null));
  const blocked = () => plan().problems.length > 0;
  const switching = () => props.result.replacesOrigin?.kind === "file";
  const [confirming, setConfirming] = createSignal(false);
  /** When the listing says this version was published, if it is the one listed. */
  const published = () => {
    const r = remoteOf(plan().plugin);
    return r !== null && r.source === source().id && r.version === plan().version ? r.published : null;
  };

  // The plan is dropped by the server `expiresInMs` after it answered: say so then, rather than at the press.
  // The view is built when the answer arrives, so its creation time starts the count.
  const arrivedAt = Date.now();
  createEffect(() => {
    const left = expiryLeftMs(props.result.expiresInMs, arrivedAt, Date.now());
    if (left <= 0) return;
    const timer = setTimeout(expireSourceInstall, left);
    onCleanup(() => { clearTimeout(timer); });
  });

  const finished = (result: PluginInstallResult) => {
    setConfirming(false);
    navigate(result.kind === "new" ? marketplaceHref(slug()) : storeHref(result.plugin, slug()));
  };

  return (
    <>
      <SourceHero
        facts={{
          plugin: plan().plugin,
          name: plan().name,
          publisher: details().publisher?.name ?? null,
          category: details().category ?? null,
          version: plan().version,
          license: details().license ?? null,
          api: details().api,
          published: published(),
          description: details().description,
          logo: logo(),
          icon: details().icon,
          mark: details().mark,
        }}
        source={source().id}
        checked
        switching={switching()}
      >
        <Button
          size="large"
          tone="primary"
          disabled={blocked()}
          aria-describedby={blocked() ? "if-problems" : undefined}
          aria-haspopup="dialog"
          data-action="install-plugin"
          onPress={() => setConfirming(true)}
        >
          {installActionLabel(plan().kind, plan().version)}…
        </Button>
        <span class={MP_STATELINE} data-state={plan().kind}>{replacedLine(plan().replaces, props.result.replacesOrigin)}</span>
      </SourceHero>

      <InstallProblems plan={plan()} />
      <PlanNotes plan={plan()} />

      <div class={MP_COLS}>
        <div class={MP_MAIN}>
          <InstallPermissions details={details()} plan={plan()} />
          <InstallPowers plan={plan()} />
          <DependenciesSection details={details()} workspace={slug()} workspaceName={wsName()} />
          <AddsSection details={details()} workspace={slug()} workspaceName={wsName()} />
        </div>
        <SourceDetails
          source={source()}
          plugin={plan().plugin}
          name={plan().name}
          version={plan().version}
          replaces={plan().replaces}
          api={details().api}
          license={details().license ?? null}
          workspace={slug()}
        />
      </div>

      <Show when={confirming()}>
        <InstallFlow
          confirm={{
            planId: props.result.planId,
            plan: plan(),
            from: { kind: "source", source: source(), replacesOrigin: props.result.replacesOrigin },
            permissions: details().permissions,
            workspace: { slug: slug(), name: wsName() },
          }}
          openPage={(plugin) => { navigate(storeHref(plugin, slug())); }}
          onExpired={expireSourceInstall}
          onCancel={() => setConfirming(false)}
          onFinished={finished}
        />
      </Show>
    </>
  );
}
