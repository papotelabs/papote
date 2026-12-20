// A plugin's card: drawn by the plugin's `conversation.card` view for its kind, in a worker, from
// the card's `data`. While the view loads, when the plugin declares none, is gone or has failed,
// and when the view fails, the card's plain-text `fallback` shows instead. A card this shell
// cannot draw offers Copy text and Copy JSON on a right-click (cardMenus.ts). The view may
// `navigate` with a `route`, as a pane does (Git's finish card opens the end dialog through the
// shell key `end`); its `path` and `query` are a tab's alone and are ignored.

import type { Card } from "@bindings/Card";
import { cx } from "../lib/native";
import { Match, Show, Switch } from "solid-js";
import { unwrap } from "solid-js/store";
import { cardViewOf, usePlugins } from "../../state/plugins";
import { RemoteView } from "../plugins/RemoteView";
import { goToRoute } from "../plugins/viewHelpers";
import { REQ, REQ_TITLE } from "./look";
import { EXPLAIN_IN_ROW, ExplainHere } from "../ExplainButton";
import { LinkedText } from "../links/LinkedText";
import { BADGE_CORE, BADGE_PLUG, PLUG_ICO } from "../look";
import { Glyph } from "../lib";
import { contextMenu } from "../lib/contextMenu";
import { copyText } from "../lib/textMenu";
import { fallbackCardEntries } from "./cardMenus";
import { InlineEnd } from "../dock/EndDialog";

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
  const name = () => plugin()?.name ?? props.card.owner;
  const fallback = () => <p class="plugin-card-fallback m-0 text-xs whitespace-pre-wrap [overflow-wrap:anywhere]" data-fallback="true"><LinkedText text={props.card.fallback || "A card this plugin no longer draws."} /></p>;

  return (
    <fieldset
      class="overflow-hidden rounded-md border border-border bg-surface text-sm shadow-[0_1px_2px_rgb(40_30_10/0.04)] m-0 min-inline-0 p-0" aria-label={`${props.card.kind} card from ${name()}`}>
      <div class="flex flex-wrap items-center gap-2 border-be border-border bg-bg px-3 py-2">
        <span class={PLUG_ICO} aria-hidden="true"><Glyph name="puzzle" /></span>
        <span class="flex-1" />
        <span class={BADGE_PLUG}>{props.card.kind} card · {name()}</span>
      </div>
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
                label={props.card.fallback || `${props.card.kind} card`}
                pending={fallback()}
                failed={fallback()}
              />
            )}
          </Match>
        </Switch>
        <Show when={plugin()?.state === "failed"}>
          <p class="text-xs text-muted">{name()} has failed; its card shows as text until it is reloaded.</p>
        </Show>
        {/* The end form a button of this card opened (Git's finish card): here, not in a dialog. */}
        <InlineEnd card={props.card.id} />
      </div>
    </fieldset>
  );
}

/** A core kind this version does not draw: its fallback text and where it came from. */
export function FallbackCard(props: { card: Card }) {
  return (
    <fieldset
      ref={(el) => { contextMenu(el, () => fallbackCardEntries(props.card, (t) => { void copyText(t); })); }}
      class={cx(REQ, "min-inline-0")}
      aria-label={`Card: ${props.card.kind}`}
      data-fallback="true"
    >
      <div class={REQ_TITLE}>
        <span class={PLUG_ICO} aria-hidden="true"><Glyph name="puzzle" /></span>
        {/* As a plugin card's fallback: `[[…]]` in the text becomes a chip in both. */}
        <span><LinkedText text={props.card.fallback || "A card this version of Papote cannot draw."} /></span>
        <span class="flex-1" />
        <span class={BADGE_CORE}>{props.card.kind} · {props.card.owner}</span>
        <ExplainHere class={EXPLAIN_IN_ROW} />
      </div>
    </fieldset>
  );
}
