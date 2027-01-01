// The add-a-row form of Risk sizes and of a workspace's approval levels (wiki: Permissions and
// approval levels › 2, 4, 8): a kind, a value or a pattern, the new row's third control (its size,
// or what it does), and **Add**. The item is checked here first (state/levelRules.ts `ruleItem`,
// and `taken` for one that has a row already); the typed value stays until the save succeeds, so a
// row the server refuses can be corrected rather than typed again, and kept as a draft until then.

import { Show, createSignal, createUniqueId, type JSX } from "solid-js";
import { RULE_KINDS, ruleItem } from "../../state/levelRules";
import { Button, Select, TextField, type Choice } from "../lib";
import { formDraft, type FormPlace } from "./formDrafts";
import { lv } from "./levelStrings";
import { LV_FORM, LV_FORM_END, LV_FORM_TAIL, LV_FORM_TAIL_WIDE } from "./levelsLook";

export function ItemRowForm(props: {
  /** The kind select's label, which names the form ("Add a row"). */
  label: string;
  kinds: readonly Choice[];
  busy: boolean;
  /** The third control, before Add: the new row's size or state; left out when there is none. */
  control?: JSX.Element;
  /** Why `item` cannot be added (it has a row already), or null. */
  taken: (item: string) => string | null;
  /** Saves the row; true once it is saved. */
  onAdd: (item: string) => Promise<boolean>;
  "data-part": string;
  "data-action": string;
  /** Where the half-typed row is kept (formDrafts.ts). */
  place: FormPlace;
}) {
  // Kept as typed; a kind no longer offered is the first one.
  // eslint-disable-next-line solid/reactivity -- formDraft reads the place at each get and set
  const draft = formDraft(() => props.place, { kind: "program", target: "" });
  const kind = () => { const k = draft.get("kind"); return props.kinds.some((c) => c.value === k) ? k : "program"; };
  const setKind = (v: string) => { draft.set("kind", v); };
  const target = () => draft.get("target");
  const setTarget = (v: string) => { draft.set("target", v); };
  const [error, setError] = createSignal<string | null>(null);
  const errorId = createUniqueId();
  const example = () => RULE_KINDS.find((k) => k.kind === kind())?.example ?? "";
  const submit = async () => {
    const parsed = ruleItem(kind(), target());
    if (!parsed.ok) { setError(parsed.error); return; }
    const taken = props.taken(parsed.item);
    if (taken !== null) { setError(taken); return; }
    setError(null);
    if (await props.onAdd(parsed.item)) draft.clear();
  };
  // Read once: whether there is a third control decides the tail's width, and reading the prop
  // itself would draw the control twice.
  const wide = "control" in props;
  return (
    <form class={LV_FORM} novalidate data-part={props["data-part"]} onSubmit={(e) => { e.preventDefault(); void submit(); }}>
      <Select label={props.label} value={kind()} options={props.kinds} disabled={props.busy} onChange={(v) => { setKind(v); setError(null); }} />
      <span class={wide ? LV_FORM_TAIL_WIDE : LV_FORM_TAIL}>
        <TextField
          class="font-mono"
          aria-label={lv("row.target")}
          placeholder={example()}
          spellcheck={false}
          autocomplete="off"
          aria-invalid={error() ? "true" : undefined}
          aria-describedby={error() ? errorId : undefined}
          data-field="row-target"
          value={target()}
          onInput={(v) => { setTarget(v); setError(null); }}
        />
        <span class={LV_FORM_END}>
          {props.control}
          <Button type="submit" icon="plus" disabled={props.busy} data-action={props["data-action"]}>{lv("row.add")}</Button>
        </span>
      </span>
      <Show when={error()}>{(m) => <p id={errorId} class="m-0 basis-full text-xs text-bad-text" role="alert">{m()}</p>}</Show>
    </form>
  );
}
