// A plugin's store page, `/settings/marketplace/<plugin>?ws=<ws>` (mockup marketplace-plugin;
// wiki: Plugin anatomy › Store page): back link and breadcrumb, the header with its state and
// action, then the plugin's parts in a main column and its Details beside them (one column on a
// phone, the action under the name).
//
// The page is instance-wide: `plugin.details` takes no workspace. `?ws` picks the frame, the
// workspace whose state the header shows and that Add and Remove change (after a confirmation,
// PluginChangeDialog), and whose tab Open leads to. Update (UpdateAction) installs the update its
// source offers. The mockup's "Add to a workspace… ▾" menu of every workspace is not drawn.
//
// What the saved sources say of it (`plugin.remoteList`): its source's badge, "Also in" and "Also
// available from" under the header, the update its own source offers, and the Details rows its
// source owns (StoreSourceRows). Where it came from (`origin`) is read once, in `Loaded`, for the
// header and the Details.

import type { InstallOrigin } from "@bindings/InstallOrigin";
import type { PluginDetails } from "@bindings/PluginDetails";
import type { PluginOrigin } from "@bindings/PluginOrigin";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Match, Show, Switch, createMemo, onCleanup, onMount } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { formatDay } from "../../state/format";
import { currentLocale } from "../../state/locale";
import { marketItems } from "../../state/marketplace";
import { onExternalClick } from "../../state/external";
import { usePluginDetails } from "../../state/pluginDetails";
import { nameIn } from "../../state/pluginAdmin";
import { usePlugins } from "../../state/plugins";
import { followLink, marketplaceHref, pluginSettingsHref, searchParam, showAddedParam, workspaceHref } from "../../state/router";
import { safeHttpsUrl } from "../../state/storePage";
import { foundFacts, type RemoteFacts } from "../../state/marketRemote";
import { watchSources } from "../../state/pluginSources";
import { remoteOf, watchRemote } from "../../state/remotePlugins";
import { AlsoLines, StateExtras } from "./RemoteLines";
import { UpdateAction } from "./UpdateAction";
import { SourceValue, StoreSourceRows } from "./StoreSourceRows";
import { PluginChangeButton } from "./PluginChangeButton";
import { RequiredByNote } from "./RequiredByNote";
import { ProcessLine } from "./ProcessLine";
import { FailedReason } from "./FailedReason";
import { optionalPrograms } from "../../state/programs";
import { StorePrograms } from "./StorePrograms";
import { StoreUsage } from "./StoreUsage";
import { PluginLogo } from "./PluginLogo";
import { OriginBadge, ShadowNotice } from "./OriginBadge";
import { ReviewedMark } from "./ReviewedMark";
import { UninstallButton } from "./UninstallButton";
import { IF_PATH } from "./installLook";
import { storePageUnusable } from "../../state/unusable";
import { AboutSection, AddsSection, DependenciesSection, PermissionsSection } from "./StoreSections";
import { DetailsSection } from "./StoreDetails";
import { StoreCrumbs, type Crumb } from "./StoreCrumbs";
import { mp } from "./storeStrings";
import { RichText } from "./WithPart";
import { Badge, Button, ButtonLink, Glyph } from "../lib";
import { TOOL_LINK } from "../dock/look";
import { LOADING_LINE, NOTICE_BAD } from "../look";
import { BADGE_NON, SETTINGS_MAIN } from "./look";
import { MK_EMPTY } from "./marketLook";
import { MP_ACT, MP_BLOCKED, MP_BY, MP_COLS, MP_FACTS, MP_HERO, MP_ID, MP_LEGEND, MP_LEGEND_FILE, MP_MAIN, MP_NAME, MP_SEP, MP_SHORT, MP_STATELINE } from "./storeLook";

