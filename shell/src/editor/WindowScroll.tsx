// Window mode's scroll bar (wiki: Code editor widget, "Huge files: a window": "a scroll bar for the
// whole file from `lines`"; mockup files/edge-states.html `.fscroll .thumb`). CodeMirror's own bar
// would measure the page only, so window mode hides it and draws this one: the thumb is where the
// screen is in the file. Dragging it, or a click on the track, says the line ("Line n of m") and
// goes there on release, loading the page; the keys move a screen, a tenth of the file, or to an
// end. A `scrollbar` role, focusable, with the line as its value.

import { createSignal, Show } from "solid-js";
import { t } from "./strings";
import { WS_THUMB, WS_TIP, WS_TRACK } from "./look";
import { lineAtFraction, thumbOf } from "./window";

export interface WindowScrollProps {
  /** The id of the editor the bar scrolls (`aria-controls`). */
  controls: string;
  path: string;
  locale: string;
  /** The file's lines. */
  lines: number;
  /** The file lines on screen. */
  first: number;
  last: number;
  /** Go to file line `line` (it becomes the first on screen). */
  goTo: (line: number) => void;
}

export function WindowScroll(props: WindowScrollProps) {
  let track!: HTMLDivElement;
  /** While dragging: the line the thumb would go to. */
  const [dragged, setDragged] = createSignal<number | null>(null);
  const shown = () => Math.max(1, props.last - props.first + 1);
  const first = () => dragged() ?? props.first;
  const thumb = () => thumbOf(first(), first() + shown() - 1, props.lines);
  const lineAt = (clientY: number) => {
    const box = track.getBoundingClientRect();
    return lineAtFraction((clientY - box.top) / Math.max(1, box.height), shown(), props.lines);
  };
  const go = (line: number) => { props.goTo(Math.min(props.lines, Math.max(1, Math.round(line)))); };

  const onPointerDown = (e: PointerEvent) => {
    if (e.button !== 0) return;
    e.preventDefault();
    track.setPointerCapture(e.pointerId);
    track.focus({ preventScroll: true });
    setDragged(lineAt(e.clientY));
  };
  const onPointerMove = (e: PointerEvent) => {
    if (dragged() !== null) setDragged(lineAt(e.clientY));
  };
  const onPointerUp = (e: PointerEvent) => {
    const line = dragged();
    if (track.hasPointerCapture(e.pointerId)) track.releasePointerCapture(e.pointerId);
    setDragged(null);
    if (line !== null) go(line);
  };
  const onKeyDown = (e: KeyboardEvent) => {
    const tenth = Math.max(shown(), Math.round(props.lines / 10));
    const to: Record<string, number> = {
      ArrowUp: props.first - shown(),
      ArrowDown: props.first + shown(),
      PageUp: props.first - tenth,
      PageDown: props.first + tenth,
      Home: 1,
      End: props.lines - shown() + 1,
    };
    const line = to[e.key];
    if (line === undefined) return;
    e.preventDefault();
    go(line);
  };

  return (
    <div
      ref={track}
      class={WS_TRACK}
      role="scrollbar"
      aria-controls={props.controls}
      tabindex="0"
      aria-orientation="vertical"
      aria-label={t("window.scroll", { path: props.path })}
      aria-valuemin={1}
      aria-valuemax={props.lines}
      aria-valuenow={first()}
      aria-valuetext={t("window.line", { line: first(), lines: props.lines }, props.locale)}
      data-window-scroll
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={() => setDragged(null)}
      onKeyDown={onKeyDown}
    >
      <span
        class={WS_THUMB}
        style={{
          "block-size": `max(1.5rem, ${thumb().size * 100}%)`,
          "inset-block-start": `calc((100% - max(1.5rem, ${thumb().size * 100}%)) * ${thumb().at})`,
        }}
        data-window-thumb
      />
      <Show when={dragged()} keyed>
        {(line) => (
          <span class={WS_TIP} style={{ "inset-block-start": `${(thumb().at * (1 - thumb().size) + thumb().size / 2) * 100}%` }}>
            {t("window.line", { line, lines: props.lines }, props.locale)}
          </span>
        )}
      </Show>
    </div>
  );
}
