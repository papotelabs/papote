// The `question` card (`papote.ask`): one fieldset per question, the recommended option first
// and marked, "Other" with its text, notes, Dismiss per question, Submit. A right-click on the
// waiting form offers Submit | each Dismiss, then Copy text (cardMenus.ts).

import type { Card } from "@bindings/Card";
import type { Question } from "@bindings/Question";
import type { QuestionOutcome } from "@bindings/QuestionOutcome";
import { For, Match, Show, Switch, createSignal, createUniqueId, untrack } from "solid-js";
import { createStore } from "solid-js/store";
import {
  answerParts,
  canSubmit,
  choose,
  chooseOther,
  emptyDrafts,
  toAnswer,
  type QuestionDraft,
} from "../../state/questionForm";
import { questionsDismissed, questionsTitle } from "../../state/cardStrings";
import { ACTIONS, LINE_MUTED, REQ } from "./look";
import { AnswerError, CardTitle, Settled, createAnswer } from "./parts";
import { Button, Checkbox, RadioGroup, TextArea, TextField, type FullChoice } from "../lib";
import { cx } from "../lib/native";
import { MessageMarkdown } from "../dock/MessageMarkdown";
import { SEPARATOR, contextMenu } from "../lib/contextMenu";
import { copyText } from "../lib/textMenu";
import { cardCopyEntries, questionEntries } from "./cardMenus";
import { cw } from "./cardWords";

/**
 * A question: its legend on a line of its own (floated, so it sits inside the frame), then its
 * answers, its "Other" field under the box and its notes, the size of the card's small text.
 */
const FIELDSET = cx(
  "m-0 flex flex-col gap-[0.35rem] rounded-sm border border-pending-border bg-surface px-3 py-2 [&>legend+*]:clear-both",
  "[&>.ui-text-area]:mbs-1 [&>.ui-text-area]:inline-full [&>.ui-text-area]:px-[0.5rem] [&>.ui-text-area]:py-[0.3rem] [&>.ui-text-area]:text-xs",
);
/** A dismissed question: its legend's words and its text struck through and muted (not its Undo button), the rest hidden. */
const DISMISSED =
  "[&>:not(legend):not([data-question-text])]:hidden [&>legend]:font-normal [&>legend]:text-muted [&>legend>span]:line-through [&>[data-question-text]]:text-muted [&>[data-question-text]]:line-through";

/** An option's preview (Markdown), under the answers: the card's small text in a quiet frame. */
const PREVIEW = "min-inline-0 rounded-sm border border-border bg-surface-2 px-3 py-2 text-xs";

/** The mark on the first answer, the one the Assistant recommends. */
const RECOMMENDED = "Recommended";

type QuestionCardRecord = Extract<Card, { kind: "question" }>;

// The card's data is fixed once shown (wiki: The card record), so the form starts from it once.
const BLANK: QuestionDraft = { selected: [], otherOn: false, otherText: "", notes: "", dismissed: false };

function isQuestionOutcome(outcome: Card["outcome"]): outcome is QuestionOutcome {
  return outcome !== null && "answers" in outcome;
}

export function QuestionCard(props: { card: QuestionCardRecord }) {
  return (
    <Switch>
      <Match when={props.card.status === "pending"}>
        <QuestionForm card={props.card} />
      </Match>
      <Match when={props.card.status === "answered" && props.card.outcome}>
        {(outcome) => {
          const parts = () => {
            const o = outcome();
            return isQuestionOutcome(o) ? answerParts(props.card.data, o.answers) : [];
          };
          // As the mockup: "✓ You answered: **Grace** 5 seconds · **Tests** …".
          return (
            <Settled tone="ok">
              ✓ You answered:
              <For each={parts()}>
                {(p, i) => (
                  <span>
                    <Show when={i() > 0}>· </Show>
                    <b>{p.header}</b> {p.text}
                  </span>
                )}
              </For>
            </Settled>
          );
        }}
      </Match>
      <Match when={props.card.status === "declined"}>
        <Settled tone="no">{questionsDismissed(props.card.data.questions.length)}</Settled>
      </Match>
      <Match when={props.card.status === "expired"}>
        <Settled tone="no">Expired: the turn ended before an answer</Settled>
      </Match>
    </Switch>
  );
}

function QuestionForm(props: { card: QuestionCardRecord }) {
  const [drafts, setDrafts] = createStore<QuestionDraft[]>(emptyDrafts(untrack(() => props.card.data)));
  const answer = createAnswer(() => props.card);
  const count = () => props.card.data.questions.length;
  const update = (i: number, next: QuestionDraft) => { setDrafts(i, next); };
  const submit = (e: SubmitEvent) => {
    e.preventDefault();
    if (canSubmit(drafts)) void answer.send(toAnswer(drafts));
  };
  return (
    <form ref={(el) => {
        contextMenu(el, () => [
          ...questionEntries(
            {
              answered: props.card.status !== "pending",
              busy: answer.busy(),
              canSubmit: canSubmit(drafts),
              questions: props.card.data.questions.map((q, i) => ({ header: q.header, dismissed: drafts[i]?.dismissed ?? false })),
            },
            {
              submit: () => { if (canSubmit(drafts)) void answer.send(toAnswer(drafts)); },
              toggle: (i) => { const d = drafts[i]; if (d) update(i, { ...d, dismissed: !d.dismissed }); },
            },
          ),
          SEPARATOR,
          ...cardCopyEntries(props.card, (t) => { void copyText(t); }),
        ]);
      }} class={REQ} aria-label={questionsTitle(count())} onSubmit={submit}>
      <CardTitle icon="?" kind="question">
        <span>{questionsTitle(count())}</span>
      </CardTitle>
      <For each={props.card.data.questions}>
        {(q, i) => (
          <QuestionFieldset
            question={q}
            draft={drafts[i()] ?? BLANK}
            onChange={(next) => { update(i(), next); }}
          />
        )}
      </For>
      <div class={ACTIONS}>
        <Button tone="primary" type="submit" disabled={!canSubmit(drafts) || answer.busy()} data-action="submit-answer">
          Submit
        </Button>
        <span class={LINE_MUTED}>Dismissing every question declines the card.</span>
      </div>
      <AnswerError error={answer.error()} />
    </form>
  );
}