export function StorePage(props: { plugin: string; snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  // With the frame's workspace: its answer says how the programs stood there (Programs in <ws>).
  const details = usePluginDetails(() => props.plugin, slug);
  onCleanup(watchRemote());
  onCleanup(watchSources());
  // Back to the Marketplace with the search the page was opened from (`?q=`), if any, and its
  // view: this workspace's plugins (`?show=added`) or the whole Marketplace.
  const marketHref = () => marketplaceHref(slug(), searchParam(), showAddedParam());
  const backText = () => mp(showAddedParam() ? "back.added" : "back.marketplace");
  const trail = (): Crumb[] => {
    const whole = { label: mp("crumbs.marketplace"), href: marketplaceHref(slug(), searchParam()) };
    return showAddedParam() ? [whole, { label: mp("crumbs.added"), href: marketHref() }] : [whole];
  };

  let nav: HTMLDivElement | undefined;
  // Coming from a scrolled card grid: start at the top of the page.
  onMount(() => { nav?.scrollIntoView({ block: "start" }); });

  const crumbName = () => {
    const s = details.state();
    return s.status === "ready" ? s.details.name : props.plugin;
  };

  return (
    <div class={SETTINGS_MAIN} data-settings-page="marketplace-plugin" data-plugin={props.plugin}>
      <StoreCrumbs
        ref={(el) => { nav = el; }}
        workspace={slug()}
        back={{ label: mp(showAddedParam() ? "crumbs.added" : "crumbs.marketplace"), href: marketHref() }}
        trail={trail()}
        here={crumbName()}
      />

      <Switch>
        <Match when={details.state().status === "loading"}>
          <output class={LOADING_LINE}>{mp("loading")}</output>
        </Match>
        <Match when={(() => { const s = details.state(); return s.status === "error" ? s : null; })()}>
          {(err) => (
            <Switch>
              <Match when={err().failure === "not-found"}>
                <section class={MK_EMPTY} aria-labelledby="mp-nf-h" data-empty="plugin-not-found">
                  <h2 id="mp-nf-h">{mp("notFound.title", { plugin: props.plugin })}</h2>
                  <p class="text-sm text-muted">{mp("notFound.text")}</p>
                  <ButtonLink size="large" href={marketHref()} onPress={(e) => { followLink(e, marketHref()); }}>{backText()}</ButtonLink>
                </section>
              </Match>
              <Match when={err().failure === "refused"}>
                <div class={NOTICE_BAD} role="alert" data-view-error="plugin-refused">
                  <b>{mp("refused.lead")}</b> {err().message}{" "}
                  <a href={marketHref()} onClick={(e) => { followLink(e, marketHref()); }}>{backText()}</a>
                  {" "}<InvestigateError surface="install" area="Plugin page" message={`${mp("refused.lead")} ${err().message}`} plugin={props.plugin} details={{ Failure: "refused" }} />
                </div>
              </Match>
              <Match when={true}>
                <div class={NOTICE_BAD} role="alert" data-view-error="plugin-details">
                  {mp("failed", { message: err().message })}{" "}
                  <Button emphasis="low" onPress={() => { details.retry(); }}>{mp("retry")}</Button>
                  <InvestigateError surface="install" area="Plugin page" message={mp("failed", { message: err().message })} plugin={props.plugin} />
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

/** Where the plugin came from, read once for the header and the Details. */
interface OriginFacts {
  /** The plugins snapshot of the frame's workspace. */
  plugins: PluginsSnapshot | undefined;
  origin: PluginOrigin | undefined;
  /** How it was installed, when it was. */
  installed: InstallOrigin | null;
  /** The source it was installed from, when it was. */
  ownSource: string | null;
  /** What the sources say of it, as its card shows it. */
  remote: RemoteFacts | null;
}

function Loaded(props: { details: PluginDetails; snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  const wsName = () => props.snapshot.workspace.name;
  // Listed here (added or not): its `PluginView` says what it cannot start with in this workspace,
  // `noFolder` included, which `plugin.details` (no workspace) cannot (storePageUnusable).
  const plugins = usePlugins(slug);
  const view = () => {
    const snap = plugins().data;
    const id = props.details.id;
    return snap && Object.hasOwn(snap.plugins, id) ? (snap.plugins[id] ?? undefined) : undefined;
  };
  const unusable = createMemo(() => storePageUnusable(props.details.unusableHere, view()));
  /** Added to the frame's workspace: its programs as detected there and its usage are shown. */
  const added = () => (view()?.added ?? null) !== null;
  const origin = () => view()?.origin;
  const installed = () => {
    const o = origin();
    return o?.kind === "installed" ? o.origin : null;
  };
  const ownSource = () => {
    const o = installed();
    return o?.kind === "source" ? o.id : null;
  };
  const remote = createMemo(() => {
    const r = remoteOf(props.details.id);
    return r === null ? null : foundFacts(origin(), r);
  });
  const facts: OriginFacts = {
    get plugins() { return plugins().data; },
    get origin() { return origin(); },
    get installed() { return installed(); },
    get ownSource() { return ownSource(); },
    get remote() { return remote(); },
  };
  /** Installed from a file: its Details' Source row says so, with the path. */
  const filePath = () => {
    const o = installed();
    return o?.kind === "file" ? o.path : null;
  };
  return (
    <>
      <Header details={props.details} snapshot={props.snapshot} facts={facts} />
      <ShadowNotice origin={origin()} />
      <Show when={remote()}>{(r) => <AlsoLines remote={r()} ownSource={ownSource()} />}</Show>
      <p class={MP_LEGEND}>
        <Glyph name="file" />
        <span><RichText text={mp("legend")} values={{ name: props.details.name }} parts={{ file: () => <span class={MP_LEGEND_FILE}>plugin.json</span> }} /></span>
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
          local={filePath() === null && ownSource() === null}
          source={
            <Show when={filePath()} fallback={<Show when={ownSource()}>{(s) => <SourceValue source={s()} />}</Show>}>
              {(path) => <><OriginBadge origin={origin()} /> <span class={IF_PATH}>{path()}</span></>}
            </Show>
          }
          sourceRows={<StoreSourceRows origin={installed()} remote={remote()} plugin={{ id: props.details.id, name: props.details.name }} workspace={slug()} />}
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

function Header(props: { details: PluginDetails; snapshot: WorkspaceSnapshot; facts: OriginFacts }) {
  const slug = () => props.snapshot.workspace.slug;
  // Its state and tab come from the plugins snapshot of the workspace whose frame this is.
  const item = createMemo(() => marketItems(props.facts.plugins).find((i) => i.id === props.details.id) ?? null);
  const view = () => props.facts.plugins?.plugins[props.details.id];
  const openHref = () => {
    const tab = item()?.tab;
    return tab ? workspaceHref(slug(), null, tab) : null;
  };
  const publisherUrl = () => safeHttpsUrl(props.details.publisher?.url);
  const wsName = () => props.snapshot.workspace.name;
  const nameOf = (id: string) => nameIn(props.facts.plugins, id);
  const change = (mode: "add" | "remove") => ({
    mode,
    workspace: slug(),
    workspaceName: wsName(),
    plugin: props.details.id,
    name: props.details.name,
    nameOf,
  });
  /** When it was added here, as a date. */
  const addedAt = () => {
    const at = view()?.added?.addedAt;
    return typeof at === "number" ? formatDay(at, currentLocale()) : null;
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
                <RichText
                  text={mp("by")}
                  parts={{
                    publisher: () => (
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
                      </Show>
                    ),
                  }}
                />{" "}
              </>
            )}
          </Show>
          <Show when={props.facts.remote?.reviewed === true}><ReviewedMark /> </Show>
          <OriginBadge origin={props.facts.origin} />
        </span>
        <div class={MP_FACTS}>
          <Show when={props.details.category}>{(c) => <span class={BADGE_NON}>{c()}</span>}</Show>
          <span>{mp("version", { version: props.details.version })}</span>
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
                  aria-label={mp("open.label", { name: props.details.name })}
                  onPress={(e) => { followLink(e, href()); }}
                >
                  {mp("open")}
                </ButtonLink>
              )}
            </Show>
            {/* Its settings in this workspace (wiki: Plugin manifest, "The form"). */}
            <ButtonLink
              size="large"
              href={pluginSettingsHref(props.details.id, slug())}
              data-action="plugin-settings"
              aria-label={mp("settings.label", { name: props.details.name, workspace: wsName() })}
              onPress={(e) => { followLink(e, pluginSettingsHref(props.details.id, slug())); }}
            >
              {mp("settings")}
            </ButtonLink>
            <PluginChangeButton size="large" change={change("remove")} blockedBy={item()?.requiredBy} describedBy="mp-blocked" />
          </Match>
          <Match when={item()}>
            <PluginChangeButton size="large" tone="primary" change={change("add")} />
          </Match>
        </Switch>
        <UpdateAction plugin={props.details.id} name={props.details.name} workspace={{ slug: slug(), name: wsName() }} size="large" />
        <Show when={props.facts.origin?.kind === "installed"}>
          <UninstallButton plugin={props.details.id} name={props.details.name} version={props.details.version} workspace={slug()} />
        </Show>
        <span class={MP_STATELINE} data-state={stateWord(item())}>
          <Switch fallback={<span>{mp("state.unknown", { workspace: wsName() })}</span>}>
            <Match when={item()?.added && item()?.state === "failed"}>
              <Badge tone="success">{mp("state.added")}</Badge>
              <Badge tone="danger" title={item()?.error ?? undefined}>{mp("state.failedIn", { workspace: wsName() })}</Badge>
            </Match>
            <Match when={item()?.added}>
              <RichText text={mp("state.addedTo")} values={{ workspace: wsName() }} parts={{ added: () => <Badge tone="success">{mp("state.added")}</Badge> }} />
              <Show when={addedAt()}>{(d) => <span class="text-muted"> · {mp("state.since", { date: d() })}</span>}</Show>
              {/* Stopped for being idle is no failure: said beside, as the mockup's state line does. */}
              <Show when={(() => { const v = view(); return v?.state === "stopped-idle" ? v : undefined; })()}>
                {(v) => <> · <ProcessLine plugin={v()} workspace={slug()} idleMinutes={props.snapshot.workspace.settings.pluginIdleMinutes} /></>}
              </Show>
            </Match>
            <Match when={item()}>
              <span>{mp("state.notAdded", { workspace: wsName() })}</span>
            </Match>
          </Switch>
          <StateExtras plugin={props.details.id} remote={props.facts.remote} ownSource={props.facts.ownSource} badge={false} />
        </span>
        <Show when={item()?.added && (item()?.requiredBy.length ?? 0) > 0}>
          <RequiredByNote
            id="mp-blocked"
            class={MP_BLOCKED}
            by={item()?.requiredBy ?? []}
            workspace={slug()}
            query={searchParam()}
            nameOf={nameOf}
          />
        </Show>
      </div>
      {/* Its own line across the header: a long reason never narrows the name's column. */}
      <Show when={item()?.added && item()?.state === "failed"}>
        <FailedReason error={item()?.error} />
      </Show>
      <p class={MP_SHORT}>{props.details.description}</p>
    </header>
  );
}
