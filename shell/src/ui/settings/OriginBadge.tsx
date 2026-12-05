// Where a plugin comes from, as its card and store page show it (wiki: Installing from a folder or
// a zip, "Trust"): "local" for a local folder's plugin, "From a file" (dashed: no source or
// publisher vouches for it) for one installed from a folder or a zip. A local plugin that hides an
// installed one of the same id says so under it (ShadowNotice). One installed from a saved source
// shows that source's badge (SourceBadge).

import type { PluginOrigin } from "@bindings/PluginOrigin";
import { Match, Show, Switch } from "solid-js";
import { originLabel, originTitle, shadowText } from "../../state/installStrings";
import { Glyph } from "../lib";
import { BADGE_NON } from "./look";
import { BADGE_FILE, IF_NOTE } from "./installLook";
import { SourceBadge } from "./SourceBadge";

const LOCAL_TITLE = "Read from the plugin folder on this computer; plugins are not signed yet";

/** `origin` absent reads as local (an older server, the shell's fixtures). */
export function OriginBadge(props: { origin: PluginOrigin | undefined }) {
  const installed = () => {
    const o = props.origin;
    return o?.kind === "installed" ? o.origin : null;
  };
  return (
    <Switch fallback={<span class={BADGE_NON} title={LOCAL_TITLE} data-origin="local">local</span>}>
      <Match when={(() => { const o = installed(); return o?.kind === "file" ? o : null; })()}>
        {(o) => (
          <span class={BADGE_FILE} title={originTitle(o())} data-origin="file">
            <Glyph name="file" /> {originLabel(o())}
          </span>
        )}
      </Match>
      <Match when={(() => { const o = installed(); return o?.kind === "source" ? o : null; })()}>
        {(o) => <SourceBadge source={o().id} />}
      </Match>
      <Match when={installed()}>
        {(o) => <span class={BADGE_NON} title={originTitle(o())} data-origin={o().kind}>{originLabel(o())}</span>}
      </Match>
    </Switch>
  );
}

/** "A local copy is running instead of the installed 1.2.0", for a local plugin that hides one. */
export function ShadowNotice(props: { origin: PluginOrigin | undefined; id?: string }) {
  const shadows = () => {
    const o = props.origin;
    return o?.kind === "local" ? o.shadows : null;
  };
  return (
    <Show when={shadows()}>
      {(s) => (
        <p class={IF_NOTE} role="note" id={props.id} data-shadows={s().version}>
          <Glyph name="info" />
          <span>{shadowText(s().version)}</span>
        </p>
      )}
    </Show>
  );
}
