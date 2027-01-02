// Risk sizes › Size a plugin tool (wiki: Permissions and approval levels › 2, 8): the person picks
// one of the tools the added plugins declare and a size, and **Add** saves a `tool:<plugin>.<tool>`
// row, which overrides the size the plugin's manifest declares. The tools are read with
// `plugin.details` (state/riskSizes.ts `readPluginTools`); a tool that has a row already is listed
// but cannot be picked. A pattern (`tool:git.*`) is typed in the Add a row form above.

import type { Size } from "@bindings/Size";
import type { ToolView } from "@bindings/ToolView";
import type { SizeRow } from "../../api/levelWire";
import { Show, createMemo, createResource } from "solid-js";
import { InvestigateError } from "../InvestigateButton";
import { SIZES, readPluginTools, toolItem, type ToolOwner } from "../../state/riskSizes";
import { Button, Segmented, Select, type Choice } from "../lib";
import { formDraft } from "./formDrafts";
import { lv } from "./levelStrings";
import { SIZE_CHOICES, sizeWord } from "./SizeChip";

const isSize = (v: string): v is Size => (SIZES as readonly string[]).includes(v);

export function AddToolSize(props: {
  /** The plugins added to the workspace shown, whose tools are listed. */
  owners: readonly ToolOwner[];
  /** A plugin's tools, as `plugin.details` answers them. */
  toolsOf: (plugin: string) => Promise<readonly ToolView[] | undefined>;
  rows: readonly SizeRow[];
  busy: boolean;
  /** Saves the row; true once it is saved. */
  onAdd: (item: string, size: Size) => Promise<boolean>;
}) {
  // Read again only when the plugins listed change, not at each snapshot patch.
  const ownersKey = createMemo(() => props.owners.map((o) => `${o.id}\n${o.name}`).join("\n\n"));
  const [read] = createResource(ownersKey, () => readPluginTools([...props.owners], props.toolsOf));
  // The pick and its size are kept until added (formDrafts.ts); a tool no longer listed is no pick.
  const draft = formDraft(() => ({ workspace: null, form: "risk/add-tool" }), { tool: "", size: "large" });
  const tools = () => read.latest?.tools ?? [];
  const picked = () => { const t = draft.get("tool"); return tools().some((v) => toolItem(v.plugin, v.tool) === t) ? t : ""; };
  const setPicked = (v: string) => { draft.set("tool", v); };
  const size = (): Size => { const s = draft.get("size"); return isSize(s) ? s : "large"; };
  const setSize = (s: Size) => { draft.set("size", s); };
  const taken = (item: string) => props.rows.some((r) => r.item === item);
  const choices = createMemo((): Choice[] => tools().map((t) => {
    const item = toolItem(t.plugin, t.tool);
    const has = taken(item);
    return {
      value: item,
      label: t.tool,
      group: t.pluginName,
      detail: has ? lv("sizes.toolTaken", { item }) : lv("sizes.toolDeclares", { size: sizeWord(t.size) }),
      disabled: has,
    };
  }));
  const failed = () => read.latest?.failed ?? [];
  const canAdd = () => picked() !== "" && !taken(picked());
  const submit = async () => {
    if (!canAdd()) return;
    if (await props.onAdd(picked(), size())) draft.clear();
  };

  return (
    <form
      class="flex flex-wrap items-end gap-2 border-bs border-border pbs-3"
      novalidate
      data-part="add-tool-size"
      onSubmit={(e) => { e.preventDefault(); void submit(); }}
    >
      <Show
        when={tools().length > 0}
        fallback={
          <p class="m-0 text-xs text-muted" data-part="tool-pick-empty">
            {read.loading ? lv("sizes.toolsLoading") : lv("sizes.noTools")}
          </p>
        }
      >
        <Select
          label={lv("sizes.addTool")}
          placeholder={lv("sizes.pickTool")}
          value={picked()}
          options={choices()}
          disabled={props.busy}
          data-field="tool-pick"
          onChange={setPicked}
        />
        <Segmented label={lv("sizes.addToolSize")} value={size()} options={SIZE_CHOICES} disabled={props.busy} onChange={(s) => { if (isSize(s)) setSize(s); }} />
        <Button type="submit" icon="plus" disabled={props.busy || !canAdd()} data-action="add-tool-size">{lv("row.add")}</Button>
      </Show>
      <Show when={failed().length > 0}>
        <p class="m-0 basis-full text-xs text-bad-text" role="alert" data-part="tool-pick-failed">
          {lv("sizes.toolsFailed", { plugins: failed().join(", ") })}
        </p>
        <InvestigateError surface="settings" area="Risk sizes: add a tool" message={lv("sizes.toolsFailed", { plugins: failed().join(", ") })} />
      </Show>
    </form>
  );
}
