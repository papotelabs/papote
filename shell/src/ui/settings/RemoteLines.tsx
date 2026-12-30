// What the saved sources add to a plugin's card or store page (wiki: Updates and distribution ›
// Priority, shadowing and the card; mockup settings-marketplace `.mk-also`): "Also in <source>
// <version>" for the other sources offering it, "Also available from <source> <version>" for a
// plugin installed from a file (row 202 D4: never replaced on its own), the update its own source
// offers (UpdateAction acts on it) or a withdrawn version in use (D20), and "source unreachable" on an installed plugin
// whose source has a problem.

import type { RemoteOffer } from "@bindings/RemoteOffer";
import { Show } from "solid-js";
import type { RemoteFacts } from "../../state/marketRemote";
import { problemOf, sourceName } from "../../state/marketRemote";
import { mx } from "../../state/marketStrings";
import { sourcesState } from "../../state/pluginSources";
import { listText } from "../../state/catalog";
import { offerFor, withdrawnFor } from "../../state/pluginUpdates";
import { ux } from "../../state/pluginUpdateStrings";
import { Glyph } from "../lib";
import { BADGE_ACCENT, MK_ALSO, MK_STALE, MK_WITHDRAWN } from "./marketLook";
import { ReviewedMark } from "./ReviewedMark";
import { RichText } from "./WithPart";

const nameOf = (id: string) => sourceName(id, sourcesState.sources);

/** One offer of "Also in": "<source> <version>", with the mark when Papote reviewed that version. */
function Offer(props: { offer: RemoteOffer }) {
  return (
    <span data-part="offer" data-source={props.offer.source}>
      {mx("card.offer", { source: nameOf(props.offer.source), version: props.offer.version })}
      <Show when={props.offer.reviewed === true}> <ReviewedMark /></Show>
    </span>
  );
}

/**
 * The "Also in" and "Also available from" lines; nothing when neither applies. The offers stay one
 * translated sentence: it is cut at a placeholder per offer, each drawn with its own mark.
 */
export function AlsoLines(props: { remote: RemoteFacts; ownSource: string | null }) {
  const sentence = () => mx("card.alsoIn", { offers: listText(props.remote.also.map((_, i) => `{offer${i}}`)) });
  const parts = () => Object.fromEntries(props.remote.also.map((o, i) => [`offer${i}`, () => <Offer offer={o} />]));
  return (
    <>
      <Show when={props.remote.also.length > 0}>
        <span
          class={MK_ALSO}
          data-part="also-in"
          title={props.ownSource !== null ? mx("card.alsoInTitle", { source: nameOf(props.ownSource) }) : mx("card.alsoInNew")}
        >
          <Glyph name="package" /> <RichText text={sentence()} parts={parts()} />
        </span>
      </Show>
      <Show when={props.remote.availableFrom}>
        {(o) => (
          <span class={MK_ALSO} data-part="available-from" title={mx("card.availableFromTitle")}>
            <Glyph name="package" /> {mx("card.availableFrom", { source: nameOf(o().source), version: o().version })}
            <Show when={o().reviewed === true}> <ReviewedMark /></Show>
          </span>
        )}
      </Show>
    </>
  );
}

/** The words for an installed plugin whose own source has a problem, or null. */
export function staleWords(remote: RemoteFacts | null, ownSource: string | null): string | null {
  if (remote === null || !remote.stale || ownSource === null) return null;
  const view = sourcesState.sources.find((s) => s.id === ownSource);
  if (view === undefined || !view.enabled) return mx("card.stale.gone");
  const problem = problemOf(view);
  return problem === null ? null : mx(`card.stale.${problem}`);
}

/**
 * " · Update · 2.5.0", " · 1.0.0 withdrawn by its source" and " · source unreachable" after a
 * card's state, from the plugin's own source's offer (`plugin.updates`); `badge` false leaves the
 * update out, said elsewhere (a store page's Update button).
 */
export function StateExtras(props: { plugin: string; remote: RemoteFacts | null; ownSource: string | null; badge?: boolean }) {
  const offer = () => offerFor(props.plugin);
  const withdrawn = () => withdrawnFor(props.plugin);
  return (
    <>
      <Show when={props.badge !== false && offer()}>
        {(o) => (
          <>
            {" · "}
            <span class={BADGE_ACCENT} data-part="update">{mx("card.update", { version: o().offered })}</span>
            <Show when={o().security}>
              {" "}<span class={MK_WITHDRAWN} data-part="security">{ux("card.security")}</span>
            </Show>
          </>
        )}
      </Show>
      <Show when={offer()?.activeYanked ? offer() : null}>
        {(o) => (
          // One item of the state line with its separator, so a wrap never leaves the " · " alone.
          <span data-part="active-yanked" title={ux("card.yankedTitle")}>
            · <span class={MK_WITHDRAWN}>{ux("card.yanked", { version: o().installed })}</span>
          </span>
        )}
      </Show>
      <Show when={withdrawn()}>
        {(w) => (
          <span data-part="withdrawn" title={ux("card.withdrawnTitle")}>
            · <span class={MK_WITHDRAWN}><Glyph name="triangle-alert" /> {ux("card.withdrawn", { version: w().version })}</span>
          </span>
        )}
      </Show>
      <Show when={staleWords(props.remote, props.ownSource)}>
        {(w) => <> · <span class={MK_STALE} data-part="stale">{w()}</span></>}
      </Show>
    </>
  );
}
