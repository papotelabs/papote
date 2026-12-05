// A plugin's Usage section on its store page (mockup generic/marketplace-plugin.html, #mp-use-h;
// wiki: Plugin sandbox › Usage counts): what Papote counted for it in the workspace over 24 h,
// 7 days or all kept (`activity.usage`): network, proxy, programs, secrets, files, refusals and
// failures, with bytes, and a link to the Activity pane filtered to it. Only for a plugin added
// to the workspace. The mockup's per-tile detail ("gh · 310 KB of output", "1 host") is not in
// the totals, so each tile says its bytes.

import type { UsageWindow } from "@bindings/UsageWindow";
import { For, Match, Switch, createResource, createSignal } from "solid-js";
import { activityHref } from "../../state/bellLinks";
import { messageOf } from "../../state/client";
import { followLink } from "../../state/router";
import { currentLocale } from "../../state/locale";
import { pl } from "../../state/pluginLifeStrings";
import { USAGE_WINDOWS, anyUsage, loadUsage, usageTiles } from "../../state/usage";
import { Button, Glyph, Segmented } from "../lib";
import { TOOL_LINK } from "../dock/look";
import { LOADING_LINE } from "../look";
import { SX_TILE, SX_TILE_B, SX_TILE_K, SX_TILE_V, SX_TILES, SX_USE_FOOT, SX_USE_HEAD } from "../secrets/look";
import { MP_SEC } from "./storeLook";

const WINDOW_LABEL = { "24h": "use.24h", "7d": "use.7d", all: "use.all" } as const;

export function StoreUsage(props: { plugin: string; name: string; workspace: string; workspaceName: string }) {
  const [window, setWindow] = createSignal<UsageWindow>("24h");
  const [usage, { refetch }] = createResource(
    () => ({ workspace: props.workspace, plugin: props.plugin, window: window() }),
    (k) => loadUsage(k.workspace, k.plugin, k.window),
  );
  const tiles = () => (usage.state === "ready" ? usageTiles(usage(), currentLocale()) : []);
  const href = () => activityHref(props.workspace, props.plugin);
  return (
    <section class={MP_SEC} aria-labelledby="mp-use-h" data-part="usage">
      <div class={SX_USE_HEAD}>
        <h2 id="mp-use-h">
          {pl("use.h")} <span class="text-xs font-normal text-muted">{pl("use.lede", { workspace: props.workspaceName, plugin: props.name })}</span>
        </h2>
        <Segmented
          label={pl("use.window")}
          value={window()}
          options={USAGE_WINDOWS.map((w) => ({ value: w, label: pl(WINDOW_LABEL[w]) }))}
          data-field="usage-window"
          onChange={(v) => { if (v === "24h" || v === "7d" || v === "all") setWindow(v); }}
        />
      </div>
      <Switch>
        <Match when={usage.error !== undefined && usage.state === "errored"}>
          <p class="m-0 text-xs text-bad-text" role="alert">
            {pl("use.failed", { message: messageOf(usage.error) })}{" "}
            <Button emphasis="low" onPress={() => void refetch()}>{pl("use.retry")}</Button>
          </p>
        </Match>
        <Match when={usage.state !== "ready" && usage.state !== "refreshing"}>
          <output class={LOADING_LINE}>{pl("use.loading")}</output>
        </Match>
        <Match when={true}>
          <div class={SX_TILES} aria-busy={usage.loading ? "true" : undefined} data-usage-window={window()}>
            <For each={tiles()}>
              {(t) => (
                <div class={SX_TILE} data-tone={t.bad ? "bad" : undefined} data-usage={t.key}>
                  <span class={SX_TILE_K}><Glyph name={t.icon} /> {t.label}</span>
                  <span class={SX_TILE_V}>{new Intl.NumberFormat(currentLocale()).format(t.count)}</span>
                  <span class={SX_TILE_B}>{t.bytes}</span>
                </div>
              )}
            </For>
          </div>
          <Switch>
            <Match when={usage.state === "ready" && !anyUsage(usage())}>
              <p class="m-0 text-xs text-muted">{pl("use.empty")}</p>
            </Match>
          </Switch>
        </Match>
      </Switch>
      <div class={SX_USE_FOOT}>
        <span class="flex-[1_1_20rem]">{pl("use.note")}</span>
        <a
          class={TOOL_LINK}
          href={href()}
          data-action="usage-activity"
          onClick={(e) => { followLink(e, href()); }}
        >
          {pl("use.activity", { plugin: props.name })}
        </a>
      </div>
    </section>
  );
}
