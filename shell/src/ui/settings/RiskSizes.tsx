// Settings › Agents › Risk sizes (wiki: Permissions and approval levels › 2, 8): the table that gives
// every item a size, small, medium or large, grouped by kind. Papote ships it; the person raises or
// lowers any row and adds rows. A row Papote rates higher says so after it was lowered, and a changed
// row has **Reset**. A plugin's tools show "declared by <plugin>": a plugin declares sizes for its
// own tools only, and a `tool:` row the person adds (AddToolSize.tsx) overrides it. A workspace
// cannot change any size. Read with `settings.riskSizes`; the whole
// table is saved at once with `settings.saveRiskSizes`, or put back with `settings.resetRiskSizes`
// (state/riskSizes.ts `createRiskSizesPage`).
//
// Groups and rows are drawn by kind and by item, so a save keeps them, and the control the person
// used keeps the focus (refocus.ts).

import type { Size } from "@bindings/Size";
import type { DeclaredSize, SizeRow } from "../../api/levelWire";
import { For, Show, createMemo, onMount } from "solid-js";
import { keptRead, keptSignal } from "../../state/kept";
import { InvestigateError } from "../InvestigateButton";
import { connection, messageOf } from "../../state/client";
import { kindOf, itemWords, kindWords } from "../../state/levelRules";
import { SIZED_KINDS, SIZES, createRiskSizesPage, groupKinds, loweredFrom, resetSize, rowState, sizeRowShown, toolItem, withSize, type ToolOwner } from "../../state/riskSizes";
import { Button, Segmented, TextField, type Choice } from "../lib";
import { LOADING_LINE, NOTICE_BAD } from "../look";
import { AddToolSize } from "./AddToolSize";
import { formDraft } from "./formDrafts";
import { ItemRowForm } from "./ItemRowForm";
import { lv } from "./levelStrings";
import { LV_ITEM_CODE, LV_ITEM_NAME, RS_GROUP, RS_GROUP_HEAD, RS_ROW, TAG, TAG_QUIET } from "./levelsLook";
import { CARD } from "./look";
import { createRefocus } from "./refocus";
import { SIZE_CHOICES, SizeChip, sizeWord } from "./SizeChip";

const KIND_CHOICES: Choice[] = SIZED_KINDS.map((k) => ({ value: k, label: kindWords(k) }));
const isSize = (v: string): v is Size => (SIZES as readonly string[]).includes(v);
/** The filter typed above the table, kept on this machine as the sizes are. */
const sizesFilter = keptSignal("settings.riskSizes.filter", "", keptRead.text(500), { draft: true });

