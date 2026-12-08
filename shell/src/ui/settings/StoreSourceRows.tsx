// A store page's Details rows that the plugin's source owns, not its `plugin.json` (mockup
// marketplace-plugin: Source, Signature, Published, Updates, Also in): for a plugin installed from
// a saved source, its key's fingerprint as recorded at install and the badge it grants, when its
// listed version was published, that it updates from that source only; for one installed from a
// file, that no source updates it and which one offers it too (row 202 D4). Each offer has its
// "Install from <source>…" (InstallFromLink), the source's install view for this plugin.

import type { InstallOrigin } from "@bindings/InstallOrigin";
import { For, Show } from "solid-js";
import type { RemoteFacts } from "../../state/marketRemote";
import { sourceName } from "../../state/marketRemote";
import { mx } from "../../state/marketStrings";
import { sourcesState } from "../../state/pluginSources";
import { offerFor } from "../../state/pluginUpdates";
import { formatDay } from "../../state/format";
import { currentLocale } from "../../state/locale";
import { Glyph } from "../lib";
import { NMETA } from "../look";
import { MK_FP } from "./marketLook";
import { InstallFromLink } from "./InstallFromLink";
import { SourceBadge } from "./SourceBadge";
import { MP_DD, MP_DL_ROW, MP_DT } from "./storeLook";

/** The Source row's value for a plugin installed from a saved source: its name and badge. */
export function SourceValue(props: { source: string }) {
  return <>{sourceName(props.source, sourcesState.sources)} <SourceBadge source={props.source} /></>;
}

export function StoreSourceRows(props: {
  origin: InstallOrigin | null;
  remote: RemoteFacts | null;
  /** The plugin and the page's workspace, for the "Install from <source>…" links. */
  plugin: { id: string; name: string };
  workspace: string;
}) {
  const own = () => (props.origin?.kind === "source" ? props.origin : null);
  const name = (id: string) => sourceName(id, sourcesState.sources);
  /** The listed version's date, when it is the installed plugin's own source that lists it. */
  const published = () => {
    const r = props.remote;
    const o = own();
    return r !== null && o !== null && r.source === o.id && r.published !== null ? r.published : null;
  };
  return (
    <>
      <Show when={own()}>
        {(o) => (
          <>
            <div class={MP_DL_ROW} data-part="signature">
              <dt class={MP_DT}>{mx("store.signature")}</dt>
              <dd class={MP_DD}>
                <Glyph name="key" /> <span class={MK_FP} title={o().keyFingerprint}>{mx("store.signatureKey", { source: name(o().id), fingerprint: o().keyFingerprint })}</span>
              </dd>
            </div>
            <Show when={published()}>
              {(at) => (
                <div class={MP_DL_ROW} data-part="published">
                  <dt class={MP_DT}>{mx("store.published")}</dt>
                  <dd class={MP_DD}>{formatDay(at(), currentLocale())}</dd>
                </div>
              )}
            </Show>
            <div class={MP_DL_ROW} data-part="updates">
              <dt class={MP_DT}>{mx("store.updates")}</dt>
              <dd class={MP_DD}>
                {mx("store.updatesFrom", { source: name(o().id) })}
                <Show when={offerFor(props.plugin.id)}>{(o) => <span class={NMETA}> · {mx("card.update", { version: o().offered })}</span>}</Show>
              </dd>
            </div>
          </>
        )}
      </Show>
      <Show when={props.origin?.kind === "file"}>
        <div class={MP_DL_ROW} data-part="updates">
          <dt class={MP_DT}>{mx("store.updates")}</dt>
          <dd class={MP_DD}>{mx("store.updatesFile")}</dd>
        </div>
      </Show>
      <Show when={props.remote !== null && props.remote.also.length > 0 ? props.remote : null}>
        {(r) => (
          <div class={MP_DL_ROW} data-part="also-in">
            <dt class={MP_DT}>{mx("store.alsoIn")}</dt>
            <dd class={MP_DD}>
              <For each={r().also}>
                {(o) => (
                  <span class="block">
                    {mx("card.offer", { source: name(o.source), version: o.version })}{" "}
                    <InstallFromLink source={o.source} plugin={props.plugin.id} name={props.plugin.name} workspace={props.workspace} />
                  </span>
                )}
              </For>
            </dd>
          </div>
        )}
      </Show>
      <Show when={props.remote?.availableFrom}>
        {(o) => (
          <div class={MP_DL_ROW} data-part="available-from">
            <dt class={MP_DT}>{mx("store.alsoIn")}</dt>
            <dd class={MP_DD} title={mx("card.availableFromTitle")}>
              {mx("card.offer", { source: name(o().source), version: o().version })}{" "}
              <InstallFromLink source={o().source} plugin={props.plugin.id} name={props.plugin.name} workspace={props.workspace} />
            </dd>
          </div>
        )}
      </Show>
    </>
  );
}
