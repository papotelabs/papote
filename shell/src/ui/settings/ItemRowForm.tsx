// The add-a-row form of Risk sizes and of a workspace's approval levels (wiki: Permissions and
// approval levels › 2, 4, 8): a kind, a value or a pattern, the new row's third control (its size,
// or what it does), and **Add**. The item is checked here first (state/levelRules.ts `ruleItem`,
// and `taken` for one that has a row already); the typed value stays until the save succeeds, so a
// row the server refuses can be corrected rather than typed again.

import { Show, createSignal, createUniqueId, type JSX } from "solid-js";
import { RULE_KINDS, ruleItem } from "../../state/levelRules";
import { Button, Select, TextField, type Choice } from "../lib";
import { lv } from "./levelStrings";

export function ItemRowForm(props: {
  /** The kind select's label, which names the form ("Add a row"). */
  label: string;
  kinds: readonly Choice[];
  busy: boolean;
  /** The third control: the new row's size or state. */
  control: JSX.Element;
  /** Why `item` cannot be added (it has a row already), or null. */
  taken: (item: string) => string | null;
  /** Saves the row; true once it is saved. */
  onAdd: (item: string) => Promise<boolean>;
  "data-part": string;
  "data-action": string;
}) {
  const [kind, setKind] = createSignal("program");
  const [target, setTarget] = createSignal("");
  const [error, setError] = createSignal<string | null>(null);
  const errorId = createUniqueId();
  const example = () => RULE_KINDS.find((k) => k.kind === kind())?.example ?? "";
  const submit = async () => {
    const parsed = ruleItem(kind(), target());
    if (!parsed.ok) { setError(parsed.error); return; }
    const taken = props.taken(parsed.item);
    if (taken !== null) { setError(taken); return; }
    setError(null);
    if (await props.onAdd(parsed.item)) setTarget("");
  };
  return (
    <form
      class="flex flex-wrap items-end gap-2 border-bs border-border pbs-3 [&_.ui-text-field]:flex-[1_1_14rem]"
      novalidate
      data-part={props["data-part"]}
      onSubmit={(e) => { e.preventDefault(); void submit(); }}
    >
      <Select label={props.label} value={kind()} options={props.kinds} disabled={props.busy} onChange={(v) => { setKind(v); setError(null); }} />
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
      {props.control}
      <Button type="submit" icon="plus" disabled={props.busy} data-action={props["data-action"]}>{lv("row.add")}</Button>
      <Show when={error()}>{(m) => <p id={errorId} class="m-0 basis-full text-xs text-bad-text" role="alert">{m()}</p>}</Show>
    </form>
  );
}
