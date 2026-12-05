// The origin badge of a plugin from a saved source (wiki: Updates and distribution › Trust,
// fingerprint and badges): the source's badge, never the plugin's own words; "Papote" (its root's)
// in the accent, any other in the custom colour; a source that grants none shows its name as
// plain text; a source no longer saved, its id. Names and badges are read from the sources store,
// which the page keeps current (watchSources).

import { Match, Switch, createMemo } from "solid-js";
import { PAPOTE_BADGE } from "../../state/marketRemote";
import { mx } from "../../state/marketStrings";
import { sourcesState } from "../../state/pluginSources";
import { BADGE_ACCENT, BADGE_CUSTOM, MK_NOBADGE } from "./marketLook";
import { BADGE_NON } from "./look";

export function SourceBadge(props: { source: string }) {
  const view = createMemo(() => sourcesState.sources.find((s) => s.id === props.source) ?? null);
  return (
    <Switch fallback={<span class={BADGE_NON} data-origin="source" data-source={props.source}>{props.source}</span>}>
      <Match when={(() => { const v = view(); return v !== null && v.badge !== null ? { name: v.name, badge: v.badge } : null; })()}>
        {(b) => (
          <span
            class={b().badge === PAPOTE_BADGE ? BADGE_ACCENT : BADGE_CUSTOM}
            title={b().badge === PAPOTE_BADGE ? mx("card.papoteTitle") : mx("card.badgeTitle", { source: b().name })}
            data-origin="source"
            data-source={props.source}
          >
            {b().badge}
          </span>
        )}
      </Match>
      <Match when={view()}>
        {(v) => (
          <span class={MK_NOBADGE} title={mx("card.noBadgeTitle", { source: v().name })} data-origin="source" data-source={props.source}>
            {v().name}
          </span>
        )}
      </Match>
    </Switch>
  );
}
