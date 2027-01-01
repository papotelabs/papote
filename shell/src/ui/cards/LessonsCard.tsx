// The `lessons` card (mockups: learning/Lessons card, learning/Lessons card answered; wiki: Learning
// from conversations, 1. What the person does and 4. Safety): the teacher's proposed edits to what
// agents are told. Each lesson shows its finding, a link to the message it comes from, the file it
// edits and the exact change; Edit changes the text before it is applied (the link stays), Apply and
// Skip choose. The answer goes once every lesson has a choice, or at once with Apply all / Skip all.
// Nothing is written before: the core writes on Apply, whatever the approval mode. No Undo: the way
// back is the workspace's own history. Each lesson also has an optional reply box, sent to the teacher
// as the answer's `comment` (typing never sends; type it before the last choice) and shown after.
// While that box holds a reply, the lesson's Skip is Send: the choice `discuss`, which writes nothing
// and sends the lesson back to the teacher with the reply, and with the person's edit as their draft.
// A discussion needs its reply: clearing the box takes that choice back.

import type { Card } from "@bindings/Card";
import type { Lesson } from "@bindings/Lesson";
import type { LessonChoice } from "@bindings/LessonChoice";
import type { LessonOutcome } from "@bindings/LessonOutcome";
import { For, Index, Match, Show, Switch, createSignal, untrack } from "solid-js";
import { entryTarget, followLink } from "../../state/router";
import { Button, Glyph, TextArea } from "../lib";
import { cx } from "../lib/native";
import { ACTIONS, LINE_MUTED, REQ } from "./look";
import { AnswerError, CardTitle, Settled, createAnswer } from "./parts";
import { cardKey, forgetWhenSettled, keptLessonsDraft, lessonsDrafts } from "./keptCards";

type LessonsRecord = Extract<Card, { kind: "lessons" }>;

const INSTRUCTIONS = ".papote/instructions.md";
const NEXT_STEP = "Applied lessons reach running conversations from their next step.";

const DIFF = "m-0 overflow-auto rounded-sm border border-border bg-code-bg font-mono text-[0.7rem] leading-[1.55] whitespace-pre-wrap [overflow-wrap:anywhere]";
const DEL = "block bg-bad-bg px-2 text-bad-text";
const ADD = "block bg-ok-bg px-2 text-ok-text";
const TARGET = "inline-flex items-center gap-1 self-start rounded-sm border border-border bg-surface-2 px-[0.4rem] py-[0.1rem] font-mono text-[0.7rem]";
const LESSON = "flex flex-col gap-2 border-bs border-border pbs-2";

/** What the pending card says of a lesson's choice, beside its buttons. */
const CHOSEN: Record<LessonChoice, string> = {
  apply: "Will be applied",
  skip: "Will be skipped",
  discuss: "Will be sent to the teacher",
};

/** The lines removed and added: `old` as `-`, `new` as `+`. */
function DiffLines(props: { old: string; text: string }) {
  const lines = (t: string) => (t === "" ? [] : t.replace(/\n$/, "").split("\n"));
  return (
    <pre class={DIFF} data-diff="">
      <For each={lines(props.old)}>{(l) => <span class={DEL}>- {l}</span>}</For>
      <For each={lines(props.text)}>{(l) => <span class={ADD}>+ {l}</span>}</For>
    </pre>
  );
}

function Source(props: { lesson: Lesson; workspace: string | null }) {
  const href = () => entryTarget(props.lesson.source.conversation, props.workspace, props.lesson.source.message);
  return (
    <a
      class="text-xs"
      href={href()}
      data-source={props.lesson.source.message}
      onClick={(e) => { followLink(e, href()); }}
    >
      the message
    </a>
  );
}

function Target(props: { lesson: Lesson }) {
  const plugin = () => props.lesson.target === INSTRUCTIONS && /^\+?[ \t]*##[ \t]+\S+\.\S/m.test(props.lesson.new);
  return (
    <div class="flex flex-wrap items-center gap-2">
      <span class={TARGET} data-target={props.lesson.target}><Glyph name="file-text" />{props.lesson.target}</span>
      <Show when={plugin()}>
        <span class={LINE_MUTED}>a plugin's agent is never edited: its lesson goes here</span>
      </Show>
    </div>
  );
}

export function LessonsCard(props: { card: LessonsRecord; workspace: string | null }) {
  forgetWhenSettled(props);
  return (
    <Show when={props.card.status === "pending"} fallback={<Answered card={props.card} workspace={props.workspace} />}>
      <Pending card={props.card} workspace={props.workspace} />
    </Show>
  );
}

