// A chart (`ui-chart`): a line, area, bars, sparkline, donut or heatmap drawn as SVG in the page from
// a checked `ChartModel` (chartModel.ts), in the width of its box. The axes, the grid, the threshold,
// the peak, the crosshair and the tooltip are the shell's, in the page's colours (chartPaint.ts). A
// pointer over it, or the arrow keys once it has the focus, shows the tooltip; the tooltip's text is
// also said in a polite live region when the keys drive it.

import { For, Show, createMemo, createSignal, onCleanup, onMount, type JSX } from "solid-js";
import { currentLocale } from "../../../state/locale";
import { themeMode } from "../../../state/theme";
import { anchorOf, barRects, donutArcs, donutBox, frameOf, heatCells, hitTest, n1, seriesPaths, valuePos, xPos, xTicks, yBandTicks, type Frame } from "./chartGeometry";
import { formatTime, formatValue, peakOf, summaryOf, tipOf, type ChartModel } from "./chartModel";
import { paintOf } from "./chartPaint";
import { Legend } from "./Legend";

const AXIS_TEXT = { "font-size": "10", fill: "var(--muted)" } as const;

/** Where the pointer or the keys put the tooltip: the index and the pixel it points at. */
interface Hover {
  index: number;
  x: number;
  y: number;
  keys: boolean;
}

/** How many indexes the keys can move over: points, bars, slices or cells. */
function countOf(m: ChartModel): number {
  if (m.kind === "donut") return m.series.length;
  if (m.kind === "heatmap") return m.grid.reduce((sum, r) => sum + r.length, 0);
  return m.points;
}

