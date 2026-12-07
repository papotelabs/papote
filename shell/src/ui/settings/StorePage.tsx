// A plugin's store page, `/settings/marketplace/<plugin>?ws=<ws>` (mockup marketplace-plugin;
// wiki: Plugin anatomy › Store page): back link and breadcrumb, the header with its state and
// action, then the plugin's parts in a main column and its Details beside them (one column on a
// phone, the action under the name).
//
// The page is instance-wide: `plugin.details` takes no workspace. `?ws` picks the frame, the
// workspace whose state the header shows and that Add and Remove change (after a confirmation,
// PluginChangeDialog), and whose tab Open leads to. Updating has no backend: Update is drawn
// disabled, with why. The mockup's "Add to a workspace… ▾" menu of every workspace is not drawn.
//
// What the saved sources say of it (`plugin.remoteList`): its source's badge, "Also in" and "Also
// available from" under the header, the update its own source offers (Update stays off until step
// 10), and the Details rows its source owns (StoreSourceRows).

import type { PluginDetails } from "@bindings/PluginDetails";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Match, Show, Switch, createMemo, onCleanup, onMount } from "solid-js";
import { marketItems } from "../../state/marketplace";
import { onExternalClick } from "../../state/external";
import { usePluginDetails } from "../../state/pluginDetails";
import { nameIn } from "../../state/pluginAdmin";
import { usePlugins } from "../../state/plugins";
import { followLink, marketplaceHref, pluginSettingsHref, searchParam, settingsHref, showAddedParam, workspaceHref } from "../../state/router";
import { safeHttpsUrl } from "../../state/storePage";
import { foundFacts } from "../../state/marketRemote";
import { watchSources } from "../../state/pluginSources";
import { remoteOf, watchRemote } from "../../state/remotePlugins";
import { AlsoLines, StateExtras } from "./RemoteLines";
import { UpdateAction } from "./UpdateAction";
import { SourceValue, StoreSourceRows } from "./StoreSourceRows";
import { DEFAULT_CATEGORY } from "../../state/settingsCategories";
import { PluginChangeButton } from "./PluginChangeButton";
import { RequiredByNote } from "./RequiredByNote";
import { ProcessLine } from "./ProcessLine";
import { optionalPrograms } from "../../state/programs";
import { StorePrograms } from "./StorePrograms";
import { StoreUsage } from "./StoreUsage";
import { PluginLogo } from "./PluginLogo";
import { OriginBadge, ShadowNotice } from "./OriginBadge";
import { UninstallButton } from "./UninstallButton";
import { IF_PATH } from "./installLook";
import { storePageUnusable } from "../../state/unusable";
import { AboutSection, AddsSection, DependenciesSection, DetailsSection, PermissionsSection } from "./StoreSections";
import { Badge, Button, ButtonLink, Glyph } from "../lib";
import { TOOL_LINK } from "../dock/look";
import { LOADING_LINE, NOTICE_BAD } from "../look";
import { BADGE_NON, SETTINGS_MAIN } from "./look";
import { MK_EMPTY } from "./marketLook";
import {
  MP_ACT,
  MP_BLOCKED,
  MP_BY,
  MP_COLS,
  MP_CRUMB_HERE,
  MP_CRUMB_LINK,
  MP_CRUMB_NEXT,
  MP_CRUMBS,
  MP_FACTS,
  MP_HERO,
  MP_ID,
  MP_LEGEND,
  MP_LEGEND_FILE,
  MP_MAIN,
  MP_NAME,
  MP_NAV,
  MP_SEP,
  MP_SHORT,
  MP_STATELINE,
} from "./storeLook";


