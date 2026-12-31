// The editor's "Where it shows" (wiki: Prepared conversations › Screens › 3): the places chosen as
// chips, one to eight, Papote's own always drawn (the New menu, Start, a message) and the others
// added from "More places"; a plugin's preset shows its manifest's places, not editable. Under them,
// which facts the chosen places share, and where the template is greyed (the core's `needs`).

import type { PlaceNeeds } from "@bindings/PlaceNeeds";
import { For, Show, createMemo, createSignal } from "solid-js";
import { listText } from "../../state/catalog";
import { MAX_PLACES, sharedFacts } from "../../state/preparedForm";
import { PAPOTE_PLACES, coreFacts, placeLabel, type PlaceOption } from "../../state/preparedSettings";
import { pst } from "../../state/preparedSettingsStrings";
import { Chip, Menu, MenuItem } from "../lib";
import { PC_CHIPS, PC_ERR, PC_FACTS, PC_FIELD } from "./preparedLook";

const fact = (name: string) => `fact.${name}`;

export function PreparedPlaces(props: {
  labelId: string;
  /** Every place an own preset can show at. */
  options: readonly PlaceOption[];
  chosen: readonly string[];
  /** A plugin's preset: its places are shown, not changed. */
  fixed: boolean;
  disabled: boolean;
  error: string | undefined;
  errorId: string;
  /** The places where the checked template is greyed. */
  needs: readonly PlaceNeeds[];
  onChange: (places: string[]) => void;
}) {
  const [moreOpen, setMoreOpen] = createSignal(false);
  let more: HTMLElement | undefined;
  const optionOf = (place: string): PlaceOption =>
    props.options.find((o) => o.place === place) ?? { place, label: placeLabel(place), plugin: null, facts: coreFacts(place) };
  const full = () => props.chosen.length >= MAX_PLACES;
  /** Papote's own places, then the others chosen, in the order chosen. */
  const drawn = createMemo(() => [...PAPOTE_PLACES, ...props.chosen.filter((p) => !PAPOTE_PLACES.includes(p))]);
  const others = () => props.options.filter((o) => !drawn().includes(o.place));
  let chips: HTMLFieldSetElement | undefined;
  const toggle = (place: string) => {
    if (props.chosen.includes(place)) {
      props.onChange(props.chosen.filter((p) => p !== place));
      // A place of Papote's keeps its chip; another's goes with it, the focus to More places.
      if (!PAPOTE_PLACES.includes(place)) {
        queueMicrotask(() => { (more?.isConnected === true ? more : chips?.querySelector<HTMLElement>("button:not([disabled])"))?.focus(); });
      }
    } else if (!full()) props.onChange([...props.chosen, place]);
  };
  const shared = createMemo(() => sharedFacts(props.chosen.map(optionOf)));
  const label = (place: string) => optionOf(place).label;

  return (
    <div class={PC_FIELD}>
      <Show
        when={!props.fixed}
        fallback={
          <>
            <div class={PC_CHIPS} role="list" aria-labelledby={props.labelId} data-field="places">
              <For each={props.chosen}>{(place) => <span role="listitem"><Chip icon="check" selected label={label(place)} title={place} data-place={place} /></span>}</For>
            </div>
            <p class="m-0 text-xs text-muted">{pst("edit.places.fixed")}</p>
          </>
        }
      >
        <fieldset
          ref={chips}
          class={`m-0 min-inline-0 border-0 p-0 ${PC_CHIPS}`}
          aria-labelledby={props.labelId}
          aria-invalid={props.error !== undefined}
          aria-describedby={props.error !== undefined ? props.errorId : undefined}
          data-field="places"
        >
          <For each={drawn()}>
            {(place) => {
              const on = () => props.chosen.includes(place);
              return (
                <Chip
                  icon={on() ? "check" : undefined}
                  selected={on()}
                  label={label(place)}
                  title={on() || !full() ? place : pst("edit.places.max", { max: MAX_PLACES })}
                  disabled={props.disabled || (!on() && full())}
                  data-place={place}
                  onPress={() => { toggle(place); }}
                />
              );
            }}
          </For>
          <Show when={others().length > 0}>
            <Chip
              ref={(el: HTMLElement) => { more = el; }}
              icon="plus"
              dashed
              label={pst("edit.places.more")}
              title={full() ? pst("edit.places.max", { max: MAX_PLACES }) : undefined}
              disabled={props.disabled || full()}
              data-action="places-more"
              onPress={() => { setMoreOpen(true); }}
            />
          </Show>
        </fieldset>
        <Menu open={moreOpen()} anchor={more} label={pst("edit.places.more")} onClose={() => { setMoreOpen(false); }} data-menu="places-more">
          <For each={others()}>
            {(o) => (
              <MenuItem
                label={o.label}
                detail={o.plugin === null ? pst("place.papote") : pst("place.from", { plugin: o.plugin })}
                data-place-option={o.place}
                onSelect={() => { toggle(o.place); }}
              />
            )}
          </For>
        </Menu>
        <Show when={props.error}>{(e) => <p class={PC_ERR} id={props.errorId} data-field-error="places">{e()}</p>}</Show>
      </Show>
      <FactsNote shared={shared()} count={props.chosen.length} first={props.chosen[0] === undefined ? "" : label(props.chosen[0])} needs={props.needs} label={label} />
    </div>
  );
}

/** Which facts the chosen places give: all of them, only some (greyed elsewhere), unknown ones, and where the template is greyed. */
function FactsNote(props: {
  shared: ReturnType<typeof sharedFacts>;
  count: number;
  first: string;
  needs: readonly PlaceNeeds[];
  label: (place: string) => string;
}) {
  const common = () => listText(props.shared.common.map(fact));
  return (
    <Show when={props.count > 0}>
      <div class={PC_FACTS} data-part="facts">
        <span>{props.count === 1 ? pst("facts.one", { place: props.first, facts: common() }) : pst("facts.many", { facts: common() })}</span>
        <For each={props.shared.partial}>
          {(p) => <span data-fact-partial={p.fact}>{pst("facts.partial", { places: listText(p.places.map((o) => o.label)), fact: fact(p.fact) })}</span>}
        </For>
        <Show when={props.count > 1}><span>{pst("facts.greyed")}</span></Show>
        <For each={props.shared.unknown}>{(o) => <span>{pst("facts.unknown", { place: o.label })}</span>}</For>
        <For each={props.needs}>
          {(n) => <span class="text-pending-text" data-place-needs={n.place}>{pst("facts.needs", { place: props.label(n.place), facts: listText(n.facts.map(fact)) })}</span>}
        </For>
      </div>
    </Show>
  );
}
