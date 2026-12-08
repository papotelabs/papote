// Power plugins' style sheets (`ui.styles`, wiki: Plugin sandbox › Changing the interface): one
// `<style data-plugin-style="<plugin>:<path>">` per active file at the end of `document.head`,
// after the app's own, its text from `plugin.view` like a view's source. Removed as soon as the
// plugin is no longer active; read again when the plugin is. The window's policy allows it
// (`style-src 'self' 'unsafe-inline'`). Mounted once, in App.

import { For, createEffect, createMemo, onCleanup, untrack } from "solid-js";
import type { ActiveFile } from "../../plugins/takeover";
import { reasonOf } from "../../plugins/runtimeErrors";
import { loadUiFile, reloadsOf } from "../../state/plugins";
import { activeTakeover } from "../../state/takeover";

const sameFiles = (a: readonly ActiveFile[], b: readonly ActiveFile[]) => JSON.stringify(a) === JSON.stringify(b);

export function PluginStyles() {
  const workspace = () => activeTakeover().workspace;
  const styles = createMemo(() => activeTakeover().styles, [], { equals: sameFiles });
  return <For each={styles()}>{(style) => <PluginStyle workspace={workspace() ?? ""} style={style} />}</For>;
}

function PluginStyle(props: { workspace: string; style: ActiveFile }) {
  // One element per file: <For> makes a new one for another file.
  const s = untrack(() => props.style);
  const el = document.createElement("style");
  el.dataset.pluginStyle = `${s.plugin}:${s.path}`;
  document.head.append(el);
  onCleanup(() => { el.remove(); });
  createEffect(() => {
    reloadsOf(s.plugin);
    let gone = false;
    onCleanup(() => { gone = true; });
    loadUiFile(props.workspace, s.plugin, s.path).then(
      (text) => { if (!gone) el.textContent = text; },
      (error: unknown) => { if (!gone) console.warn(`Papote could not load ${s.pluginName}'s style sheet ${s.path}: ${reasonOf(error)}`); },
    );
  });
  return null;
}
