// Status items plugins lend (`shell.status`): a handler's value drawn by the shell (icon, text,
// tone, tooltip, link), or a view drawn in a worker. A failed plugin shows its error with Reload.
// An item with `area: "header"` or `"workspace"` is drawn in the top bar instead (Topbar.tsx), with the same parts.
// Right-click: the plugin's settings page; a failed plugin's adds Reload (frameMenus.ts).
// A view may `navigate` to a route (a pane's rule); its open popovers and menus close when the
// address moves. A top-bar item's view hears the bar's size class, the status bar's `compact`; one
// that fails there is retried once, then is a warning icon with a menu (barFailure.ts).

import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { StatusValue } from "@bindings/StatusValue";
import { For, Match, Show, Switch, createMemo, onCleanup } from "solid-js";
import { pluginList, statusItems, workFacts, type PluginStatus, type StatusPlace } from "../../state/plugins";
import { followLink, navigate, pluginSettingsHref } from "../../state/router";
import { statusLinkRoute } from "../../state/statusLink";
import { Button, Glyph, LucideIcon } from "../lib";
import { contextMenu } from "../lib/contextMenu";
import { cx } from "../lib/native";
import { failedPluginEntries, statusEntries } from "../frame/frameMenus";
import { HEADER_ITEM, HEADER_VIEW, PLUGIN_ITEM, STATUS_VIEW, TOP_BAR } from "../frame/statusLook";
import { pl } from "../../state/pluginLifeStrings";
import { SX_IDLE_ITEM } from "../secrets/look";
import { BAR_RESERVE, barReserveStyle, keepDrawnWidth } from "./barReserve";
import { createPluginReload } from "./pluginReload";
import { RemoteView } from "./RemoteView";
import { goToRoute } from "./viewHelpers";

/** The items whose `when` holds; each keeps its view while it stays shown (keyed by plugin and index). */
export function PluginStatusItems(props: { workspace: string; snapshot: PluginsSnapshot | undefined; place: StatusPlace }) {
  const items = createMemo(() => statusItems(props.snapshot, props.place, workFacts(props.snapshot)));
  const keyOf = (e: PluginStatus) => `${e.plugin.id}
${e.index}`;
  const keys = createMemo(() => items().map(keyOf), [], { equals: (a, b) => a.length === b.length && a.every((k, i) => k === b[i]) });
  return (
    <For each={keys()}>
      {(key) => (
        <Show when={items().find((e) => keyOf(e) === key)}>
          {(entry) => <StatusItem workspace={props.workspace} entry={entry()} place={props.place} />}
        </Show>
      )}
    </For>
  );
}

/** Declares an item's right-click menu: its plugin's settings page in this workspace. */
function pluginSettingsMenu(el: HTMLElement, workspace: string, plugin: () => PluginView): void {
  contextMenu(el, () => {
    const p = plugin();
    return statusEntries({ kind: "plugin", name: p.name }, () => { navigate(pluginSettingsHref(p.id, workspace)); });
  });
}

/** A top-bar item measures the bar: the room the bar has, not the item's own width, says whether it is a phone. */
const barOf = (frame: HTMLElement): Element | null => frame.closest(TOP_BAR);

/** The item's looks, by tone, for where it is drawn. */
const lookOf = (header: boolean) => (header ? HEADER_ITEM : PLUGIN_ITEM);