export function StorePage(props: { plugin: string; snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  // With the frame's workspace: its answer says how the programs stood there (Programs in <ws>).
  const details = usePluginDetails(() => props.plugin, slug);
  onCleanup(watchRemote());
  onCleanup(watchSources());
  // Back to the Marketplace with the search the page was opened from (`?q=`), if any, and its
  // view: this workspace's plugins (`?show=added`) or the whole Marketplace.
  const marketHref = () => marketplaceHref(slug(), searchParam(), showAddedParam());
  const wholeHref = () => marketplaceHref(slug(), searchParam());
  const backLabel = () => (showAddedParam() ? "This workspace's plugins" : "Marketplace");
  const backText = () => (showAddedParam() ? "Back to this workspace's plugins" : "Back to the Marketplace");

  let nav: HTMLDivElement | undefined;
  // Coming from a scrolled card grid: start at the top of the page.
  onMount(() => { nav?.scrollIntoView({ block: "start" }); });

  const crumbName = () => {
    const s = details.state();
    return s.status === "ready" ? s.details.name : props.plugin;
  };

  return (
    <div class={SETTINGS_MAIN} data-settings-page="marketplace-plugin" data-plugin={props.plugin}>
      <div class={MP_NAV} ref={nav}>
        <a class={TOOL_LINK} href={marketHref()} data-action="back-to-marketplace" onClick={(e) => { followLink(e, marketHref()); }}>
          ‹ {backLabel()}
        </a>
        <nav aria-label="Breadcrumb">
          <ol class={MP_CRUMBS}>
            <li>
              <a class={MP_CRUMB_LINK} href={settingsHref(DEFAULT_CATEGORY, slug())} onClick={(e) => { followLink(e, settingsHref(DEFAULT_CATEGORY, slug())); }}>Settings</a>
            </li>
            <li class={MP_CRUMB_NEXT}><a class={MP_CRUMB_LINK} href={wholeHref()} onClick={(e) => { followLink(e, wholeHref()); }}>Marketplace</a></li>
            <Show when={showAddedParam()}>
              <li class={MP_CRUMB_NEXT}><a class={MP_CRUMB_LINK} href={marketHref()} onClick={(e) => { followLink(e, marketHref()); }}>This workspace's plugins</a></li>
            </Show>
            <li class={MP_CRUMB_NEXT}><span class={MP_CRUMB_HERE} aria-current="page">{crumbName()}</span></li>
          </ol>
        </nav>
      </div>

      <Switch>
        <Match when={details.state().status === "loading"}>
          <output class={LOADING_LINE}>Loading the plugin…</output>
        </Match>
        <Match when={(() => { const s = details.state(); return s.status === "error" ? s : null; })()}>
          {(err) => (
            <Switch>
              <Match when={err().failure === "not-found"}>
                <section class={MK_EMPTY} aria-labelledby="mp-nf-h" data-empty="plugin-not-found">
                  <h2 id="mp-nf-h">No plugin “{props.plugin}”</h2>
                  <p class="text-sm text-muted">No plugin with this id was found in the plugin folder when Papote started.</p>
                  <ButtonLink size="large" href={marketHref()} onPress={(e) => { followLink(e, marketHref()); }}>{backText()}</ButtonLink>
                </section>
              </Match>
              <Match when={err().failure === "refused"}>
                <div class={NOTICE_BAD} role="alert" data-view-error="plugin-refused">
                  <b>Its plugin.json was refused, so it is not loaded.</b> {err().message}{" "}
                  <a href={marketHref()} onClick={(e) => { followLink(e, marketHref()); }}>{backText()}</a>
                </div>
              </Match>
              <Match when={true}>
                <div class={NOTICE_BAD} role="alert" data-view-error="plugin-details">
                  This plugin could not be shown: {err().message}{" "}
                  <Button emphasis="low" onPress={() => { details.retry(); }}>Try again</Button>
                </div>
              </Match>
            </Switch>
          )}
        </Match>
        <Match when={(() => { const s = details.state(); return s.status === "ready" ? s.details : null; })()}>
          {(d) => <Loaded details={d()} snapshot={props.snapshot} />}
        </Match>
      </Switch>
    </div>
  );
}

function Loaded(props: { details: PluginDetails; snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  const wsName = () => props.snapshot.workspace.name;
  // Listed here (added or not): its `PluginView` says what it cannot start with in this workspace,
  // `noFolder` included, which `plugin.details` (no workspace) cannot (storePageUnusable).
  const plugins = usePlugins(slug);
  const unusable = createMemo(() => {
    const snap = plugins().data;
    const id = props.details.id;
    const view = snap && Object.hasOwn(snap.plugins, id) ? (snap.plugins[id] ?? undefined) : undefined;
    return storePageUnusable(props.details.unusableHere, view);
  });
  /** Added to the frame's workspace: its programs as detected there and its usage are shown. */
  const added = () => (plugins().data?.plugins[props.details.id]?.added ?? null) !== null;
  const origin = () => plugins().data?.plugins[props.details.id]?.origin;
  /** Installed from a file: its Details' Source row says so, with the path. */
  const fileOrigin = () => {
    const o = origin();
    return o?.kind === "installed" && o.origin.kind === "file" ? o.origin : null;
  };
  const installOrigin = () => {
    const o = origin();
    return o?.kind === "installed" ? o.origin : null;
  };
  /** What the sources say of it, as its card shows it. */
  const remote = createMemo(() => {
    const r = remoteOf(props.details.id);
    return r === null ? null : foundFacts(origin(), r);
  });
  const ownSource = () => {
    const o = installOrigin();
    return o?.kind === "source" ? o.id : null;
  };
  const sourceCell = () => {
    const f = fileOrigin();
    if (f !== null) return <><OriginBadge origin={origin()} /> <span class={IF_PATH}>{f.path}</span></>;
    const s = ownSource();
    return s !== null ? <SourceValue source={s} /> : undefined;
  };
  return (
    <>
      <Header details={props.details} snapshot={props.snapshot} />
      <ShadowNotice origin={origin()} />
      <Show when={remote()}>{(r) => <AlsoLines remote={r()} ownSource={ownSource()} />}</Show>
      <p class={MP_LEGEND}>
        <Glyph name="file" />
        <span>Everything on this page comes from {props.details.name}'s <span class={MP_LEGEND_FILE}>plugin.json</span>.</span>
      </p>
      <div class={MP_COLS}>
        <div class={MP_MAIN}>
          <AboutSection details={props.details} workspace={slug()} workspaceName={wsName()} />
          <DependenciesSection details={props.details} workspace={slug()} workspaceName={wsName()} />
          <AddsSection details={props.details} workspace={slug()} workspaceName={wsName()} />
          <PermissionsSection details={props.details} workspace={slug()} workspaceName={wsName()} unusable={unusable()}>
            <Show when={added() && props.details.permissions.programs.always.length + props.details.permissions.programs.detect.length > 0}>
              <StorePrograms plugin={props.details.id} workspace={slug()} workspaceName={wsName()} checks={props.details.programChecks} optional={optionalPrograms(props.details.permissions.programs)} />
            </Show>
          </PermissionsSection>
          <Show when={added()}>
            <StoreUsage plugin={props.details.id} name={props.details.name} workspace={slug()} workspaceName={wsName()} />
          </Show>
        </div>
        <DetailsSection
          details={props.details}
          workspace={slug()}
          workspaceName={wsName()}
          source={sourceCell()}
          sourceRows={<StoreSourceRows origin={installOrigin()} remote={remote()} plugin={{ id: props.details.id, name: props.details.name }} workspace={slug()} />}
        />
      </div>
    </>
  );
}

/** The plugin's state in this workspace, for `data-state`: its own state when added, else available or unknown. */
function stateWord(item: { added: boolean; state?: string } | null): string | undefined {
  if (item === null) return "unknown";
  return item.added ? item.state : "available";
}

function Header(props: { details: PluginDetails; snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  // Its state and tab come from the plugins snapshot of the workspace whose frame this is.
  const plugins = usePlugins(slug);
  const item = createMemo(() => marketItems(plugins().data).find((i) => i.id === props.details.id) ?? null);
  const openHref = () => {
    const tab = item()?.tab;
    return tab ? workspaceHref(slug(), null, tab) : null;
  };
  const publisherUrl = () => safeHttpsUrl(props.details.publisher?.url);
  const wsName = () => props.snapshot.workspace.name;
  const change = (mode: "add" | "remove") => ({
    mode,
    workspace: slug(),
    workspaceName: wsName(),
    plugin: props.details.id,
    name: props.details.name,
    nameOf: (id: string) => nameIn(plugins().data, id),
  });
  const origin = () => plugins().data?.plugins[props.details.id]?.origin;
  const ownSource = () => {
    const o = origin();
    return o?.kind === "installed" && o.origin.kind === "source" ? o.origin.id : null;
  };
  /** What the sources say of it: the update its own source offers, a stale source. */
  const remote = createMemo(() => {
    const r = remoteOf(props.details.id);
    return r === null ? null : foundFacts(origin(), r);
  });
  /** When it was added here, as a date. */
  const addedAt = () => {
    const at = plugins().data?.plugins[props.details.id]?.added?.addedAt;
    return typeof at === "number" ? new Date(at).toLocaleDateString(undefined, { dateStyle: "medium" }) : null;
  };
  return (
    <header class={MP_HERO} aria-labelledby="mp-name">
      <PluginLogo plugin={props.details.id} name={props.details.name} logo={props.details.logo} icon={props.details.icon} mark={props.details.mark} size="lg" />
      <div class={MP_ID}>
        <h1 id="mp-name" class={MP_NAME}>{props.details.name}</h1>
        <span class={MP_BY}>
        <Show when={props.details.publisher}>
          {(p) => (
            <>
              by{" "}
              <Show when={publisherUrl()} fallback={<span>{p().name}</span>}>
                {(href) => (
                  <a
                    class={TOOL_LINK}
                    href={href()}
                    target="_blank"
                    rel="noopener noreferrer"
                    title={href()}
                    data-link="publisher"
                    onClick={(e) => { onExternalClick(e, href()); }}
                    onAuxClick={(e) => { onExternalClick(e, href()); }}
                  >
                    {p().name}
                  </a>
                )}
              </Show>{" "}
            </>
          )}
        </Show>
          <OriginBadge origin={origin()} />
        </span>
        <div class={MP_FACTS}>
          <Show when={props.details.category}>{(c) => <span class={BADGE_NON}>{c()}</span>}</Show>
          <span>v{props.details.version}</span>
          <Show when={props.details.license}>{(l) => <><span class={MP_SEP} aria-hidden="true">·</span><span>{l()}</span></>}</Show>
        </div>
      </div>
      <div class={MP_ACT} data-added={item()?.added ? "true" : "false"}>
        <Switch>
          <Match when={item()?.added}>
            <Show when={openHref()}>
              {(href) => (
                <ButtonLink
                  size="large"
                  tone="primary"
                  href={href()}
                  data-action="open-plugin"
                  aria-label={`Open ${props.details.name}`}
                  onPress={(e) => { followLink(e, href()); }}
                >
                  Open
                </ButtonLink>
              )}
            </Show>
            {/* Its settings in this workspace (wiki: Plugin manifest, "The form"). */}
            <ButtonLink
              size="large"
              href={pluginSettingsHref(props.details.id, slug())}
              data-action="plugin-settings"
              aria-label={`Settings of ${props.details.name} in ${wsName()}`}
              onPress={(e) => { followLink(e, pluginSettingsHref(props.details.id, slug())); }}
            >
              Settings
            </ButtonLink>
            <PluginChangeButton size="large" change={change("remove")} blockedBy={item()?.requiredBy} describedBy="mp-blocked" />
          </Match>
          <Match when={item()}>
            <PluginChangeButton size="large" tone="primary" change={change("add")} />
          </Match>
        </Switch>
        <UpdateAction plugin={props.details.id} name={props.details.name} workspace={{ slug: slug(), name: wsName() }} size="large" />
        <Show when={origin()?.kind === "installed"}>
          <UninstallButton plugin={props.details.id} name={props.details.name} version={props.details.version} workspace={slug()} />
        </Show>
        <span class={MP_STATELINE} data-state={stateWord(item())}>
          <Switch fallback={<span>State unknown in {wsName()}</span>}>
            <Match when={item()?.added && item()?.state === "failed"}>
              <Badge tone="success">✓ Added</Badge>
              <Badge tone="danger" title={item()?.error ?? undefined}>failed in {wsName()}</Badge>
            </Match>
            <Match when={item()?.added}>
              <Badge tone="success">✓ Added</Badge> to {wsName()}
              <Show when={addedAt()}>{(d) => <span class="text-muted"> · since {d()}</span>}</Show>
              {/* Stopped for being idle is no failure: said beside, as the mockup's state line does. */}
              <Show when={(() => { const v = plugins().data?.plugins[props.details.id]; return v?.state === "stopped-idle" ? v : undefined; })()}>
                {(v) => <> · <ProcessLine plugin={v()} workspace={slug()} idleMinutes={props.snapshot.workspace.settings.pluginIdleMinutes} /></>}
              </Show>
            </Match>
            <Match when={item()}>
              <span>Not added to {wsName()}</span>
            </Match>
          </Switch>
          <StateExtras plugin={props.details.id} remote={remote()} ownSource={ownSource()} badge={false} />
        </span>
        <Show when={item()?.added && (item()?.requiredBy.length ?? 0) > 0}>
          <RequiredByNote
            id="mp-blocked"
            class={MP_BLOCKED}
            by={item()?.requiredBy ?? []}
            workspace={slug()}
            query={searchParam()}
            nameOf={(id) => nameIn(plugins().data, id)}
          />
        </Show>
      </div>
      <p class={MP_SHORT}>{props.details.description}</p>
    </header>
  );
}