function Pending(props: { card: LessonsRecord; workspace: string | null }) {
  const lessons = () => props.card.data.lessons;
  const answer = createAnswer(() => props.card);
  // The half answer comes back as left (keptCards.ts): after a conversation switch or a reload.
  const key = untrack(() => cardKey(props.card));
  const kept = untrack(() => keptLessonsDraft(key, lessons().length));
  const [choices, setChoicesNow] = createSignal<(LessonChoice | null)[]>(kept?.choices ?? lessons().map(() => null));
  const [texts, setTextsNow] = createSignal<(string | null)[]>(kept?.texts ?? lessons().map(() => null));
  const [comments, setCommentsNow] = createSignal<string[]>(kept?.comments ?? lessons().map(() => ""));
  const [editing, setEditingNow] = createSignal<number | null>(kept?.editing ?? null);
  const keep = () => { lessonsDrafts.set(key, { choices: choices(), texts: texts(), comments: comments(), editing: editing() }); };
  const setChoices = (v: (LessonChoice | null)[]) => { setChoicesNow(v); keep(); };
  const setTexts = (v: (string | null)[]) => { setTextsNow(v); keep(); };
  const setComments = (v: string[]) => { setCommentsNow(v); keep(); };
  const setEditing = (v: number | null) => { setEditingNow(v); keep(); };

  const send = (all: LessonChoice[]) => {
    void answer.send({
      kind: "lessons",
      lessons: all.map((choice, i) => {
        const text = texts()[i];
        const comment = (comments()[i] ?? "").trim();
        return {
          choice,
          ...(text !== null && text !== undefined && choice !== "skip" ? { text } : {}),
          ...(comment !== "" ? { comment } : {}),
        };
      }),
    });
  };
  const choose = (i: number, choice: LessonChoice) => {
    const next = choices().map((c, j) => (j === i ? choice : c));
    setChoices(next);
    setEditing(null);
    if (next.every((c): c is LessonChoice => c !== null)) send(next);
  };
  const setText = (i: number, t: string) => { setTexts(texts().map((x, j) => (j === i ? t : x))); };
  const replied = (i: number) => (comments()[i] ?? "").trim() !== "";
  /** The choice beside Apply: Skip, or Send (`discuss`) while the lesson's reply box holds a reply. */
  const other = (i: number): LessonChoice => (replied(i) ? "discuss" : "skip");
  const setComment = (i: number, v: string) => {
    setComments(comments().map((x, j) => (j === i ? v : x)));
    // The core refuses a discussion without a reply: once the reply is cleared, the lesson has no choice again.
    if (!replied(i) && choices()[i] === "discuss") setChoices(choices().map((c, j) => (j === i ? null : c)));
  };

  return (
    <fieldset class={cx(REQ, "min-inline-0")} aria-label={props.card.data.title} data-lessons={lessons().length}>
      <CardTitle icon={<Glyph name="graduation-cap" />} kind="lessons">
        <span>{props.card.data.title} ({lessons().length} found)</span>
      </CardTitle>
      <Index each={lessons()}>
        {(lesson, i) => (
          <div class={LESSON} data-lesson={i} data-choice={choices()[i] ?? "none"}>
            <div class="flex flex-wrap items-baseline justify-between gap-2">
              <b class="text-sm">{i + 1}. {lesson().finding}</b>
              <Source lesson={lesson()} workspace={props.workspace} />
            </div>
            <Target lesson={lesson()} />
            <DiffLines old={lesson().old} text={texts()[i] ?? lesson().new} />
            <Show when={editing() === i}>
              <TextArea
                aria-label={`Lesson ${String(i + 1)}'s text`}
                value={texts()[i] ?? lesson().new}
                rows={4}
                onInput={(v) => { setText(i, v); }}
              />
            </Show>
            <TextArea
              aria-label={`Lesson ${String(i + 1)}'s reply`}
              placeholder="Reply to the teacher (optional)"
              value={comments()[i] ?? ""}
              rows={2}
              disabled={answer.busy()}
              onInput={(v) => { setComment(i, v); }}
            />
            <div class={cx(ACTIONS, "justify-end")}>
              <Show when={choices()[i]}>
                {(c) => <span class={LINE_MUTED} data-chosen="">{CHOSEN[c()]}</span>}
              </Show>
              <Button emphasis="low" disabled={answer.busy()} data-action="edit" aria-expanded={editing() === i} onPress={() => { setEditing(editing() === i ? null : i); }}>
                <Glyph name="pencil" /> {editing() === i ? "Done" : "Edit"}
              </Button>
              <Button emphasis="low" disabled={answer.busy()} data-action={other(i)} aria-pressed={choices()[i] === other(i)} onPress={() => { choose(i, other(i)); }}>
                {other(i) === "discuss" ? "Send" : "Skip"}
              </Button>
              <Button tone="primary" disabled={answer.busy()} data-action="apply" aria-pressed={choices()[i] === "apply"} onPress={() => { choose(i, "apply"); }}>Apply</Button>
            </div>
          </div>
        )}
      </Index>
      <div class={cx(LESSON, "flex-row flex-wrap items-center justify-between")}>
        <span class={LINE_MUTED}>{NEXT_STEP}</span>
        <div class={ACTIONS}>
          <Button disabled={answer.busy()} data-action="skip-all" onPress={() => { send(lessons().map(() => "skip")); }}>Skip all</Button>
          <Button tone="primary" disabled={answer.busy()} data-action="apply-all" onPress={() => { send(lessons().map((_, i) => choices()[i] ?? "apply")); }}>Apply all</Button>
        </div>
      </div>
      <AnswerError error={answer.error()} />
    </fieldset>
  );
}