/** The radio value of "Other": an option's value is its label, and a label is never this. */
const OTHER = "\u0000other";

function QuestionFieldset(props: { question: Question; draft: QuestionDraft; onChange: (next: QuestionDraft) => void }) {
  const multi = () => props.question.multiSelect;
  /** The answers as drawn: the recommended one (the first) marked. */
  const options = (): FullChoice[] =>
    props.question.options.map((o, i) => ({ value: o.label, label: o.label, detail: o.description || undefined, badge: i === 0 ? RECOMMENDED : undefined }));
  const otherField = () => (
    <TextField
      class="inline-auto"
      aria-label={`Other answer to: ${props.question.header}`}
      placeholder="Other: type your own answer"
      value={props.draft.otherText}
      onInput={(text) => {
        const base = props.draft.otherOn ? props.draft : chooseOther(props.draft, multi());
        props.onChange({ ...base, otherText: text });
      }}
    />
  );
  const bodyId = createUniqueId();
  // The preview shown beside the option: the chosen one, or the one last ticked of several. With the
  // keyboard a radio's choice follows the focus, so it is the focused option's.
  const [lastTicked, setLastTicked] = createSignal<string | null>(null);
  const previewOf = () => {
    const single = props.draft.otherOn ? null : props.draft.selected[0];
    const label = multi() ? lastTicked() : single;
    const option = props.question.options.find((o) => o.label === label);
    return option?.preview ? { label: option.label, text: option.preview } : null;
  };
  return (
    <fieldset
      class={cx(FIELDSET, props.draft.dismissed && DISMISSED)}
      aria-describedby={bodyId}
      data-dismissed={props.draft.dismissed ? "" : undefined}
    >
      <legend class="float-start flex inline-full flex-wrap items-center gap-2 p-0 text-sm font-semibold">
        <span class="rounded-pill border border-pending-border bg-pending-bg px-[0.45rem] text-xs font-semibold text-pending-text">{props.question.header}</span>
        <Show when={multi()}><span class="text-xs font-normal text-muted">Choose any</span></Show>
        <Button
          emphasis="low"
          class="ms-auto"
          aria-pressed={props.draft.dismissed}
          onPress={() => { props.onChange({ ...props.draft, dismissed: !props.draft.dismissed }); }}
        >
          {props.draft.dismissed ? "Undo dismiss" : "Dismiss"}
        </Button>
      </legend>
      <div id={bodyId} data-question-text="" class="min-inline-0 text-sm font-normal">
        <MessageMarkdown text={props.question.question} />
      </div>
      <Show
        when={multi()}
        fallback={
          <RadioGroup
            label={props.question.header}
            value={props.draft.otherOn ? OTHER : props.draft.selected[0]}
            options={[...options(), { value: OTHER, label: "Other" }]}
            after={(o) => (o.value === OTHER ? otherField() : null)}
            onChange={(value) => {
              props.onChange(value === OTHER ? chooseOther(props.draft, false, true) : choose(props.draft, value, false));
            }}
          />
        }
      >
        <fieldset class="flex flex-col gap-[2px] m-0 min-inline-0 border-0 p-0" aria-label={props.question.header}>
          <For each={options()}>
            {(o) => (
              <Checkbox
                label={o.label}
                detail={o.detail}
                badge={o.badge}
                checked={props.draft.selected.includes(o.value)}
                onChange={(checked) => {
                  setLastTicked(checked ? o.value : null);
                  props.onChange(choose(props.draft, o.value, true));
                }}
              />
            )}
          </For>
          <div class="flex flex-col gap-[0.15rem] [&>.ui-text-field]:ms-[calc(1rem+var(--space-2)+0.45rem)] [&>.ui-text-field]:inline-auto">
            <Checkbox
              label="Other"
              checked={props.draft.otherOn}
              onChange={(checked) => { props.onChange(chooseOther(props.draft, true, checked)); }}
            />
            {otherField()}
          </div>
        </fieldset>
      </Show>
      <Show when={previewOf()}>
        {(p) => (
          <section class={PREVIEW} aria-label={cw("question.preview", { label: p().label })} data-question-preview="">
            <MessageMarkdown text={p().text} />
          </section>
        )}
      </Show>
      <TextArea
        rows={1}
        aria-label={cw("question.notesOn", { header: props.question.header })}
        placeholder={cw("question.notes")}
        value={props.draft.notes}
        onInput={(notes) => { props.onChange({ ...props.draft, notes }); }}
      />
    </fieldset>
  );
}
