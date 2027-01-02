// The `question` card (`papote.ask`): one fieldset per question, the recommended option first
// and marked, "Other" with its text, notes, Dismiss per question, Submit. A right-click on the
// waiting form offers Submit | each Dismiss, then Copy text (cardMenus.ts).

import type { AttachmentId } from "@bindings/AttachmentId";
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
  shownLabel,
  toAnswer,
  type QuestionDraft,
} from "../../state/questionForm";
import { OptionPreview, createPreviewPointer } from "./QuestionPreview";
import { questionsDismissed, questionsTitle } from "../../state/cardStrings";
import { ACTIONS, LINE_MUTED, REQ } from "./look";
import { AnswerError, CardTitle, Settled, createAnswer } from "./parts";
import { Button, Checkbox, RadioGroup, TextArea, TextField, type FullChoice } from "../lib";
import { cx } from "../lib/native";
import { MessageMarkdown } from "../dock/MessageMarkdown";
import { DraftImageStrip } from "../dock/DraftImageStrip";
import { createImageDrop } from "../dock/imageDrop";
import * as I from "../dock/imageLook";
import { AnswerImages } from "./AnswerImages";
import { imagePorts } from "../../state/attach";
import { createQuestionImages, type QuestionImages } from "../../state/questionImages";
import { SEPARATOR, contextMenu } from "../lib/contextMenu";
import { copyText } from "../lib/textMenu";
import { cardCopyEntries, questionEntries } from "./cardMenus";
import { cw } from "./cardWords";
import { cardKey, forgetWhenSettled, keptQuestionDrafts, questionDrafts } from "./keptCards";

/**
 * A question: its legend on a line of its own (floated, so it sits inside the frame), then its
 * answers, its "Other" field under the box and its notes, both fields in one size and padding.
 */
const FIELDSET = cx(
  "m-0 flex min-inline-0 flex-col gap-[0.35rem] rounded-sm border border-pending-border bg-surface px-3 py-2 [&>legend+*]:clear-both",
  "[&>.ui-text-area]:mbs-1 [&>.ui-text-area]:inline-full [&_.ui-text-area]:px-[0.5rem] [&_.ui-text-area]:py-[0.3rem]",
  "[&_.ui-text-field]:px-[0.5rem] [&_.ui-text-field]:py-[0.3rem]",
);
/** A dismissed question: its legend's words and its text struck through and muted (not its Undo button), the rest hidden. */
const DISMISSED =
  "[&>:not(legend):not([data-question-text])]:hidden [&>legend]:font-normal [&>legend]:text-muted [&>legend>span]:line-through [&>[data-question-text]]:text-muted [&>[data-question-text]]:line-through";

/** A box choice of several and what goes under it (its preview, "Other"'s field), aligned with its label. */
const BOX_CHOICE = "flex flex-col gap-[0.15rem] [&>:not(.ui-check)]:ms-[calc(1rem+var(--space-2)+0.45rem)] [&>.ui-text-field]:inline-auto";

type QuestionCardRecord = Extract<Card, { kind: "question" }>;

// The card's data is fixed once shown (wiki: The card record), so the form starts from it once.
const BLANK: QuestionDraft = { selected: [], otherOn: false, otherText: "", notes: "", dismissed: false };

function isQuestionOutcome(outcome: Card["outcome"]): outcome is QuestionOutcome {
  return outcome !== null && "answers" in outcome;
}

/** The images the outcome's `i`th answer holds (none when it holds none, or the outcome is not a question's). */
function attachmentsOf(outcome: Card["outcome"], i: number): readonly AttachmentId[] {
  return isQuestionOutcome(outcome) ? (outcome.answers[i]?.attachments ?? []) : [];
}

export function QuestionCard(props: { card: QuestionCardRecord }) {
  forgetWhenSettled(props);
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
                    <AnswerImages conversation={props.card.conversationId} attachments={attachmentsOf(outcome(), i())} />
                  </span>
                )}
              </For>
            </Settled>
          );
        }}
      </Match>
      <Match when={props.card.status === "declined"}>
        <Settled tone="no">{questionsDismissed(props.card.data.questions)}</Settled>
      </Match>
      <Match when={props.card.status === "expired"}>
        <Settled tone="no">Expired: the turn ended before an answer</Settled>
      </Match>
    </Switch>
  );
}