function StatusItem(props: { workspace: string; entry: PluginStatus; place: StatusPlace }) {
  // A workspace item sits in the top bar too: it has the header's looks.
  const header = () => props.place === "header" || props.place === "workspace";
  const area = () => (props.place === "header" || props.place === "workspace" ? props.place : "status");
  const plugin = () => props.entry.plugin;
  const item = () => props.entry.item;
  const title = () => item().title ?? item().id;
  const key = () => `${plugin().id}.${item().id}`;
  // A plugin stopped for being idle keeps its items, in the muted colour, with a "not running" hint;
  // they come back as they were once it runs again (decided 2026-11-20).
  const idle = () => plugin().state === "stopped-idle";
  return (
    <span
      ref={(el) => { pluginSettingsMenu(el, props.workspace, plugin); }}
      class={idle() ? cx("inline-flex items-center", SX_IDLE_ITEM) : "contents"}
      data-plugin-idle={idle() ? "" : undefined}
    >
    <Switch>
      <Match when={item().view}>
        {(path) => (
          <span
            ref={(el) => { if (header()) onCleanup(keepDrawnWidth(el, key())); }}
            class={cx(lookOf(header()).neutral, header() ? cx(HEADER_VIEW, BAR_RESERVE) : STATUS_VIEW)}
            style={header() ? barReserveStyle(key()) : undefined}
            data-from={`Lent by ${plugin().name}`}
            data-status={key()}
            data-area={area()}
          >
            <RemoteView
              workspace={props.workspace}
              plugin={plugin().id}
              pluginName={plugin().name}
              path={path()}
              viewId={item().id}
              slot="shell.status"
              context={{ id: item().id }}
              label={title()}
              pending={<span class="text-muted" data-bar-pending="">{title()}</span>}
              compact
              inBar={header()}
              sizeFrom={header() ? barOf : undefined}
              onNavigate={goToRoute}
              closeOnNavigate
            />
          </span>
        )}
      </Match>
      <Match when={item().value}>
        {(value) => <ValueItem value={value()} plugin={plugin()} statusKey={key()} title={title()} header={header()} />}
      </Match>
      <Match when={true}>
        {/* No value yet: its plain title, for as long as its plugin has not given one (it may not have
            started: minutes). Busy only while the plugin starts. */}
        <span class={lookOf(header()).neutral} data-from={`Lent by ${plugin().name}`} data-status={key()} aria-busy={plugin().state === "starting" ? "true" : undefined}>
          <LucideIcon name={item().icon} /> <span class="text-muted">{title()}</span>
        </span>
      </Match>
    </Switch>
    <Show when={idle()}>
      <span class="sr-only">{pl("status.notRunning", { plugin: plugin().name })}</span>
    </Show>
    </span>
  );
}

function ValueItem(props: { value: StatusValue; plugin: PluginView; statusKey: string; title: string; header: boolean }) {
  const from = () => (props.value.tooltip ? `${props.value.tooltip} · ${props.plugin.name}` : `Lent by ${props.plugin.name}`);
  // Only an in-app route is followed (row 114); a refused link leaves the item without one.
  const route = () => statusLinkRoute(props.value.link);
  const inner = () => (
    <>
      <LucideIcon name={props.value.icon ?? null} />
      <span>{props.value.text}</span>
      <span class="sr-only">{` (${props.title}, lent by ${props.plugin.name}${tooltipSuffix(props.value.tooltip)})`}</span>
    </>
  );
  return (
    <Show
      when={route()}
      fallback={
        <span class={lookOf(props.header)[props.value.tone]} data-from={from()} data-status={props.statusKey}>
          {inner()}
        </span>
      }
    >
      {(href) => (
        <a
          class={lookOf(props.header)[props.value.tone]}
          href={href()}
          data-from={from()}
          data-status={props.statusKey}
          onClick={(e) => { followLink(e, href()); }}
        >
          {inner()}
        </a>
      )}
    </Show>
  );
}

/** One item per failed plugin: what failed, the reason on hover, and Reload. */
export function FailedPlugins(props: { workspace: string; snapshot: PluginsSnapshot | undefined }) {
  const failed = () => pluginList(props.snapshot).filter((p) => p.state === "failed");
  return <For each={failed()}>{(plugin) => <FailedPlugin workspace={props.workspace} plugin={plugin} />}</For>;
}

function FailedPlugin(props: { workspace: string; plugin: PluginView }) {
  const { busy, error, reload } = createPluginReload(() => props.workspace, () => props.plugin.id);
  const reason = () => error() ?? props.plugin.error ?? "It stopped.";
  return (
    <span
      ref={(el) => {
        contextMenu(el, () => failedPluginEntries(props.plugin.name, {
          reload: () => void reload(),
          busy: busy(),
          settings: () => { navigate(pluginSettingsHref(props.plugin.id, props.workspace)); },
        }));
      }}
      class={PLUGIN_ITEM.danger}
      data-plugin-failed={props.plugin.id}
      data-from={reason()}
      role="alert"
    >
      <Glyph name="triangle-alert" /> {props.plugin.name} failed
      <span class="sr-only">: {reason()}</span>
      <Button tone="danger" class="ms-1 px-[0.4rem]! py-0!" disabled={busy()} data-action="reload-plugin" onPress={() => void reload()}>
        Reload
      </Button>
    </span>
  );
}

/** `: tooltip` after a lent item's accessible name, when it has a tooltip. */
function tooltipSuffix(tooltip: string | undefined): string {
  return tooltip ? `: ${tooltip}` : "";
}