export function RiskSizes(props: {
  /** The workspace shown, whose added plugins' tools a `tool:` row may name. */
  workspace?: string | null;
  /** The plugins added to it. */
  plugins?: readonly ToolOwner[];
}) {
  const page = createRiskSizesPage({
    read: () => connection.request("settings.riskSizes", {}),
    save: (rows) => connection.request("settings.saveRiskSizes", { rows }),
    reset: () => connection.request("settings.resetRiskSizes", {}),
    messageOf,
  });
  const s = page.state;
  onMount(page.load);
  let card: HTMLElement | undefined;
  const refocus = createRefocus(() => s.busy, () => card);
  const save = (rows: SizeRow[]) => { refocus(); return page.save(rows); };
  const rows = () => s.view?.rows ?? [];
  const declared = () => s.view?.declared ?? [];
  const declaredOf = (item: string) => declared().find((d) => toolItem(d.plugin, d.tool) === item);
  /** The declared sizes no row of the person's overrides, drawn after the `tool:` rows. */
  /** The filter typed above the list: a row shows when its item or its plain words hold it, a group when one of its rows does. */
  const [filter, setFilter] = sizesFilter;
  const shown = (item: string) => sizeRowShown(filter(), item);
  const declaredLeft = () => declared().filter((d) => shown(toolItem(d.plugin, d.tool)) && !rows().some((r) => r.item === toolItem(d.plugin, d.tool)));
  const kinds = createMemo(() => groupKinds([...rows(), ...declared().map((d) => ({ item: toolItem(d.plugin, d.tool), size: d.size }))].filter((r) => shown(r.item))), undefined, { equals: (a, b) => a.join("\n") === b.join("\n") });

  return (
    <section ref={card} class={CARD} aria-labelledby="sizes-h" aria-busy={s.view === null || s.busy} id="risk-sizes" data-part="risk-sizes">
      <div class="flex flex-wrap items-start gap-2">
        <div class="min-inline-0 flex-[1_1_20rem]">
          <h2 id="sizes-h">{lv("sizes.title")}</h2>
          <p class="text-xs text-muted">{lv("sizes.intro")}</p>
        </div>
        <Button disabled={s.busy || s.view === null} data-action="reset-sizes" onPress={() => { refocus(); void page.resetAll(); }}>{lv("sizes.resetAll")}</Button>
      </div>
      <Show when={s.error}>{(m) => <><div class={NOTICE_BAD} role="alert" data-view-error="risk-sizes">{m()}</div><InvestigateError surface="settings" area="Risk sizes" message={m()} /></>}</Show>
      <Show when={s.view} fallback={<Show when={s.error === null}><output class={LOADING_LINE}>{lv("sizes.loading")}</output></Show>}>
        {(v) => (
          <>
            <AddSize busy={s.busy} rows={rows()} onAdd={(item, size) => save(withSize(rows(), item, size))} />
            <AddToolSize
              owners={props.plugins ?? []}
              toolsOf={(plugin) => toolsOf(plugin, props.workspace ?? null)}
              rows={rows()}
              busy={s.busy}
              onAdd={(item, size) => save(withSize(rows(), item, size))}
            />
            <TextField search label={lv("sizes.filter")} labelHidden placeholder={lv("sizes.filter")} value={filter()} data-field="sizes-filter" onInput={setFilter} onKeyDown={(e) => { if (e.key === "Escape") setFilter(""); }} />
            <Show when={kinds().length === 0 && filter().trim() !== ""}><p class="m-0 text-sm text-muted" role="status" data-part="sizes-none">{lv("sizes.noMatch", { filter: filter().trim() })}</p></Show>
            <For each={kinds()}>
              {(kind) => (
                <div class={RS_GROUP} data-size-group={kind}>
                  <h3 class={RS_GROUP_HEAD}>{kindWords(kind, true)}</h3>
                  <For each={rows().filter((r) => kindOf(r.item) === kind && shown(r.item))}>
                    {(row) => (
                      <SizeLine
                        row={row}
                        shipped={v().shipped}
                        declared={declaredOf(row.item)}
                        busy={s.busy}
                        onSize={(size) => { void save(withSize(rows(), row.item, size)); }}
                        onReset={() => { void save(resetSize(rows(), v().shipped, row.item)); }}
                      />
                    )}
                  </For>
                  <Show when={kind === "tool"}>
                    <For each={declaredLeft()}>{(d) => <DeclaredLine declared={d} />}</For>
                  </Show>
                </div>
              )}
            </For>
          </>
        )}
      </Show>
    </section>
  );
}

/** A plugin's tools as `plugin.details` lists them, in `workspace` when one is shown. */
async function toolsOf(plugin: string, workspace: string | null) {
  const answer = await connection.request("plugin.details", workspace === null ? { plugin } : { plugin, workspace });
  return answer.details.tools;
}

/** A size a plugin declares for one of its tools, which no row of the person's overrides. */
function DeclaredLine(props: { declared: DeclaredSize }) {
  const item = () => toolItem(props.declared.plugin, props.declared.tool);
  return (
    <div class={RS_ROW} data-size-declared={`${props.declared.plugin}.${props.declared.tool}`}>
      <span class="flex flex-wrap items-center gap-2">
        <span class={LV_ITEM_NAME}>{itemWords(item())}</span>
        <span class="text-xs text-muted">{lv("sizes.declaredBy", { plugin: props.declared.plugin })}</span>
      </span>
      <SizeChip size={props.declared.size} />
      <span />
    </div>
  );
}

