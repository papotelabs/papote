// The local plugin folder this build was started with (the repo's `plugins/` in a debug build, or
// `--plugins-dir`), first in Settings › Marketplace › Advanced › Sources: read at start, unsigned,
// with Reload (`plugin.reload` for each plugin of the folder, sourceReload.ts). The server does not
// list it among the sources yet (a derived row comes with step 14), so the shell draws it; the
// backend sends no path, so none is shown.

import { For, Show } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { LOCAL_SOURCE } from "../../state/marketplace";
import { pluginsCount } from "../../state/pluginCountStrings";
import { rl } from "../../state/pluginReloadStrings";
import { sx } from "../../state/sourceStrings";
import { GrantNewDialog } from "./GrantNewDialog";
import { createSourceReload } from "../../state/sourceReload";
import { Button, Glyph } from "../lib";
import { BADGE_KIND, BADGE_NON } from "./look";
import { MK_ACTS, MK_FACTS, MK_LOCK, MK_MAIN, MK_NAME, MK_RANK, MK_SRC } from "./marketLook";

export function LocalFolderRow(props: {
  /** The keys of the plugins found in the plugin folder (ids, `folder:<name>`); null while they load. */
  found: readonly string[] | null;
  /** A plugin's name from its key, for the lines that name it. */
  nameOf: (key: string) => string;
}) {
  const count = () => props.found?.length ?? null;
  const source = createSourceReload(() => props.found ?? [], (key) => props.nameOf(key));
  return (
    <li class={MK_SRC} data-source={LOCAL_SOURCE.id}>
      <Show when={source.asking()}>
        <GrantNewDialog grants={source.grants()} nameOf={(key) => props.nameOf(key)} onClose={source.answered} />
      </Show>
      <span class={MK_RANK} aria-label={sx("src.rank", { rank: 1 })}>1</span>
      <div class={MK_MAIN}>
        <div class={MK_NAME}>
          <b>{LOCAL_SOURCE.label}</b>
          <span class={BADGE_KIND}>{sx("kind.local-folder")}</span>
          <span class={BADGE_NON}>{sx("local.addedBy")}</span>
        </div>
        <dl class={MK_FACTS}>
          <div>
            <dt>{sx("fact.trust")}</dt>
            <dd>
              {sx("trust.unsigned")} <span class={BADGE_NON}>{sx("trust.localBadge")}</span>
            </dd>
          </div>
          <div>
            <dt>{sx("fact.state")}</dt>
            <dd>
              <Show when={count() !== null} fallback={sx("local.reading")}>
                {sx("local.readAtStart", { plugins: pluginsCount(count() ?? 0) })}
              </Show>
            </dd>
          </div>
        </dl>
        <span class={MK_LOCK} data-part="added-by">
          <Glyph name="lock" />
          <span>{sx("local.lock")}</span>
        </span>
        <Show when={source.summary()}>
          {(line) => <output class="text-xs" data-reload-summary="true">{line()}</output>}
        </Show>
        <For each={source.errors()}>
          {(e) => <><span class="text-xs text-bad-text" role="alert" data-reload-error={e.key}>{e.text}</span><InvestigateError surface="settings" area="Marketplace sources: local folder reload" message={e.text} plugin={e.key} /></>}
        </For>
        <Show when={source.grants().length > 0 && !source.asking()}>
          <span class="flex flex-wrap items-center gap-2 text-xs" data-reload-waiting="true">
            {rl("row.waiting")}
            <Button data-action="review-grant-new" onPress={source.ask}>{rl("row.review")}</Button>
          </span>
        </Show>
      </div>
      <div class={MK_ACTS}>
        <Button
          disabled={source.busy() || count() === null}
          aria-busy={source.busy() ? "true" : undefined}
          title={rl("row.reloadTitle")}
          aria-label={rl("row.reloadLabel", { source: LOCAL_SOURCE.label })}
          data-action="reload-source"
          onPress={() => void source.reload()}
        >
          {source.busy() ? rl("row.reloading") : rl("row.reload")}
        </Button>
      </div>
    </li>
  );
}
