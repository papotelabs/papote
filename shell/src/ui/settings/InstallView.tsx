// The install view of a folder or a zip (mockup marketplace-install-file; wiki: Installing from a
// folder or a zip): built like a store page from `plugin.installPlan`'s `details`. The header has
// the "From a file" badge, the path picked, and the button of what installing would do (Install,
// Update to X, Reinstall, Downgrade to X), off while something blocks it; then what blocks it,
// the permissions with what is new marked, the dependencies, what it adds, and its Details.
//
// Install asks for the confirmation (InstallFlow: Install, or Install and add to the workspace, row
// 203 D14); once installed, the toast and the grants follow (state/installFlow.ts) and the view
// gives way to the plugin's store page. The plan expires `expiresInMs` after it arrived: the view then says so and
// offers to pick again (InstallPage). When a saved source offers the same plugin, a note says so
// with "Install from <source>…" (row 202 D4), which opens that source's install view.

import type { PluginInstallPlanResult } from "@bindings/PluginInstallPlanResult";
import type { PluginInstallResult } from "@bindings/PluginInstallResult";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Match, Show, Switch, createEffect, createMemo, createSignal, onCleanup } from "solid-js";
import { installActionLabel, type Picked } from "../../state/installStrings";
import { expiryLeftMs } from "../../state/installExpiry";
import { expireInstall } from "../../state/pluginInstall";
import { navigate, storeHref } from "../../state/router";
import { imageDataUrl } from "../../plugins/imageData";
import { Button, Glyph } from "../lib";
import { BADGE_NON } from "./look";
import { BADGE_FILE, IF_FROM, IF_PATH } from "./installLook";
import { AvailableFromNote } from "./InstallFromLink";
import { InstallFlow } from "./InstallFlow";
import { InstallDetails, InstallPermissions, InstallPowers, InstallProblems, PlanNotes } from "./InstallSections";
import { PluginLogo } from "./PluginLogo";
import { AddsSection, DependenciesSection } from "./StoreSections";
import { MP_ACT, MP_BY, MP_COLS, MP_FACTS, MP_HERO, MP_ID, MP_MAIN, MP_NAME, MP_SEP, MP_SHORT, MP_STATELINE } from "./storeLook";
import { ins, insAround } from "./installStrings";

export function InstallView(props: { result: PluginInstallPlanResult; path: string; picked: Picked; readAt: number; snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  const wsName = () => props.snapshot.workspace.name;
  const plan = () => props.result.plan;
  const details = () => props.result.details;
  const logo = createMemo(() => (props.result.logo ? imageDataUrl(props.result.logo) : null));
  const blocked = () => plan().problems.length > 0;
  const [confirming, setConfirming] = createSignal(false);
  const zipLine = () => insAround("view.fromZip", "path");
  const folderLine = () => insAround("view.fromFolder", "path");

  // The plan is dropped by the server `expiresInMs` after it answered: say so then, rather than at the press.
  createEffect(() => {
    const left = expiryLeftMs(props.result.expiresInMs, props.readAt, Date.now());
    if (left <= 0) return;
    const timer = setTimeout(expireInstall, left);
    onCleanup(() => { clearTimeout(timer); });
  });

  const installed = (result: PluginInstallResult) => {
    setConfirming(false);
    navigate(storeHref(result.plugin, slug()));
  };

  return (
    <>
      <header class={MP_HERO} aria-labelledby="mp-name" data-install-kind={plan().kind}>
        <PluginLogo plugin={plan().plugin} name={plan().name} logo={null} src={logo()} icon={details().icon} mark={details().mark} size="lg" />
        <div class={MP_ID}>
          <h1 id="mp-name" class={MP_NAME}>{plan().name}</h1>
          <span class={MP_BY}>
            <Show when={details().publisher}>{(p) => <>{ins("view.by", { publisher: p().name })} </>}</Show>
            <span class={BADGE_FILE} title={ins("view.fromFileTitle")} data-origin="file">
              <Glyph name="file" /> {ins("view.fromFile")}
            </span>
          </span>
          <div class={MP_FACTS}>
            <Show when={details().category}>{(c) => <span class={BADGE_NON}>{c()}</span>}</Show>
            <span>{ins("view.version", { version: plan().version })}</span>
            <Show when={details().license}>{(l) => <><span class={MP_SEP} aria-hidden="true">·</span><span>{l()}</span></>}</Show>
            <span class={MP_SEP} aria-hidden="true">·</span>
            <span>{ins("view.api", { api: details().api })}</span>
          </div>
        </div>
        <div class={MP_ACT}>
          <Button
            size="large"
            tone="primary"
            disabled={blocked()}
            aria-describedby={blocked() ? "if-problems" : undefined}
            data-action="install-plugin"
            onPress={() => setConfirming(true)}
          >
            {installActionLabel(plan().kind, plan().version)}
          </Button>
          <span class={MP_STATELINE} data-state={plan().kind}>
            <Switch>
              <Match when={plan().replaces === null}>{ins("view.notInstalled")}</Match>
              <Match when={plan().replaces}>
                {(r) => { const [before, after] = insAround("view.installed", "version"); return <>{before}<span class={BADGE_NON}>{r()}</span>{after}</>; }}
              </Match>
            </Switch>
          </span>
        </div>
        <p class={MP_SHORT}>{details().description}</p>
        <p class={IF_FROM} data-picked={props.picked}>
          <Show
            when={props.picked === "folder"}
            fallback={<><Glyph name="package" /> {zipLine()[0]}<span class={IF_PATH}>{props.path}</span>{zipLine()[1]}</>}
          >
            <Glyph name="folder" /> {folderLine()[0]}<span class={IF_PATH}>{props.path}</span>{folderLine()[1]}
          </Show>
        </p>
      </header>

      <InstallProblems plan={plan()} />
      <PlanNotes plan={plan()} />

      <div class={MP_COLS}>
        <div class={MP_MAIN}>
          <InstallPermissions details={details()} plan={plan()} />
          <InstallPowers plan={plan()} />
          <DependenciesSection details={details()} workspace={slug()} workspaceName={wsName()} />
          <AddsSection details={details()} workspace={slug()} workspaceName={wsName()} />
        </div>
        <InstallDetails details={details()} plan={plan()} path={props.path} picked={props.picked} readAt={props.readAt}>
          <AvailableFromNote plugin={plan().plugin} name={plan().name} workspace={slug()} />
        </InstallDetails>
      </div>

      <Show when={confirming()}>
        <InstallFlow
          confirm={{
            planId: props.result.planId,
            plan: plan(),
            from: { kind: "file", picked: props.picked },
            permissions: details().permissions,
            workspace: { slug: slug(), name: wsName() },
          }}
          onExpired={expireInstall}
          onCancel={() => setConfirming(false)}
          onFinished={installed}
        />
      </Show>
    </>
  );
}
