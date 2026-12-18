// The confirmation before the teacher runs (mockup: learning/Learn from conversations): the
// conversations it will read, the model (the teacher's default, the `best` tier, or any configured
// one), the estimated cost, then Cancel and Start learning. Opened by the ⋯ menu's "Learn from this
// conversation" and the list selection's "Learn from them" (state/learn.ts); mounted once (App.tsx).

import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { LearnEstimate } from "@bindings/LearnEstimate";
import { For, Show, createEffect, createSignal, on } from "solid-js";
import { choices } from "../../state/choices";
import { messageOf } from "../../state/client";
import { closeLearn, estimateLearning, learnRequest, startLearning } from "../../state/learn";
import { estimateText } from "../../state/learnOffers";
import { Button, Dialog, Glyph, Select } from "../lib";
import { InvestigateError } from "../InvestigateButton";

/** The model choice's value for the teacher's own default. */
const DEFAULT = "";

export function LearnDialog() {
  const [model, setModel] = createSignal(DEFAULT);
  const [estimate, setEstimate] = createSignal<LearnEstimate | null>(null);
  const [estimateError, setEstimateError] = createSignal<string | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);

  const choice = (): ChoicePatch | undefined => {
    const v = model();
    if (v === DEFAULT) return undefined;
    const slash = v.indexOf("/");
    return { provider: v.slice(0, slash), model: v.slice(slash + 1) };
  };
  const options = () => [
    { value: DEFAULT, label: "Teacher's default (best)" },
    ...(choices.options?.providers ?? []).flatMap((p) =>
      p.models.map((m) => ({ value: `${p.id}/${m.id}`, label: `${p.label} · ${m.label}`, group: p.label })),
    ),
  ];

  // A new request starts on the default model; each change of model asks for the estimate again.
  createEffect(on(learnRequest, () => { setModel(DEFAULT); setError(null); setBusy(false); }));
  createEffect(on([learnRequest, model], ([r, asked]) => {
    setEstimate(null);
    setEstimateError(null);
    if (r === null) return;
    // An answer for an earlier request or model, landing after the newer one's, is dropped.
    const current = () => learnRequest() === r && model() === asked;
    estimateLearning(r, choice()).then(
      (e) => { if (current()) setEstimate(e); },
      (err: unknown) => { if (current()) setEstimateError(messageOf(err)); },
    );
  }));

  const start = () => {
    const r = learnRequest();
    if (r === null || busy()) return;
    setBusy(true);
    setError(null);
    startLearning(r, choice()).then(
      () => { closeLearn(); },
      (err: unknown) => { setError(messageOf(err)); setBusy(false); },
    );
  };
  const count = () => learnRequest()?.rows.length ?? 0;

  return (
    <Dialog
      open={learnRequest() !== null}
      title={count() === 1 ? "Learn from this conversation" : `Learn from ${String(count())} conversations`}
      data-dialog="learn"
      data-count={count()}
      onClose={() => { if (!busy()) closeLearn(); }}
    >
      <p class="m-0 text-sm">
        The teacher reads only {count() === 1 ? "this conversation" : "these"} and proposes changes to what your agents are told. Nothing is written until you apply it.
      </p>
      <ul class="m-0 flex flex-col gap-1 p-0 text-sm" aria-label="Selected conversations">
        <For each={learnRequest()?.rows ?? []}>
          {(c) => (
            <li class="flex items-center gap-2 list-none" data-conversation={c.id}>
              <Glyph name="message-square" />
              <span class="flex-1 truncate">{c.title || "Untitled"}</span>
              <Show when={c.messageCount !== undefined}>
                <span class="text-xs text-muted">{c.messageCount} messages</span>
              </Show>
            </li>
          )}
        </For>
      </ul>
      <Select label="Model" value={model()} options={options()} disabled={busy()} data-field="learn-model" onChange={setModel} />
      <output class="m-0 text-sm block" data-estimate="">
        <Show when={estimate()} fallback={estimateError() ? `The cost could not be estimated: ${estimateError() ?? ""}` : "Estimating the cost…"}>
          {(e) => <>Estimated cost: {estimateText(e())} <span class="text-xs text-muted">on {e().model}</span></>}
        </Show>
      </output>
      <Show when={estimate() === null ? estimateError() : null}>
        {(m) => <InvestigateError surface="conversation-panel" area="Learn dialog: cost estimate" message={`The cost could not be estimated: ${m()}`} />}
      </Show>
      <Show when={error()}>{(m) => <><p class="m-0 text-xs text-bad-text" role="alert">{m()}</p><InvestigateError surface="conversation-panel" area="Learn dialog" message={m()} /></>}</Show>
      <div class="flex items-center justify-end gap-2">
        <Button emphasis="low" disabled={busy()} data-action="cancel-learn" onPress={() => { closeLearn(); }}>Cancel</Button>
        <Button tone="primary" disabled={busy()} data-action="start-learning" onPress={start}>
          <Glyph name="graduation-cap" /> {busy() ? "Starting…" : "Start learning"}
        </Button>
      </div>
    </Dialog>
  );
}