function QuestionForm(props: { card: QuestionCardRecord }) {
  // The half answer comes back as left (keptCards.ts): after a conversation switch or a reload.
  const key = untrack(() => cardKey(props.card));
  const labels = untrack(() => props.card.data.questions.map((q) => q.options.map((o) => o.label)));
  const [drafts, setDrafts] = createStore<QuestionDraft[]>(keptQuestionDrafts(key, labels) ?? emptyDrafts(untrack(() => props.card.data)));
  const images = untrack(() => createQuestionImages(props.card.conversationId, props.card.data.questions.length, imagePorts));
  const answer = createAnswer(() => props.card);
  const count = () => props.card.data.questions.length;
  const update = (i: number, next: QuestionDraft) => {
    setDrafts(i, next);
    questionDrafts.set(key, drafts.map((d) => ({ ...d, selected: [...d.selected] })));
  };
  /** Each question's ready images: they answer it, and go with it. */
  const ready = () => drafts.map((_, i) => images.ready(i));
  /** An image still uploading holds Submit, as it holds Send in the composer. */
  const can = () => canSubmit(drafts, ready()) && !images.uploading();
  const send = () => { if (can()) void answer.send(toAnswer(drafts, ready())); };
  const submit = (e: SubmitEvent) => {
    e.preventDefault();
    send();
  };
  return (
    <form ref={(el) => {
        contextMenu(el, () => [
          ...questionEntries(
            {
              answered: props.card.status !== "pending",
              busy: answer.busy(),
              canSubmit: can(),
              questions: props.card.data.questions.map((q, i) => ({ header: q.header, dismissed: drafts[i]?.dismissed ?? false })),
            },
            {
              submit: send,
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
            index={i()}
            images={images}
            draft={drafts[i()] ?? BLANK}
            onChange={(next) => { update(i(), next); }}
          />
        )}
      </For>
      <div class={ACTIONS}>
        <Button tone="primary" type="submit" disabled={!can() || answer.busy()} data-action="submit-answer">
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

function QuestionFieldset(props: { question: Question; index: number; images: QuestionImages; draft: QuestionDraft; onChange: (next: QuestionDraft) => void }) {
  const multi = () => props.question.multiSelect;
  // A paste or a drop of files into the question's text boxes or onto it: images only (anything else is said).
  const attach = (blobs: Blob[]) => {
    if (!props.draft.dismissed) void props.images.attach(props.index, blobs, "drop");
  };
  const drop = createImageDrop(attach, attach);
  const pictures = () => props.images.imagesOf(props.index);
  /** The answers as drawn: the recommended one (the first) marked, its label without a "(recommended)" the badge says. */
  const options = (): FullChoice[] =>
    props.question.options.map((o, i) => ({
      value: o.label,
      label: shownLabel(o.label, i === 0),
      detail: o.description || undefined,
      badge: i === 0 ? cw("question.recommended") : undefined,
    }));
  const otherField = () => (
    <TextField
      class="inline-auto"
      aria-label={`Other answer to: ${props.question.header}`}
      onPaste={drop.onPaste}
      placeholder="Other: type your own answer"
      value={props.draft.otherText}
      onInput={(text) => {
        const base = props.draft.otherOn ? props.draft : chooseOther(props.draft, multi());
        props.onChange({ ...base, otherText: text });
      }}
    />
  );
  const bodyId = createUniqueId();
  // The preview shown under its option (QuestionPreview.tsx): the one hovered, else focused, else
  // the chosen one (of several, the one last ticked).
  const previewBase = createUniqueId();
  const pointer = createPreviewPointer();
  const [lastTicked, setLastTicked] = createSignal<string | null>(null);
  const chosen = (): string | null => {
    if (multi()) return lastTicked();
    return props.draft.otherOn ? null : (props.draft.selected[0] ?? null);
  };
  const previewOf = (value: string) => {
    const i = props.question.options.findIndex((o) => o.label === value);
    const text = props.question.options[i]?.preview;
    return text ? { id: `${previewBase}-${i}`, text } : null;
  };
  const preview = (value: string) => (
    <Show when={previewOf(value)}>{(p) => <OptionPreview id={p().id} option={value} text={p().text} shown={pointer.showing(chosen()) === value} />}</Show>
  );
  return (
    <fieldset
      class={cx(FIELDSET, props.draft.dismissed && DISMISSED, drop.dragging() && I.DROPPING)}
      aria-describedby={bodyId}
      data-dismissed={props.draft.dismissed ? "" : undefined}
      data-dropping={drop.dragging() ? "" : undefined}
      onDragEnter={drop.onDragEnter}
      onDragOver={drop.onDragOver}
      onDragLeave={drop.onDragLeave}
      onDrop={drop.onDrop}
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
            {...pointer.on}
            label={props.question.header}
            value={props.draft.otherOn ? OTHER : props.draft.selected[0]}
            options={[...options(), { value: OTHER, label: cw("question.other") }]}
            after={(o) => (o.value === OTHER ? otherField() : preview(o.value))}
            describedBy={(o) => previewOf(o.value)?.id}
            onChange={(value) => {
              props.onChange(value === OTHER ? chooseOther(props.draft, false, true) : choose(props.draft, value, false));
            }}
          />
        }
      >
        <fieldset {...pointer.on} class="flex flex-col gap-[2px] m-0 min-inline-0 border-0 p-0" aria-label={props.question.header}>
          <For each={options()}>
            {(o) => (
              <div class={BOX_CHOICE} data-value={o.value}>
                <Checkbox
                  framed
                  label={o.label}
                  detail={o.detail}
                  badge={o.badge}
                  checked={props.draft.selected.includes(o.value)}
                  aria-describedby={previewOf(o.value)?.id}
                  onChange={(checked) => {
                    setLastTicked(checked ? o.value : null);
                    props.onChange(choose(props.draft, o.value, true));
                  }}
                />
                {preview(o.value)}
              </div>
            )}
          </For>
          <div class={BOX_CHOICE} data-value={OTHER}>
            <Checkbox
              framed
              label={cw("question.other")}
              checked={props.draft.otherOn}
              onChange={(checked) => { props.onChange(chooseOther(props.draft, true, checked)); }}
            />
            {otherField()}
          </div>
        </fieldset>
      </Show>
      <TextArea
        rows={1}
        aria-label={cw("question.notesOn", { header: props.question.header })}
        placeholder={cw("question.notes")}
        value={props.draft.notes}
        onPaste={drop.onPaste}
        onInput={(notes) => { props.onChange({ ...props.draft, notes }); }}
      />
      <Show when={pictures().length > 0}>
        <DraftImageStrip images={pictures()} onRemove={(key) => { props.images.remove(props.index, key); }} />
      </Show>
      <Show when={props.images.noticeOf(props.index)}>
        {(m) => <p class={I.NOTICE} role="alert" data-image-notice>{m()}</p>}
      </Show>
    </fieldset>
  );
}
