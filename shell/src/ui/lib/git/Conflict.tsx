// `ui-conflict`: a file with merge conflict markers. Each conflict is a block with its two sides
// (ours, theirs; the base under them in a diff3 conflict) and Use ours, Use theirs and Use both; a
// chosen one shows the lines it keeps and an Undo. The text between conflicts is shown a few lines at
// each end. The choices are kept here until `text` changes; `onChange` gets the file they make.
// With `keep`, a partial set is kept with the text it was made on (conflictKept.ts) and told again
// marked `restored`; a complete set is never kept, so a restore can never make the owner write a file.
// A choice made from the keyboard keeps the person's place: the focus goes to the Undo drawn in
// the pressed button's place, and back to Use ours after Undo.

import { For, Show, createEffect, createMemo, createSignal, on, splitProps, untrack } from "solid-js";
import type { ConflictChoice } from "@papote/plugin";
import { Button } from "../Button";
import { classes, type Native } from "../native";
import { useKept } from "../useKept";
import { choicesFor, readChoices, textHash, type KeptChoices } from "./conflictKept";
import { CONFLICT } from "./gitLook";
import { conflictCount, joinConflicts, parseConflicts, type ConflictPart } from "./gitModel";
import { GIT_WORDS } from "./gitStrings";

export interface ConflictProps extends Native<HTMLElement> {
  label: string;
  text: string;
  oursLabel?: string;
  theirsLabel?: string;
  useLabels?: readonly [string, string, string];
  /** `restored`: the choices were found again under `keep`, not pressed: show the progress, never act on it as on a press. */
  onChange?: (change: { text: string; resolved: number; total: number; restored?: true }) => void;
  /**
   * The owner's name (useKept.ts): a partial set of choices is kept under it with the text it was
   * made on, and found again when that text is drawn again, then told to `onChange` with
   * `restored: true`. A complete set is not kept: the owner acts on it when it is made.
   */
  keep?: string;
}

/** Lines of context kept at each end of the text between two conflicts. */
const CONTEXT = 3;

/** The lines of a plain part to show: its first and last few, `…` for what is left out. */
export function contextOf(lines: readonly string[], first: boolean, last: boolean): string {
  const clean = lines.map((l) => l.replace(/\r$/, ""));
  const head = first ? 0 : CONTEXT;
  const tail = last ? 0 : CONTEXT;
  if (clean.length <= head + tail + 1) return clean.join("\n");
  return [...clean.slice(0, head), "…", ...clean.slice(clean.length - tail)].join("\n");
}

const plain = (lines: readonly string[]): string => lines.map((l) => l.replace(/\r$/, "")).join("\n");