/** One row: its item and words, how it stands against Papote's, its size and its Reset. */
function SizeLine(props: {
  row: SizeRow;
  shipped: readonly SizeRow[];
  /** The size the tool's plugin declares, for a `tool:` row that overrides it. */
  declared?: DeclaredSize;
  busy: boolean;
  /** Saves the row with this size. */
  onSize: (size: Size) => void;
  /** Saves the row as Papote ships it, or without it when Papote has none. */
  onReset: () => void;
}) {
  const state = () => rowState(props.shipped, props.row);
  const was = () => loweredFrom(props.shipped, props.row);
  return (
    <div class={RS_ROW} data-size-row={props.row.item}>
      <span class="flex min-inline-0 flex-col gap-[0.15rem]">
        <span class="flex flex-wrap items-center gap-2">
          <span class={LV_ITEM_NAME}>{itemWords(props.row.item)}</span>
          <Show when={state() === "changed"}><span class={TAG}>{lv("sizes.changed")}</span></Show>
          <Show when={state() === "added"}><span class={TAG_QUIET}>{lv("sizes.yours")}</span></Show>
        </span>
        <span class={LV_ITEM_CODE}>{props.row.item}</span>
        <Show when={props.declared}>
          {(d) => <span class="text-xs text-muted" data-part="overrides">{lv("sizes.overrides", { plugin: d().plugin, size: sizeWord(d().size) })}</span>}
        </Show>
        <Show when={was()}>
          {(w) => <span class="text-xs text-pending-text" data-part="lowered">{lv("sizes.lowered", { size: sizeWord(w()) })}</span>}
        </Show>
      </span>
      <Segmented
        label={lv("sizes.rowSize", { item: props.row.item })}
        value={props.row.size}
        options={SIZE_CHOICES}
        disabled={props.busy}
        onChange={(size) => { if (isSize(size)) props.onSize(size); }}
      />
      <Show when={state() !== "shipped"} fallback={<span />}>
        <Button
          size="small"
          disabled={props.busy}
          data-action="reset-size"
          aria-label={lv(state() === "added" ? "sizes.removeLabel" : "sizes.resetLabel", { item: props.row.item })}
          onPress={() => { props.onReset(); }}
        >
          {lv(state() === "added" ? "sizes.remove" : "sizes.reset")}
        </Button>
      </Show>
    </div>
  );
}

/** A row of the person's own: a kind, a value or a pattern, a size. */
function AddSize(props: { busy: boolean; rows: readonly SizeRow[]; onAdd: (item: string, size: Size) => Promise<boolean> }) {
  // Sizes hold everywhere: the half-typed row is this machine's (formDrafts.ts).
  const sizeDraft = formDraft(() => ({ workspace: null, form: "risk/add-size/size" }), { size: "medium" });
  const size = (): Size => { const s = sizeDraft.get("size"); return isSize(s) ? s : "medium"; };
  return (
    <ItemRowForm
      label={lv("sizes.add")}
      kinds={KIND_CHOICES}
      busy={props.busy}
      place={{ workspace: null, form: "risk/add-size" }}
      data-part="add-size"
      data-action="add-size"
      control={<Segmented label={lv("sizes.addSize")} value={size()} options={SIZE_CHOICES} disabled={props.busy} onChange={(s) => { if (isSize(s)) sizeDraft.set("size", s); }} />}
      taken={(item) => (props.rows.some((r) => r.item === item) ? lv("sizes.taken", { item }) : null)}
      // eslint-disable-next-line solid/reactivity -- runs once, at the press of Add
      onAdd={async (item) => { const ok = await props.onAdd(item, size()); if (ok) sizeDraft.clear(); return ok; }}
    />
  );
}
