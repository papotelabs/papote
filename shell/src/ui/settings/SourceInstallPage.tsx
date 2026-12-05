// Settings › Marketplace › Install from a source, `/settings/marketplace/install/<source>/<plugin>?ws=<ws>`
// (wiki: Updates and distribution › Installing from a source; mockup marketplace-install-source):
// the back link and breadcrumb, then, as `plugin.sourcePlan` downloads and checks the package, the
// header from the listing with "Downloading…" (no progress is sent); once read, the install view
// (SourceInstallView); or why it was refused, with Try again. The address names the source and
// the plugin, never a plan: opening it downloads afresh, and leaving it drops the plan shown.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Match, Show, Switch, createEffect, createMemo, on, onCleanup, untrack } from "solid-js";
import { sourceName } from "../../state/marketRemote";
import { sourcesState, watchSources } from "../../state/pluginSources";
import { remoteOf, useRemoteLogo, watchRemote } from "../../state/remotePlugins";
import { followLink, marketplaceHref, settingsHref } from "../../state/router";
import type { SourcePlugin } from "../../state/routes";
import { DEFAULT_CATEGORY } from "../../state/settingsCategories";
import { forgetSourceInstall, isFor, isSourceProblem, prepareSourceInstall, shouldAskAgain, sourceInstallState } from "../../state/sourceInstall";
import { replacedLine, sx } from "../../state/sourceInstallStrings";
import { Button, ButtonLink } from "../lib";
import { TOOL_LINK } from "../dock/look";
import { SETTINGS_MAIN } from "./look";
import { IF_ACTS } from "./installLook";
import { Downloading, SourceHero, SourceRefused } from "./SourceInstallParts";
import { SourceInstallView } from "./SourceInstallView";
import { MP_CRUMB_HERE, MP_CRUMB_LINK, MP_CRUMB_NEXT, MP_CRUMBS, MP_NAV, MP_STATELINE } from "./storeLook";

export function SourceInstallPage(props: { from: SourcePlugin; snapshot: WorkspaceSnapshot }) {
  onCleanup(watchRemote());
  onCleanup(watchSources());
  // Leaving the view drops the plan shown; the server drops its package when it expires.
  onCleanup(forgetSourceInstall);
  const from = createMemo(() => ({ source: props.from.source, plugin: props.from.plugin }), undefined, {
    equals: (a, b) => a.source === b.source && a.plugin === b.plugin,
  });
  createEffect(on(from, (f) => { void prepareSourceInstall(f); }));

  const slug = () => props.snapshot.workspace.slug;
  const marketHref = () => marketplaceHref(slug());
  const source = () => sourceName(from().source, sourcesState.sources);
  /** The plugin as this source lists it (another source's card for the same id is not this page's). */
  const listed = createMemo(() => {
    const r = remoteOf(from().plugin);
    if (r === null) return null;
    if (r.source === from().source) return { r, version: r.version, published: r.published, hasLogo: r.hasLogo };
    const offer = r.offers.find((o) => o.source === from().source);
    return offer === undefined ? null : { r, version: offer.version, published: null, hasLogo: false };
  });
  const logo = useRemoteLogo(() => {
    const l = listed();
    return l === null ? null : { source: from().source, plugin: from().plugin, version: l.version, hasLogo: l.hasLogo };
  });
  const logoSrc = () => { const l = logo(); return l.status === "ready" ? l.url : null; };
  const state = () => { const s = sourceInstallState(); return isFor(s, from()) ? s : null; };
  const ready = () => { const s = state(); return s?.status === "ready" ? s : null; };
  const refused = () => { const s = state(); return s?.status === "refused" ? s : null; };
  /** Its name: the package's once read, the listing's before, else its id. */
  const name = () => ready()?.result.plan.name ?? listed()?.r.name ?? from().plugin;

  // Try again downloads afresh: `plugin.sourcePlan` re-checks a source recorded with a problem
  // itself (D19). A background check that finds the source healthy again asks too.
  const sourceView = () => sourcesState.sources.find((s) => s.id === from().source) ?? null;
  const retry = () => { void prepareSourceInstall(from()); };
  createEffect(
    on(
      () => sourceView()?.state ?? null,
      (now, prev) => {
        const s = untrack(refused);
        const becameHealthy = now === "ok" && prev !== undefined && prev !== "ok";
        if (shouldAskAgain(s !== null && isSourceProblem(s.refusal), becameHealthy)) void prepareSourceInstall(from());
      },
    ),
  );

  return (
    <div
      class={SETTINGS_MAIN}
      data-settings-page="marketplace-install-source"
      data-source={from().source}
      data-plugin={from().plugin}
      data-install-state={state()?.status ?? "downloading"}
    >
      <div class={MP_NAV}>
        <a class={TOOL_LINK} href={marketHref()} data-action="back-to-marketplace" onClick={(e) => { followLink(e, marketHref()); }}>
          ‹ Marketplace
        </a>
        <nav aria-label="Breadcrumb">
          <ol class={MP_CRUMBS}>
            <li><a class={MP_CRUMB_LINK} href={settingsHref(DEFAULT_CATEGORY, slug())} onClick={(e) => { followLink(e, settingsHref(DEFAULT_CATEGORY, slug())); }}>Settings</a></li>
            <li class={MP_CRUMB_NEXT}><a class={MP_CRUMB_LINK} href={marketHref()} onClick={(e) => { followLink(e, marketHref()); }}>Marketplace</a></li>
            <li class={MP_CRUMB_NEXT}><span class={MP_CRUMB_HERE} aria-current="page">{sx("page.crumb", { name: name(), source: source() })}</span></li>
          </ol>
        </nav>
      </div>

      <Switch>
        <Match when={ready()}>
          {(s) => <SourceInstallView result={s().result} snapshot={props.snapshot} />}
        </Match>
        <Match when={refused()}>
          {(s) => (
            <SourceRefused name={name()} source={from().source} refusal={s().refusal} unknownSource={s().unknownSource} message={s().message}>
              <div class={IF_ACTS}>
                <ButtonLink size="large" href={marketHref()} onPress={(e) => { followLink(e, marketHref()); }}>{sx("page.back")}</ButtonLink>
                <Show when={!s().unknownSource}>
                  <Button size="large" tone="primary" data-action="retry-download" onPress={retry}>
                    {sx("err.retry")}
                  </Button>
                </Show>
              </div>
            </SourceRefused>
          )}
        </Match>
        <Match when={true}>
          <SourceHero
            facts={{
              plugin: from().plugin,
              name: name(),
              publisher: listed()?.r.publisher ?? null,
              category: listed()?.r.category ?? null,
              version: listed()?.version ?? null,
              license: null,
              api: null,
              published: listed()?.published ?? null,
              description: listed()?.r.description ?? null,
              logo: logoSrc(),
            }}
            source={from().source}
            checked={false}
            switching={false}
          >
            <Button size="large" tone="primary" disabled data-action="install-plugin">{sx("dl.button")}</Button>
            <span class={MP_STATELINE} data-state="downloading">{replacedLine(listed()?.r.installed?.version ?? null, listed()?.r.installed?.origin ?? null)}</span>
          </SourceHero>
          <Downloading name={name()} version={listed()?.version ?? null} source={from().source} />
        </Match>
      </Switch>
    </div>
  );
}