const RESULT: Record<LessonOutcome["result"], { label: string; tone: string }> = {
  applied: { label: "Applied", tone: "text-ok-text" },
  skipped: { label: "Skipped", tone: "text-muted" },
  failed: { label: "Not written", tone: "text-bad-text" },
  discussed: { label: "Sent to the teacher", tone: "text-accent-text" },
};

function Answered(props: { card: LessonsRecord; workspace: string | null }) {
  const outcomes = (): LessonOutcome[] => {
    const o = props.card.outcome;
    return o !== null && typeof o === "object" && "lessons" in o ? o.lessons : [];
  };
  const count = (result: LessonOutcome["result"]) => outcomes().filter((o) => o.result === result).length;
  const applied = () => count("applied");
  const discussed = () => count("discussed");
  return (
    <Switch>
      <Match when={props.card.status === "expired"}>
        <Settled tone="no"><span>Expired: the turn ended before an answer · nothing was written</span></Settled>
      </Match>
      <Match when={outcomes().length === props.card.data.lessons.length}>
        <div class="m-0 flex flex-col gap-2 rounded-md border border-border bg-surface p-3 text-sm" data-lessons-answered="">
          <CardTitle icon={<Glyph name="graduation-cap" />} kind="lessons">
            <span>{props.card.data.title}</span>
          </CardTitle>
          <Index each={props.card.data.lessons}>
            {(lesson, i) => {
              const o = () => outcomes()[i];
              const r = () => RESULT[o()?.result ?? "skipped"];
              return (
                <div class={cx(LESSON, o()?.result === "skipped" ? "opacity-60" : "")} data-lesson={i} data-result={o()?.result}>
                  <div class="flex flex-wrap items-baseline justify-between gap-2">
                    <b class="text-sm">{i + 1}. {lesson().finding}</b>
                    <span class={cx("text-xs font-semibold", r().tone)}>
                      {o()?.text !== undefined && o()?.result === "applied" ? "Edited, applied" : r().label}
                    </span>
                  </div>
                  <Target lesson={lesson()} />
                  <Show when={o()?.result !== "skipped" && o()?.result !== "discussed"} fallback={<span class={LINE_MUTED}>Nothing was written.</span>}>
                    <DiffLines old={lesson().old} text={o()?.text ?? lesson().new} />
                  </Show>
                  <Show when={o()?.result === "discussed" ? o()?.text : undefined}>
                    {(draft) => (
                      <>
                        <span class={LINE_MUTED} data-draft="">Your draft:</span>
                        <DiffLines old={lesson().old} text={draft()} />
                      </>
                    )}
                  </Show>
                  <Show when={o()?.comment}>
                    {(c) => <span class={cx(LINE_MUTED, "[overflow-wrap:anywhere] whitespace-pre-wrap")} data-comment="">You replied: {c()}</span>}
                  </Show>
                  <Show when={o()?.reason}>{(why) => <span class="text-xs text-bad-text">{why()}</span>}</Show>
                </div>
              );
            }}
          </Index>
          <span class={LINE_MUTED} data-tally="">
            {applied()} applied, <Show when={discussed() > 0}>{discussed()} sent to the teacher, </Show>
            {props.card.data.lessons.length - applied() - discussed()} not.{applied() > 0 ? ` ${NEXT_STEP}` : ""}
          </span>
        </div>
      </Match>
      <Match when={true}>
        <Settled tone="no">{props.card.fallback || "Lessons: answered"}</Settled>
      </Match>
    </Switch>
  );
}
