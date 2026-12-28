// A plugin's card: drawn by the plugin's `conversation.card` view for its kind, in a worker, from
// the card's `data`. While the view loads, when the plugin declares none, is gone or has failed,
// and when the view fails, the card's plain-text `fallback` shows instead. A card this shell
// cannot draw offers Copy text and Copy JSON on a right-click (cardMenus.ts). The view may
// `navigate` with a `route`, as a pane does (a button may open the end dialog through the
// shell key `end`); its `path` and `query` are a tab's alone and are ignored.

import type { Card } from "@bindings/Card";
import { cx } from "../lib/native";
import { Match, Show, Switch } from "solid-js";
import { unwrap } from "solid-js/store";
import { cardViewOf, usePlugins } from "../../state/plugins";
import { RemoteView } from "../plugins/RemoteView";
import { goToRoute } from "../plugins/viewHelpers";
import { REQ } from "./look";
import { LinkedText } from "../links/LinkedText";
import { BADGE_PLUG } from "../look";
import { Glyph } from "../lib";
import { PluginLogo } from "../settings/PluginLogo";
import { CardHead, CardIcon } from "./parts";
import { cardBadge, cw } from "./cardWords";
import { contextMenu } from "../lib/contextMenu";
import { copyText } from "../lib/textMenu";
import { fallbackCardEntries } from "./cardMenus";

export function PluginCardView(props: { card: Card; workspace: string }) {
  const plugins = usePlugins(() => props.workspace);
  // `Object.hasOwn`: the owner comes from the card, so `constructor` must not find a function.
  const plugin = () => {
    const snap = plugins().data;
    return snap && Object.hasOwn(snap.plugins, props.card.owner) ? snap.plugins[props.card.owner] : undefined;
  };
  const view = () => {
    const p = plugin();
    return p && p.state !== "failed" ? cardViewOf(plugins().data, props.card.owner, props.card.kind) : null;
  };
  // Its display name; the id only while the workspace's plugins load (or once it is gone).
  const name = () => plugin()?.name ?? props.card.owner;
  const fallback = () => <p class="plugin-card-fallback m-0 text-xs whitespace-pre-wrap [overflow-wrap:anywhere]" data-fallback="true"><LinkedText text={props.card.fallback || "A card this plugin no longer draws."} /></p>;

  // The head every card has (parts.tsx CardHead): the plugin's own tile and name, then the badge
  // and Explain's "?" in the row, so the frame draws no "?" beside the card and it keeps its width.
  return (
    <fieldset
      class="overflow-hidden rounded-md border border-border bg-surface text-sm shadow-[0_1px_2px_rgb(40_30_10/0.04)] m-0 min-inline-0 p-0" aria-label={cw("plugin.label", { plugin: name() })}>
      <CardHead
        bar
        icon={<PluginLogo plugin={props.card.owner} name={name()} logo={plugin()?.logo} icon={plugin()?.icon} mark={plugin()?.mark} size="sm" />}
        badge={cw("badge.plugin")}
        badgeClass={BADGE_PLUG}
      >
        <b>{name()}</b>
      </CardHead>
      <div class="flex flex-col gap-2 px-3 py-2">
        <Switch fallback={fallback()}>
          <Match when={view()}>
            {(path) => (
              <RemoteView
                workspace={props.workspace}
                plugin={props.card.owner}
                pluginName={name()}
                path={path()}
                viewId={props.card.kind}
                slot="conversation.card"
                // The card's data is fixed once shown; the worker gets a plain copy.
                context={{
                  id: props.card.id,
                  kind: props.card.kind,
                  data: structuredClone(unwrap(props.card.data) ?? null),
                }}
                onNavigate={goToRoute}
                label={props.card.fallback || cw("plugin.label", { plugin: name() })}
                pending={fallback()}
                failed={fallback()}
              />
            )}
          </Match>
        </Switch>
        <Show when={plugin()?.state === "failed"}>
          <p class="text-xs text-muted">{name()} has failed; its card shows as text until it is reloaded.</p>
        </Show>
      </div>
    </fieldset>
  );
}

/** A core kind this version does not draw: its fallback text and where it came from. */
export function FallbackCard(props: { card: Card }) {
  const core = () => props.card.owner === "papote";
  // What it is in words, never its kind's id: a plugin's, outside any workspace, cannot be named.
  const badge = () => (core() ? cardBadge(props.card.kind) : cw("badge.plugin"));
  return (
    <fieldset
      ref={(el) => { contextMenu(el, () => fallbackCardEntries(props.card, (t) => { void copyText(t); })); }}
      class={cx(REQ, "min-inline-0")}
      aria-label={badge()}
      data-fallback="true"
    >
      <CardHead icon={<CardIcon><Glyph name="puzzle" /></CardIcon>} badge={badge()} badgeClass={core() ? undefined : BADGE_PLUG}>
        {/* As a plugin card's fallback: `[[…]]` in the text becomes a chip in both. */}
        <LinkedText text={props.card.fallback || "A card this version of Papote cannot draw."} />
      </CardHead>
    </fieldset>
  );
}
