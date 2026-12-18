// A view of the shell a power plugin may replace or wrap (`ui.replace`, wiki: Plugin sandbox ›
// Changing the interface): `<Replaceable id="shell.statusBar">…</Replaceable>`. With no plugin drawing it, the shell's
// own view is drawn as it is, with no element around it. `replace`: the plugin's page view draws
// in its place. `wrap`: the page view draws, and the shell's own view is rendered into an element
// in the light DOM of the view's host (`ctx.original`), which a view with a shadow root places
// with a `<slot>`. When the plugin is switched off or removed, the shell's view comes back at once;
// when its view fails, the shell's view comes back under a thin failure line with Reload.

import { Match, Show, Switch, createMemo, createSignal, untrack, type JSX } from "solid-js";
import { Portal } from "solid-js/web";
import { replacementOf, type ActiveReplace, type ReplaceableId } from "../../plugins/takeover";
import { forgetViews } from "../../state/plugins";
import { activeTakeover } from "../../state/takeover";
import { PageView } from "./PageView";
import { ViewFailed } from "./ViewFailed";

export { REPLACEABLE_VIEWS, type ReplaceableId } from "../../plugins/takeover";

/** The page view's box, and the wrapped view's: they fill the place the shell's view had. */
const FILL = "flex min-block-0 min-inline-0 flex-[1_1_auto] flex-col";

/** Same replacement: a new plugins snapshot changing nothing of it keeps the view running. */
const sameReplace = (a: ActiveReplace | null, b: ActiveReplace | null) =>
  a === b || (a !== null && b !== null && a.plugin === b.plugin && a.view === b.view && a.mode === b.mode && a.shadow === b.shadow);

export function Replaceable(props: { id: ReplaceableId; children: JSX.Element }) {
  const replacement = createMemo(() => replacementOf(activeTakeover(), props.id), null, { equals: sameReplace });
  return (
    <Show when={replacement()} keyed fallback={props.children}>
      {(r) => <Replaced replacement={r} workspace={activeTakeover().workspace ?? ""}>{props.children}</Replaced>}
    </Show>
  );
}

/** The plugin's view in the shell's view's place; the shell's view again when it fails. */
function Replaced(props: { replacement: ActiveReplace; workspace: string; children: JSX.Element }) {
  const [failed, setFailed] = createSignal<string | null>(null);
  // The workspace the view was mounted in: a takeover read again for it keeps it running.
  const workspace = createMemo(() => props.workspace, "", { equals: (a, b) => a === b });
  // Fixed for this instance: Replaceable makes a new one for another replacement (`keyed`).
  const r = untrack(() => props.replacement);
  const reload = () => {
    forgetViews(workspace(), r.plugin);
    setFailed(null);
  };
  return (
    <Switch>
      <Match when={failed()}>
        {(reason) => (
          <>
            <ViewFailed pluginName={r.pluginName} plugin={r.plugin} view={r.view} reason={reason()} compact onReload={reload} />
            {props.children}
          </>
        )}
      </Match>
      <Match when={r.mode === "wrap"}>
        <Wrapped replacement={r} workspace={workspace()} onFailed={setFailed}>{props.children}</Wrapped>
      </Match>
      <Match when={true}>
        <PageView
          workspace={workspace()}
          plugin={r.plugin}
          pluginName={r.pluginName}
          path={r.view}
          viewId={r.target}
          slot="ui.replace"
          context={{ target: r.target }}
          shadow={r.shadow}
          onFailed={setFailed}
        />
      </Match>
    </Switch>
  );
}

/** A wrap: the shell's own view rendered into the element the plugin's view is handed. */
function Wrapped(props: { replacement: ActiveReplace; workspace: string; onFailed: (reason: string) => void; children: JSX.Element }) {
  const r = untrack(() => props.replacement);
  const original = document.createElement("div");
  original.className = FILL;
  original.dataset.original = r.target;
  return (
    <>
      <PageView
        workspace={props.workspace}
        plugin={r.plugin}
        pluginName={r.pluginName}
        path={r.view}
        viewId={r.target}
        slot="ui.replace"
        context={{ target: r.target }}
        shadow={r.shadow}
        original={original}
        onFailed={props.onFailed}
      />
      <Portal mount={original}>{props.children}</Portal>
    </>
  );
}
