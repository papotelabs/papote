// An empty state (logo mockup, empty-states.html): one tangram figure chosen for the situation, a
// title, one line and the one action that fills the place. Layout A (`stacked`) for panes and pages,
// layout B (`beside`) for dropdowns and strips. The figure shows only where this is the screen's
// largest empty area (EmptyFigure.tsx); otherwise the words and the action stand alone.

import { Show, type JSX } from "solid-js";
import { Dynamic } from "solid-js/web";
import type { EmptyArea } from "../../state/emptyFigure";
import { EmptyFigure, type EmptyFigureName } from "./EmptyFigure";
import { cx } from "../lib/native";
import { EMPTY_ACTS, EMPTY_ACTS_BESIDE, EMPTY_BESIDE, EMPTY_COMPACT, EMPTY_ICON, EMPTY_ICON_COMPACT, EMPTY_LINE, EMPTY_LINE_WIDE, EMPTY_ROOM, EMPTY_STACKED, EMPTY_TITLE, type FIGURE_GROUND } from "./emptyLook";

export interface EmptyStateProps {
  /** The figure, if the place may have one; none for an empty state that only says why. */
  figure?: EmptyFigureName;
  /** An icon above the words, where there is no figure (a plugin's empty state: figures are the core's). */
  icon?: JSX.Element;
  area: EmptyArea;
  /** `compact`: as `beside`, with no padding of its own and a small icon, for a place inside a card or a panel. */
  layout?: "stacked" | "beside" | "compact";
  /** The colour right behind the figure, for its gaps. */
  ground?: keyof typeof FIGURE_GROUND;
  title: JSX.Element;
  /** The title's heading level; 2 if left out. */
  level?: 1 | 2 | 3 | 4 | 5 | 6;
  /** The line under the title. */
  children?: JSX.Element;
  wide?: boolean;
  /** The one action (two at most, the first the main one). */
  actions?: JSX.Element;
  /** `alert` for a failure, `status` for a result that changes as the person types. */
  role?: "alert" | "status";
  id?: string;
  /** A stable hook for links and tests: `data-empty`. */
  name: string;
}

export function EmptyState(props: EmptyStateProps) {
  const compact = () => props.layout === "compact";
  const beside = () => props.layout === "beside" || compact();
  const words = () => (
    <>
      <Dynamic component={`h${props.level ?? 2}`} class={EMPTY_TITLE}>{props.title}</Dynamic>
      <Show when={props.children}>
        <p class={props.wide ? EMPTY_LINE_WIDE : EMPTY_LINE}>{props.children}</p>
      </Show>
      <Show when={props.actions}>
        <div class={beside() ? EMPTY_ACTS_BESIDE : EMPTY_ACTS}>{props.actions}</div>
      </Show>
    </>
  );
  const figure = () => (
    <Show when={props.figure} fallback={<Show when={props.icon}><span class={compact() ? EMPTY_ICON_COMPACT : EMPTY_ICON}>{props.icon}</span></Show>}>
      {(name) => <EmptyFigure name={name()} area={props.area} size={beside() ? "beside" : "stacked"} ground={props.ground ?? "surface"} />}
    </Show>
  );
  return (
    <div class={compact() ? EMPTY_COMPACT : beside() ? EMPTY_BESIDE : cx(EMPTY_STACKED, EMPTY_ROOM[props.area])} role={props.role} id={props.id} data-empty={props.name} data-compact={compact() ? "" : undefined}>
      {figure()}
      <Show when={beside()} fallback={words()}>
        <div class="min-inline-0">{words()}</div>
      </Show>
    </div>
  );
}
