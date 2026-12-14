// The Details column of a plugin's store page (mockup marketplace-plugin, `.mp-side`; wiki: Plugin
// anatomy › Store page): version and plugin API, release notes, links, license, source, the rows its
// source owns, and id; then what was dropped from its plugin.json. The note that local folders are
// unsigned is shown only for a plugin read from the local folder: one installed from a file or a
// source says what it came from in its Source row.

import type { PluginDetails } from "@bindings/PluginDetails";
import { For, Show, createMemo, type JSX } from "solid-js";
import { onExternalClick } from "../../state/external";
import { LOCAL_SOURCE } from "../../state/marketplace";
import { safeHttpsUrl } from "../../state/storePage";
import { TOOL_LINK } from "../dock/look";
import { Glyph } from "../lib";
import { cx } from "../lib/native";
import { NMETA } from "../look";
import { useGrantCodeCopy } from "../plugins/RemoteCopy";
import { MarkdownView } from "./MarkdownView";
import { mp, type StoreKey } from "./storeStrings";
import { MP_CATNOTE, MP_DD, MP_DD_MONO, MP_DL, MP_DL_ROW, MP_DT, MP_LINK, MP_LINKS, MP_SEC, MP_SIDE, MP_WARN } from "./storeLook";

const LINKS: readonly { key: "homepage" | "repository" | "support"; label: StoreKey; icon: string }[] = [
  { key: "homepage", label: "details.homepage", icon: "house" },
  { key: "repository", label: "details.repository", icon: "file" },
  { key: "support", label: "details.support", icon: "circle-help" },
];

/**
 * `source`: the Source row's value, for a plugin installed from a file or a source; absent for the
 * local folder's, whose row and note `local` draws. `sourceRows`: the rows its source owns after it.
 * `workspace`: the page's workspace, where the plugin's grant (if added) lets its notes' code be copied.
 */
export function DetailsSection(props: { details: PluginDetails; workspace: string; source?: JSX.Element; sourceRows?: JSX.Element; local: boolean }) {
  // The plugin's release notes: copied only through its grant here, so none before it is added.
  const copyCode = useGrantCodeCopy(() => ({ workspace: props.workspace, plugin: props.details.id }));
  const links = createMemo(() =>
    LINKS.map((l) => ({ ...l, href: safeHttpsUrl(props.details[l.key]) })).filter((l): l is typeof l & { href: string } => l.href !== null),
  );
  return (
    <aside class={MP_SIDE} aria-label={mp("details.title")}>
      <section class={MP_SEC} aria-labelledby="mp-det-h" data-part="details">
        <h2 id="mp-det-h">{mp("details.title")}</h2>
        <dl class={MP_DL}>
          <div class={MP_DL_ROW}>
            <dt class={MP_DT}>{mp("details.version")}</dt>
            <dd class={MP_DD}><b>{props.details.version}</b> <span class={NMETA}>· {mp("details.api", { api: props.details.api })}</span></dd>
          </div>
          <Show when={props.details.releaseNotes}>
            {(notes) => (
              <div class={MP_DL_ROW} data-part="release-notes">
                <dt class={MP_DT}>{mp("details.whatsNew", { version: props.details.version })}</dt>
                <dd class={MP_DD}><MarkdownView text={notes()} plugin={props.details.id} look="notes" copyCode={copyCode()} /></dd>
              </div>
            )}
          </Show>
          <Show when={links().length > 0}>
            <div class={MP_DL_ROW}>
              <dt class={MP_DT}>{mp("details.links")}</dt>
              <dd class={MP_LINKS}>
                <For each={links()}>
                  {(l) => (
                    <a
                      class={cx(TOOL_LINK, MP_LINK)}
                      href={l.href}
                      target="_blank"
                      rel="noopener noreferrer"
                      title={l.href}
                      data-link={l.key}
                      onClick={(e) => { onExternalClick(e, l.href); }}
                      onAuxClick={(e) => { onExternalClick(e, l.href); }}
                    >
                      <Glyph name={l.icon} />{mp(l.label)}
                    </a>
                  )}
                </For>
              </dd>
            </div>
          </Show>
          <Show when={props.details.license}>
            {(l) => <div class={MP_DL_ROW}><dt class={MP_DT}>{mp("details.license")}</dt><dd class={MP_DD}>{l()}</dd></div>}
          </Show>
          <div class={MP_DL_ROW} data-part="source">
            <dt class={MP_DT}>{mp("details.source")}</dt>
            <dd class={MP_DD}>
              <Show when={props.local} fallback={props.source}>
                {LOCAL_SOURCE.label} <span class={NMETA}>· {mp("details.unsigned")}</span>
              </Show>
            </dd>
          </div>
          {props.sourceRows}
          <div class={MP_DL_ROW}><dt class={MP_DT}>{mp("details.id")}</dt><dd class={MP_DD_MONO}>{props.details.id}</dd></div>
        </dl>
        <Show when={props.local}>
          <p class={MP_CATNOTE} data-part="local-note">{mp("details.localNote")}</p>
        </Show>
      </section>
      <Show when={props.details.warnings.length > 0}>
        <section class={MP_WARN} aria-labelledby="mp-warn-h" data-part="warnings">
          <h2 id="mp-warn-h"><Glyph name="triangle-alert" /> {mp("warn.title")}</h2>
          <ul>
            <For each={props.details.warnings}>{(w) => <li>{w}</li>}</For>
          </ul>
          <p class="text-xs">{mp("warn.note")}</p>
        </section>
      </Show>
    </aside>
  );
}
