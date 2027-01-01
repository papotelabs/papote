// A plugin's Usage section on its store page (mockup generic/marketplace-plugin.html, #mp-use-h;
// wiki: Plugin sandbox › Usage counts): what Papote counted for it in the workspace over 24 h,
// 7 days or all kept (`activity.usage`): network, proxy, programs, secrets, files, refusals and
// failures, with bytes, and a link to the Activity pane filtered to it. Only for a plugin added
// to the workspace. The mockup's per-tile detail ("gh · 310 KB of output", "1 host") is not in
// the totals, so each tile says its bytes.

import type { UsageWindow } from "@bindings/UsageWindow";
import { For, Match, Switch, createResource } from "solid-js";
import { keptRead, keptSignal } from "../../state/kept";
import { InvestigateError } from "../InvestigateButton";
import { activityHref } from "../../state/bellLinks";
import { messageOf } from "../../state/client";
import { followLink } from "../../state/router";
import { currentLocale } from "../../state/locale";
import { pl } from "../../state/pluginLifeStrings";
import { USAGE_WINDOWS, anyUsage, loadUsage, usageTiles } from "../../state/usage";
import { Button, Glyph, Segmented } from "../lib";
import { TOOL_LINK } from "../dock/look";
import { LOADING_LINE } from "../look";
import { MP_SEC, MP_TILE, MP_TILE_B, MP_TILE_K, MP_TILE_V, MP_TILES, MP_USE_FOOT, MP_USE_HEAD } from "./storeLook";

const WINDOW_LABEL = { "24h": "use.24h", "7d": "use.7d", all: "use.all" } as const;
/** The span the tiles count over, kept on this machine for every plugin's page. */
const usageSpan = keptSignal<UsageWindow>("settings.store.usageSpan", "24h", keptRead.oneOf(["24h", "7d", "all"]));

export function StoreUsage(props: { plugin: string; name: string; workspace: string; workspaceName: string }) {
  const [span, setSpan] = usageSpan;
  const [usage, { refetch }] = createResource(
    () => ({ workspace: props.workspace, plugin: props.plugin, window: span() }),
    (k) => loadUsage(k.workspace, k.plugin, k.window),
  );
  // While another window loads (`refreshing`), the last tiles stay until the new ones arrive.
  const tiles = () => {
    const shown = usage.state === "ready" || usage.state === "refreshing" ? usage.latest : undefined;
    return shown === undefined ? [] : usageTiles(shown, currentLocale());
  };
  const href = () => activityHref(props.workspace, props.plugin);
  return (
    <section class={MP_SEC} aria-labelledby="mp-use-h" data-part="usage">
      <div class={MP_USE_HEAD}>
        <h2 id="mp-use-h">
          {pl("use.h")} <span class="text-xs font-normal text-muted">{pl("use.lede", { workspace: props.workspaceName, plugin: props.name })}</span>
        </h2>
        <Segmented
          label={pl("use.window")}
          value={span()}
          options={USAGE_WINDOWS.map((w) => ({ value: w, label: pl(WINDOW_LABEL[w]) }))}
          data-field="usage-window"
          onChange={(v) => { if (v === "24h" || v === "7d" || v === "all") setSpan(v); }}
        />
      </div>
      <Switch>
        <Match when={usage.error !== undefined && usage.state === "errored"}>
          <p class="m-0 text-xs text-bad-text" role="alert">
            {pl("use.failed", { message: messageOf(usage.error) })}{" "}
            <Button emphasis="low" onPress={() => void refetch()}>{pl("use.retry")}</Button>
            <InvestigateError surface="install" area="Plugin page: usage" message={pl("use.failed", { message: messageOf(usage.error) })} />
          </p>
        </Match>
        <Match when={usage.state !== "ready" && usage.state !== "refreshing"}>
          <output class={LOADING_LINE}>{pl("use.loading")}</output>
        </Match>
        <Match when={true}>
          <div class={MP_TILES} aria-busy={usage.loading ? "true" : undefined} data-usage-window={span()}>
            <For each={tiles()}>
              {(t) => (
                <div class={MP_TILE} data-tone={t.bad ? "bad" : undefined} data-usage={t.key}>
                  <span class={MP_TILE_K}><Glyph name={t.icon} /> {t.label}</span>
                  <span class={MP_TILE_V}>{new Intl.NumberFormat(currentLocale()).format(t.count)}</span>
                  <span class={MP_TILE_B}>{t.bytes}</span>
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
      <div class={MP_USE_FOOT}>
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