export function Conflict(props: ConflictProps) {
  const [own, rest] = splitProps(props, ["label", "text", "oursLabel", "theirsLabel", "useLabels", "onChange", "keep", "class"]);
  const parts = createMemo(() => parseConflicts(own.text));
  const total = createMemo(() => conflictCount(parts()));
  const hash = createMemo(() => textHash(own.text));
  // The choices made while this is drawn, with their text; a partial set is also kept under `keep`
  // (a complete one is not: a restore must never hand the owner a set it would act on).
  const [live, setLive] = createSignal<KeptChoices | null>(null);
  const [kept, setKept] = useKept<KeptChoices | null>(() => own.keep, "choices", null, readChoices);
  const choices = createMemo(() => {
    const now = live();
    return choicesFor(now !== null && now.hash === hash() ? now : kept(), hash(), total());
  });
  // A new text starts over: the choices were about the old one. Kept ones stay with their text,
  // which a view drawn again sends back after a moment.
  createEffect(on(() => own.text, () => {
    setLive(null);
    if (own.keep === undefined) setKept(null);
  }, { defer: true }));
  const tell = (next: ReadonlyMap<number, ConflictChoice>, restored = false) => {
    own.onChange?.({ text: joinConflicts(parts(), next), resolved: next.size, total: total(), ...(restored ? { restored: true as const } : {}) });
  };
  // Choices found again for this text: the owner hears them, marked restored.
  let told: string | null = null;
  createEffect(on(hash, (h) => {
    const restored = untrack(choices);
    if (restored.size === 0 || told === h) return;
    told = h;
    untrack(() => { tell(restored, true); });
  }));
  let root: HTMLElement | undefined;
  const block = (index: number) => root?.querySelector<HTMLElement>(`[data-conflict="${String(index)}"]`) ?? null;
  const choose = (index: number, choice: ConflictChoice | null) => {
    // The pressed button is swapped for Undo (or Undo for the choices): a focus that was in the
    // block's actions goes to the button drawn in its place, never a focus that was elsewhere.
    const active = document.activeElement;
    const hadFocus = active !== null && block(index)?.querySelector("[data-conflict-actions]")?.contains(active) === true;
    const next = new Map(choices());
    if (choice === null) next.delete(index);
    else next.set(index, choice);
    told = hash();
    const entry = { hash: hash(), choices: [...next] };
    setLive(entry);
    setKept(next.size === 0 || next.size >= total() ? null : entry);
    tell(next);
    // After `onChange`: a caller that takes the file made as the new text at once has drawn it.
    if (hadFocus) focusAfter(index, choice === null ? "ours" : "undo");
  };
  /**
   * Focuses the block's `action`, or, gone, the next unresolved block's first choice (wrapping).
   * A block gone because its file was taken as the new text renumbers those after it: the next
   * one now has the gone block's number, so the search starts at it (`>=`).
   */
  const focusAfter = (index: number, action: "ours" | "undo") => {
    const there = block(index)?.querySelector<HTMLElement>(`[data-conflict-action="${action}"]`);
    if (there) { there.focus(); return; }
    const all = [...(root?.querySelectorAll<HTMLElement>('[data-conflict] [data-conflict-action="ours"]') ?? [])];
    const after = all.find((b) => Number(b.closest<HTMLElement>("[data-conflict]")?.dataset.conflict) >= index) ?? all[0];
    after?.focus();
  };
  const words = () => own.useLabels ?? [GIT_WORDS.useOurs, GIT_WORDS.useTheirs, GIT_WORDS.useBoth];
  /** Each part with the index of its conflict among the conflicts, and whether it is the first or last part. */
  const numbered = createMemo(() => {
    let n = 0;
    return parts().map((part, i, all) => ({ part, index: part.kind === "conflict" ? n++ : -1, first: i === 0, last: i === all.length - 1 }));
  });
  const resolvedLines = (part: Extract<ConflictPart, { kind: "conflict" }>, choice: ConflictChoice): string[] => {
    if (choice === "ours") return part.ours;
    if (choice === "theirs") return part.theirs;
    return [...part.ours, ...part.theirs];
  };
  return (
    <section
      {...rest}
      ref={(el) => {
        root = el;
        if (typeof rest.ref === "function") rest.ref(el);
      }}
      class={classes(CONFLICT.region, own.class)}
      aria-label={own.label}
    >
      <p class={CONFLICT.summary} role="status" aria-live="polite">{GIT_WORDS.summary(choices().size, total())}</p>
      <For each={numbered()}>
        {(entry) => (
          <Show
            when={entry.part.kind === "conflict" ? entry.part : null}
            fallback={entry.part.kind === "text" && <pre class={CONFLICT.text}>{contextOf(entry.part.lines, entry.first, entry.last)}</pre>}
          >
            {(part) => (
              <div class={CONFLICT.block} data-conflict={entry.index}>
                <div class={CONFLICT.head}>
                  <span>{GIT_WORDS.conflictOf(entry.index + 1, total())}</span>
                  <div class={CONFLICT.actions} data-conflict-actions="">
                    <Show
                      when={choices().get(entry.index)}
                      fallback={
                        <>
                          <Button size="small" onPress={() => { choose(entry.index, "ours"); }} data-conflict-action="ours">{words()[0]}</Button>
                          <Button size="small" onPress={() => { choose(entry.index, "theirs"); }} data-conflict-action="theirs">{words()[1]}</Button>
                          <Button size="small" onPress={() => { choose(entry.index, "both"); }} data-conflict-action="both">{words()[2]}</Button>
                        </>
                      }
                    >
                      <Button size="small" onPress={() => { choose(entry.index, null); }} data-conflict-action="undo">{GIT_WORDS.undo}</Button>
                    </Show>
                  </div>
                </div>
                <Show
                  when={choices().get(entry.index)}
                  fallback={
                    <div class={CONFLICT.columns}>
                      <div class={`${CONFLICT.column} ${CONFLICT.ours}`}>
                        <p class={CONFLICT.columnHead}>{own.oursLabel ?? (part().oursName || GIT_WORDS.ours)}</p>
                        <pre class={CONFLICT.code}>{plain(part().ours)}</pre>
                      </div>
                      <div class={`${CONFLICT.column} ${CONFLICT.theirs}`}>
                        <p class={CONFLICT.columnHead}>{own.theirsLabel ?? (part().theirsName || GIT_WORDS.theirs)}</p>
                        <pre class={CONFLICT.code}>{plain(part().theirs)}</pre>
                      </div>
                      <Show when={part().base}>
                        {(base) => (
                          <div class={`${CONFLICT.column} ${CONFLICT.base}`}>
                            <p class={CONFLICT.columnHead}>{part().baseName || GIT_WORDS.base}</p>
                            <pre class={CONFLICT.code}>{plain(base())}</pre>
                          </div>
                        )}
                      </Show>
                    </div>
                  }
                >
                  {(choice) => <pre class={CONFLICT.resolved}>{plain(resolvedLines(part(), choice()))}</pre>}
                </Show>
              </div>
            )}
          </Show>
        )}
      </For>
    </section>
  );
}
