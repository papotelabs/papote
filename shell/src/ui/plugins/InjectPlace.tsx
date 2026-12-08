// A place where power plugins put views of their own (`ui.inject`, wiki: Plugin sandbox › Changing the interface):
// `<InjectPlace place="header.end"/>` draws, in plugin id then manifest order, the page views
// placed there. Nothing at all when none is: no element, no gap. The `overlay` place is a fixed
// layer over the window that takes no pointer event itself; each view's own box takes them. A
// view shows no loading line where it is placed: it appears when it has drawn.

import type { UiPlace } from "@bindings/UiPlace";
import { For, Show, createMemo } from "solid-js";
import { injectsAt, type ActiveInject } from "../../plugins/takeover";
import { activeTakeover } from "../../state/takeover";
import { cx } from "../lib/native";
import { PageView } from "./PageView";

/** The overlay layer: over the window, transparent to the pointer but where a view draws. */
const OVERLAY = "pointer-events-none fixed inset-0 z-40 flex flex-col items-start [&_papote-view]:pointer-events-auto";
/** A place in a bar: its views side by side, sized by what they draw. */
const INLINE = "flex flex-none items-center gap-1";
/** A place in the conversations panel: its views across the panel. */
const STACKED = "flex flex-none flex-col";

const placeClass = (place: UiPlace) => {
  if (place === "overlay") return OVERLAY;
  return place.startsWith("sidebar.") ? STACKED : INLINE;
};

/** Same views in the same order: a new snapshot changing nothing keeps them running. */
const sameList = (a: readonly ActiveInject[], b: readonly ActiveInject[]) => JSON.stringify(a) === JSON.stringify(b);

export function InjectPlace(props: { place: UiPlace }) {
  const injects = createMemo(() => injectsAt(activeTakeover(), props.place), [], { equals: sameList });
  const workspace = () => activeTakeover().workspace ?? "";
  return (
    <Show when={injects().length > 0}>
      <div class={cx(placeClass(props.place))} data-inject-place={props.place}>
        <For each={injects()}>
          {(i) => (
            <PageView
              workspace={workspace()}
              plugin={i.plugin}
              pluginName={i.pluginName}
              path={i.view}
              viewId={i.id}
              slot="ui.inject"
              context={{ place: i.place }}
              shadow={i.shadow}
              pending={<span class="sr-only">Loading {i.pluginName}'s view…</span>}
              compact={props.place !== "overlay" && !props.place.startsWith("sidebar.")}
            />
          )}
        </For>
      </div>
    </Show>
  );
}
