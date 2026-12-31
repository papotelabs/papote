// The status bar: Papote's own items, then what plugins lend on each side (`shell.status`), and
// a failed plugin's error with Reload; at its end, while Do not disturb holds, "Do not disturb until
// HH:MM" (the moon alone on a phone), leading to it in Settings › Notifications, then the background
// tray (BackgroundTray.tsx): what Papote and the plugins do that no screen shows. An item with a
// settings page has it in its right-click menu (frameMenus.ts). Power plugins' views placed at
// `statusBar.left` and `statusBar.right` (InjectPlace) are at its two ends.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { Show } from "solid-js";
import { useBackgroundTray } from "../../state/background";
import { bg } from "../../state/backgroundStrings";
import { connection } from "../../state/client";
import { pluginList, usePlugins } from "../../state/plugins";
import { conversationParam, followLink, navigate, settingsHref } from "../../state/router";
import { formatTime as clockTime } from "../../state/format";
import { nt } from "../../state/notificationStrings";
import { kindOf } from "../../state/outside";
import { capUnitOf } from "../../state/planCost";
import { dndUntilNow } from "../../state/notifications";
import { Glyph } from "../lib";
import { contextMenu } from "../lib/contextMenu";
import { InjectPlace } from "../plugins/InjectPlace";
import { FailedPlugins, PluginStatusItems } from "../plugins/StatusItems";
import { capStatusText } from "../settings/turnCapText";
import { BackgroundTray } from "./BackgroundTray";
import { connectionLabel } from "./connectionText";
import { statusEntries } from "./frameMenus";
import { DND_ITEM, OWN_ITEM, STATUS_BAR } from "./statusLook";
import { providerDot, providerLabel, shownModel } from "../../state/pame";
import { choices } from "../../state/choices";
import { provDot } from "../dock/look";

export function StatusBar(props: { snapshot: WorkspaceSnapshot }) {
  const slug = () => props.snapshot.workspace.slug;
  const plugins = usePlugins(slug);
  const settings = () => props.snapshot.workspace.settings;
  // As a plugin's status item with a link: the item opens where the value is set, the card ringed.
  const capHref = () => `${settingsHref("workspace/limits", slug())}#per-turn-cap`;
  const open = () => {
    const id = conversationParam();
    // `Object.hasOwn`: the id comes from the address, so `?c=toString` must not find a function.
    const all = props.snapshot.conversations;
    return id !== null && Object.hasOwn(all, id) ? all[id] : undefined;
  };
  // The cost cap's unit follows the open conversation's provider; both while none is open or it is not known.
  const capUnit = () => {
    const c = open() ?? undefined;
    return capUnitOf(c, c !== undefined && kindOf(choices.options, c.provider) === "api");
  };
  const connected = () => connection.status().kind === "ready";
  // The background tray: this workspace's activities and those of none; unknown while not connected.
  const tray = useBackgroundTray(slug);
  const pluginName = (id: string) => pluginList(plugins().data).find((p) => p.id === id)?.name;
  const trayProblem = () => {
    if (!connected()) return bg("pop.offline");
    const error = tray.error();
    return error === null ? null : bg("pop.error", { error });
  };
  return (
    <footer class={STATUS_BAR} aria-label="Status bar">
      <InjectPlace place="statusBar.left" />
      <span class={OWN_ITEM} data-from="Papote: the backend" data-status="connection">
        <span class={connected() ? "block-[7px] inline-[7px] rounded-[50%] bg-run" : "block-[7px] inline-[7px] rounded-[50%] bg-need"} aria-hidden="true" />
        {connectionLabel(connection.status())}
      </span>
      <a
        ref={(el) => { contextMenu(el, () => statusEntries({ kind: "workspace" }, () => { navigate(capHref()); })); }}
        class={OWN_ITEM}
        href={capHref()}
        data-from="Papote: Settings › Workspace › Limits"
        data-status="turn-cap"
        onClick={(e) => { followLink(e, capHref()); }}
      >
        {capStatusText(settings(), capUnit())}
        <span class="sr-only"> (Papote: Settings › Workspace › Limits)</span>
      </a>
      <PluginStatusItems workspace={slug()} snapshot={plugins().data} place="left" />
      <FailedPlugins workspace={slug()} snapshot={plugins().data} />
      <span class="flex-1" aria-hidden="true" />
      <PluginStatusItems workspace={slug()} snapshot={plugins().data} place="right" />
      <Show when={open()}>
        {(c) => (
          <span class={OWN_ITEM} data-from="Papote: the open conversation's model" data-status="model">
            <span class={provDot(providerDot(c().provider))} aria-hidden="true" /> {providerLabel(choices.options, c().provider)} · {shownModel(choices.options, c())}
          </span>
        )}
      </Show>
      <Show when={dndUntilNow()}>
        {(until) => {
          const href = () => `${settingsHref("papote/notifications", slug())}#notifications-dnd`;
          return (
            <a
              ref={(el) => { contextMenu(el, () => statusEntries({ kind: "notifications" }, () => { navigate(href()); })); }}
              class={DND_ITEM}
              href={href()}
              data-from="Papote: notifications"
              data-status="dnd"
              aria-label={nt("dnd.open", { time: clockTime(until()) })}
              onClick={(e) => { followLink(e, href()); }}
            >
              <Glyph name="moon" />
              <span class="max-regular:sr-only">{nt("dnd.until", { time: clockTime(until()) })}</span>
            </a>
          );
        }}
      </Show>
      <BackgroundTray activities={connected() ? tray.activities() : []} pluginName={pluginName} problem={trayProblem()} />
      <InjectPlace place="statusBar.right" />
    </footer>
  );
}
