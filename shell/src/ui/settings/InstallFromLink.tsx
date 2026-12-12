// "Install from <source>…" (row 202 D4; wiki: Updates and distribution › Priority, shadowing and
// the card): the link to a source's install view for one plugin, where the person switches a file
// install to the source or picks another source than the one that wins by priority. And the file
// install view's note (mockup marketplace-install-file's `.if-note`): "Also available from
// <source> <version>. It never replaces this copy on its own…", with that link.

import { Show, onCleanup } from "solid-js";
import { sourceName } from "../../state/marketRemote";
import { sourcesState, watchSources } from "../../state/pluginSources";
import { remoteOf, watchRemote } from "../../state/remotePlugins";
import { followLink, sourceInstallHref } from "../../state/router";
import { six } from "../../state/sourceInstallStrings";
import { Glyph } from "../lib";
import { TOOL_LINK } from "../dock/look";
import { IF_NOTE } from "./installLook";

export function InstallFromLink(props: { source: string; plugin: string; name: string; workspace: string }) {
  const href = () => sourceInstallHref({ source: props.source, plugin: props.plugin }, props.workspace);
  const source = () => sourceName(props.source, sourcesState.sources);
  return (
    <a
      class={TOOL_LINK}
      href={href()}
      aria-label={six("link.installFromLabel", { name: props.name, source: source() })}
      data-action="install-from-source"
      data-source={props.source}
      onClick={(e) => { followLink(e, href()); }}
    >
      {six("link.installFrom", { source: source() })}
    </a>
  );
}

/** The note of a file's install view when a saved source offers the same plugin; nothing else. */
export function AvailableFromNote(props: { plugin: string; name: string; workspace: string }) {
  onCleanup(watchRemote());
  onCleanup(watchSources());
  /** The offer that wins by priority, unless only a source with a problem still lists it. */
  const offer = () => {
    const r = remoteOf(props.plugin);
    return r === null || r.stale ? null : { source: r.source, version: r.version };
  };
  return (
    <Show when={offer()}>
      {(o) => (
        <p class={IF_NOTE} role="note" data-note="available-from" data-source={o().source}>
          <Glyph name="package" />
          <span>
            <b>{six("note.availableFrom", { source: sourceName(o().source, sourcesState.sources), version: o().version })}</b>{" "}
            {six("note.availableFromRest")}{" "}
            <InstallFromLink source={o().source} plugin={props.plugin} name={props.name} workspace={props.workspace} />{" "}
            {six("note.switches")}
          </span>
        </p>
      )}
    </Show>
  );
}
