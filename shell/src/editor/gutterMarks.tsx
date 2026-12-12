// The marks of one gutter line (wiki: Code editor widget, "Extension points"): one button per
// contributor's mark, side by side, each with its own action: a link followed, a `handler` told to
// the view as the editor's `action` event, or a `card` of data opened as a popover under it. A line
// with no mark of a contributor shows its worst diagnostic's icon, which does nothing.

import type { ActionCardEntry, EditorAction, DiagnosticSeverity, Tone } from "@papote/plugin";
import { For, Show, createSignal } from "solid-js";
import { Button, IconButton } from "../ui/lib/Button";
import { Glyph } from "../ui/lib/Icon";
import { Popover } from "../ui/lib/Menu";
import { follow, linkOf } from "./extensionActions";
import type { GutterMark } from "./extensionItems";
import { t } from "./strings";

/** At most this many marks of one line are drawn; the last drawn one's title and name list the rest. */
export const MAX_LINE_MARKS = 3;

/** What a mark needs beside its own fields: whose it is, and where it stands. */
export type LineMark = GutterMark & { plugin: string };

export interface DiagnosticLook {
  severity: DiagnosticSeverity;
  title: string;
  icon: string;
  tone: Tone;
}

type Emit = (name: string, payload: unknown) => void;

/** The `action` event a handler action sends. */
export function actionPayload(plugin: string, line: number, handler: string, args: Record<string, unknown> | undefined): { plugin: string; handler: string; args?: Record<string, unknown>; line: number } {
  return args ? { plugin, handler, args, line } : { plugin, handler, line };
}

/** What pressing a mark does, by its action's kind. */
function pressOf(mark: LineMark, line: number, emit: Emit): (() => void) | null {
  const action: EditorAction | null = mark.action;
  if (!action) return null;
  const link = linkOf(action);
  if (link) return () => { follow(link); };
  if ("handler" in action) return () => { emit("action", actionPayload(mark.plugin, line, action.handler, action.args)); };
  return null;
}

/** One mark: a button when it does something, else a picture. */
function Mark(props: { mark: LineMark; line: number; title: string; emit: Emit }) {
  const [open, setOpen] = createSignal(false);
  const [anchor, setAnchor] = createSignal<HTMLElement>();
  const card = () => (props.mark.action && "card" in props.mark.action ? props.mark.action.card : null);
  const press = () => pressOf(props.mark, props.line, props.emit);
  const classOf = () => `cm-ext-mark cm-ext-tone-${props.mark.tone}`;
  const run = (entry: ActionCardEntry) => {
    setOpen(false);
    const link = entry.link === undefined ? null : linkOf({ link: entry.link });
    if (link) follow(link);
    else if (entry.handler) props.emit("action", actionPayload(props.mark.plugin, props.line, entry.handler, entry.args));
  };
  return (
    <Show
      when={card() ?? press()}
      fallback={
        <span class={classOf()} role="img" title={props.title} aria-label={props.title} data-plugin={props.mark.plugin}>
          <Glyph name={props.mark.icon} />
        </span>
      }
    >
      <IconButton
        icon={props.mark.icon}
        label={props.title}
        size="small"
        tone={props.mark.tone}
        class="cm-ext-mark"
        tabIndex={-1}
        aria-haspopup={card() ? "dialog" : undefined}
        data-plugin={props.mark.plugin}
        ref={setAnchor}
        onPress={() => {
          if (card()) setOpen(!open());
          else press()?.();
        }}
      />
      <Show when={card()}>
        {(c) => (
          <Popover open={open()} anchor={anchor()} label={c().title} placement="bottom-start" width={18} onClose={() => { setOpen(false); }}>
            <div class="flex flex-col gap-2 p-3 text-sm">
              <strong>{c().title}</strong>
              <Show when={c().text}>{(text) => <span class="whitespace-pre-wrap [overflow-wrap:anywhere] text-muted">{text()}</span>}</Show>
              <For each={(c().items ?? []).slice(0, 8)}>{(entry) => <Button size="small" icon={entry.icon} onPress={() => { run(entry); }}>{entry.label}</Button>}</For>
            </div>
          </Popover>
        )}
      </Show>
    </Show>
  );
}

/** A mark's title; the last one drawn also names the marks left out, so none is lost. */
export function markTitle(marks: readonly LineMark[], index: number, titleOf: (mark: LineMark) => string): string {
  const mark = marks[index];
  if (!mark) return "";
  const own = titleOf(mark);
  const rest = marks.slice(MAX_LINE_MARKS);
  return index === MAX_LINE_MARKS - 1 && rest.length > 0 ? t("ext.markerMore", { title: own, more: rest.map(titleOf).join("; ") }) : own;
}

/** The whole marker of a line: its marks (up to {@link MAX_LINE_MARKS}), or the diagnostic's icon. */
export function GutterMarks(props: { marks: readonly LineMark[]; diagnostic: DiagnosticLook | null; line: number; titleOf: (mark: LineMark) => string; emit: Emit }) {
  return (
    <>
      <For each={props.marks.slice(0, MAX_LINE_MARKS)}>
        {(mark, i) => <Mark mark={mark} line={props.line} title={markTitle(props.marks, i(), props.titleOf)} emit={props.emit} />}
      </For>
      <Show when={props.marks.length === 0 ? props.diagnostic : null}>
        {(d) => (
          <span class={`cm-ext-mark cm-ext-tone-${d().tone}`} role="img" title={d().title} aria-label={d().title} data-severity={d().severity}>
            <Glyph name={d().icon} />
          </span>
        )}
      </Show>
    </>
  );
}