/** The chart `model` draws, `model.height` tall and as wide as its box. */
export function Chart(props: { model: ChartModel }) {
  const [width, setWidth] = createSignal(320);
  const [hover, setHover] = createSignal<Hover | null>(null);
  let box: HTMLDivElement | undefined;
  let svg: SVGSVGElement | undefined;
  onMount(() => {
    if (!box) return;
    const measured = box;
    setWidth(Math.max(1, Math.round(measured.clientWidth)) || 320);
    if (typeof ResizeObserver === "undefined") return;
    const watch = new ResizeObserver(() => { setWidth(Math.max(1, Math.round(measured.clientWidth))); });
    watch.observe(measured);
    onCleanup(() => { watch.disconnect(); });
  });

  const m = () => props.model;
  const locale = () => currentLocale();
  const mode = () => themeMode();
  const fmt = (v: number) => formatValue(v, m().format, m().unit, locale());
  const frame = createMemo<Frame>(() => frameOf(m(), width(), fmt));
  const xy = () => m().kind === "line" || m().kind === "area" || m().kind === "sparkline";
  const filled = () => m().kind === "area" || m().kind === "sparkline";
  const paint = (i: number) => paintOf(m().series[i]?.color ?? i, mode());
  const paths = createMemo(() => (xy() ? seriesPaths(m(), frame()) : []));
  const peak = createMemo(() => (m().peak && xy() ? peakOf(m()) : null));
  const tip = createMemo(() => {
    const h = hover();
    return h === null ? null : tipOf(m(), h.index, locale());
  });
  const span = () => m().to - m().from;
  const xLabel = (v: number) => (m().time ? formatTime(v, span(), locale()) : new Intl.NumberFormat(locale(), { maximumFractionDigits: 2 }).format(v));
  const thresholdAt = () => {
    const t = m().threshold;
    return t !== undefined && t >= m().min && t <= m().max ? valuePos(m(), frame(), t) : null;
  };
  const legend = createMemo(() => {
    const model = m();
    if (!model.legend) return [];
    return model.series
      .filter((s) => s.name !== "")
      .map((s) => ({ label: s.name, color: s.color, ...(model.kind === "donut" ? { value: fmt(s.values[0] ?? 0) } : {}) }));
  });

  const move = (e: PointerEvent) => {
    if (!m().tooltip || !svg) return;
    const rect = svg.getBoundingClientRect();
    const px = e.clientX - rect.left;
    const py = e.clientY - rect.top;
    const index = hitTest(m(), frame(), px, py);
    setHover(index === null ? null : { index, x: px, y: py, keys: false });
  };
  const key = (e: KeyboardEvent) => {
    const total = countOf(m());
    if (!m().tooltip || total === 0) return;
    const cols = m().kind === "heatmap" ? Math.max(1, ...m().grid.map((r) => r.length)) : 1;
    const now = hover()?.index ?? -1;
    let next: number | null;
    switch (e.key) {
      case "ArrowRight": next = Math.min(total - 1, now + 1); break;
      case "ArrowLeft": next = Math.max(0, now < 0 ? 0 : now - 1); break;
      case "ArrowDown": next = Math.min(total - 1, now + cols); break;
      case "ArrowUp": next = Math.max(0, now < 0 ? 0 : now - cols); break;
      case "Home": next = 0; break;
      case "End": next = total - 1; break;
      case "Escape": next = null; break;
      default: return;
    }
    if (next === null && now < 0) return;
    e.preventDefault();
    if (next === null) { setHover(null); return; }
    const at = anchorOf(m(), frame(), next);
    setHover({ index: next, x: at.x, y: at.y, keys: true });
  };

  const tipStyle = (h: Hover): JSX.CSSProperties => {
    const right = h.x > frame().width / 2;
    const top = xy() || m().kind === "bar" ? 0 : Math.max(0, h.y - 12);
    return right ? { "inset-inline-end": `${n1(frame().width - h.x + 12)}px`, "inset-block-start": `${n1(top)}px` } : { "inset-inline-start": `${n1(h.x + 12)}px`, "inset-block-start": `${n1(top)}px` };
  };

  return (
    <div class="ui-chart flex min-inline-0 flex-col gap-2">
      <div
        ref={box}
        class="relative min-inline-0 rounded-sm outline-none focus-visible:ring-2 focus-visible:ring-focus"
        role={m().tooltip ? "group" : "img"}
        aria-label={summaryOf(m(), locale())}
        tabindex={m().tooltip && countOf(m()) > 0 ? 0 : undefined}
        onKeyDown={key}
        onBlur={() => { if (hover()?.keys === true) setHover(null); }}
      >
        <svg
          ref={svg}
          class="block touch-pan-y"
          viewBox={`0 0 ${n1(frame().width)} ${n1(frame().height)}`}
          width={frame().width}
          height={frame().height}
          aria-hidden="true"
          onPointerMove={move}
          onPointerLeave={() => { if (hover()?.keys !== true) setHover(null); }}
        >
          <Show when={(xy() || m().kind === "bar") && m().axis}>
            <For each={m().ticks}>
              {(t) => (
                <>
                  <line
                    x1={m().horizontal ? valuePos(m(), frame(), t) : frame().left} x2={m().horizontal ? valuePos(m(), frame(), t) : frame().left + frame().pw}
                    y1={m().horizontal ? frame().top : valuePos(m(), frame(), t)} y2={m().horizontal ? frame().top + frame().ph : valuePos(m(), frame(), t)}
                    stroke="var(--border)" stroke-width="1"
                  />
                  <text
                    {...AXIS_TEXT}
                    x={m().horizontal ? valuePos(m(), frame(), t) : frame().left - 6}
                    y={m().horizontal ? frame().top + frame().ph + 13 : valuePos(m(), frame(), t)}
                    text-anchor={m().horizontal ? "middle" : "end"}
                    dominant-baseline={m().horizontal ? undefined : "central"}
                  >
                    {fmt(t)}
                  </text>
                </>
              )}
            </For>
            <For each={m().horizontal ? yBandTicks(m(), frame()) : xTicks(m(), frame(), xLabel)}>
              {(t) => (
                <text {...AXIS_TEXT} x={m().horizontal ? frame().left - 6 : t.at} y={m().horizontal ? t.at : frame().top + frame().ph + 13} text-anchor={t.anchor} dominant-baseline={m().horizontal ? "central" : undefined}>
                  {t.label}
                </text>
              )}
            </For>
          </Show>

          <Show when={xy()}>
            <For each={paths()}>
              {(p, i) => (
                <>
                  <Show when={filled()}><path d={p.area} fill={paint(i())} fill-opacity="0.16" stroke="none" /></Show>
                  <path d={p.line} fill="none" stroke={paint(i())} stroke-width={m().kind === "sparkline" ? "1.5" : "1.75"} stroke-linejoin="round" stroke-linecap="round" />
                </>
              )}
            </For>
            <Show when={m().points === 1}>
              <For each={paths()}>{(p, i) => <circle cx={p.tops[0]?.x} cy={p.tops[0]?.y} r="2.5" fill={paint(i())} />}</For>
            </Show>
          </Show>

          <Show when={m().kind === "bar"}>
            <Show when={m().horizontal}>
              <rect x={frame().left} y={frame().top} width={frame().pw} height={frame().ph} fill="var(--surface-2)" rx="2" />
            </Show>
            <For each={barRects(m(), frame())}>
              {(r) => <rect x={n1(r.x)} y={n1(r.y)} width={n1(r.w)} height={n1(r.h)} fill={paint(r.series)} opacity={hover() === null || hover()?.index === r.category ? 1 : 0.55} />}
            </For>
          </Show>

          <Show when={m().kind === "donut"}>
            <Show when={donutArcs(m(), frame().width).length === 0}>
              <circle cx={donutBox(frame().width, frame().height).cx} cy={donutBox(frame().width, frame().height).cy} r={(donutBox(frame().width, frame().height).outer + donutBox(frame().width, frame().height).inner) / 2} fill="none" stroke="var(--surface-2)" stroke-width={donutBox(frame().width, frame().height).outer - donutBox(frame().width, frame().height).inner} />
            </Show>
            <For each={donutArcs(m(), frame().width)}>
              {(a) => <path d={a.path} fill={paint(a.series)} stroke="var(--surface)" stroke-width="1" opacity={hover() === null || hover()?.index === a.series ? 1 : 0.55} />}
            </For>
            <Show when={m().center !== ""}>
              <text x={donutBox(frame().width, frame().height).cx} y={donutBox(frame().width, frame().height).cy} text-anchor="middle" dominant-baseline="central" font-size="15" font-weight="600" fill="var(--text)">{m().center}</text>
            </Show>
          </Show>

          <Show when={m().kind === "heatmap"}>
            <For each={heatCells(m(), frame())}>
              {(c) => (
                <rect
                  x={n1(c.x)} y={n1(c.y)} width={n1(c.w)} height={n1(c.h)} rx="1.5"
                  fill={c.level === 0 ? "var(--surface-2)" : paint(0)}
                  fill-opacity={c.level === 0 ? 1 : 0.2 + (0.8 * c.level) / m().levels}
                  stroke={hover()?.index === c.row * Math.max(1, ...m().grid.map((r) => r.length)) + c.col ? "var(--text)" : "none"}
                />
              )}
            </For>
            <For each={yBandTicks(m(), frame())}>
              {(t) => <text {...AXIS_TEXT} x={frame().left - 6} y={t.at} text-anchor="end" dominant-baseline="central">{t.label}</text>}
            </For>
            <For each={xTicks(m(), frame(), xLabel)}>
              {(t) => <text {...AXIS_TEXT} x={t.at} y={frame().top + frame().ph + 12} text-anchor={t.anchor}>{t.label}</text>}
            </For>
          </Show>

          <Show when={thresholdAt()}>
            {(at) => (
              <line
                x1={m().horizontal ? at() : frame().left} x2={m().horizontal ? at() : frame().left + frame().pw}
                y1={m().horizontal ? frame().top : at()} y2={m().horizontal ? frame().top + frame().ph : at()}
                stroke={paintOf(m().thresholdTone, mode())} stroke-width={m().horizontal ? "2" : "1.5"} stroke-dasharray={m().horizontal ? undefined : "5 4"}
              />
            )}
          </Show>

          <Show when={peak()}>
            {(p) => <circle cx={paths()[p().series]?.tops[p().index]?.x} cy={paths()[p().series]?.tops[p().index]?.y} r="3.5" fill={paint(p().series)} stroke="var(--surface)" stroke-width="1.5" />}
          </Show>

          <Show when={xy() && hover()}>
            {(h) => (
              <>
                <line x1={xPos(m(), frame(), m().x[h().index] ?? 0)} x2={xPos(m(), frame(), m().x[h().index] ?? 0)} y1={frame().top} y2={frame().top + frame().ph} stroke="var(--border-strong)" stroke-width="1" />
                <For each={paths()}>
                  {(p, i) => <circle cx={p.tops[h().index]?.x} cy={p.tops[h().index]?.y} r="3" fill={paint(i())} stroke="var(--surface)" stroke-width="1.5" />}
                </For>
              </>
            )}
          </Show>
        </svg>
        <Show when={hover()}>
          {(h) => (
            <Show when={tip()}>
              {(t) => (
                <div class="pointer-events-none absolute z-10 max-inline-[16rem] rounded-sm border bg-surface px-2 py-1 text-xs text-text shadow-pop" style={tipStyle(h())} data-chart-tip>
                  <Show when={t().title !== ""}><div class="font-semibold">{t().title}</div></Show>
                  <For each={t().rows}>
                    {(row) => (
                      <div class="flex items-center gap-1.5">
                        <Show when={row.color !== null}><span class="inline-block inline-[8px] block-[8px] flex-none rounded-[2px]" style={{ background: paintOf(row.color ?? 0, mode()) }} /></Show>
                        <Show when={row.name !== ""}><span class="min-inline-0 text-text-2 [overflow-wrap:anywhere]">{row.name}</span></Show>
                        <span class="ms-auto ps-2 tabular-nums">{row.value}</span>
                      </div>
                    )}
                  </For>
                </div>
              )}
            </Show>
          )}
        </Show>
        <span class="sr-only" aria-live="polite">
          <Show when={hover()?.keys === true && tip()}>{(t) => `${t().title} ${t().rows.map((r) => `${r.name} ${r.value}`).join(", ")}`}</Show>
        </span>
      </div>
      <Show when={legend().length > 0}>
        <Legend label={m().label} items={legend()} />
      </Show>
    </div>
  );
}
