// `ui-path-field`: a text field showing a path, and Browse… after it, which opens the FileDialog
// (wiki: File selector, "ui-path-field"). The caller owns `value`; a path is committed by Choose in
// the dialog, or by Enter or leaving the field with typed text that checks out (`fs.stat` through
// the browser: it exists, is of the right `mode`, and is writable when asked). While it does not,
// the reason shows under the field and nothing is committed. The library's extras, which the
// contract does not have: `onInput` (each keystroke), `verify` (false commits typed text as it is),
// `resolve` (typed text as a whole path, for a setting relative to a folder), `accept`, and
// `saveAtOnce` (a setting saved on commit: Enter commits unchecked text too, Escape puts `value` back),
// `enterOnly` (typed text is committed by Enter or a pick only, never by leaving the field; while it
// differs from `value`, a hint says it is not saved and the input is marked `data-draft`).
// With `keep`, the typed text and the folder the dialog browsed to are kept (the dialog being open is not).

import type { FsKind } from "@bindings/FsKind";
import { Show, createEffect, createSignal, createUniqueId, on, splitProps, type JSX } from "solid-js";
import { Button } from "./Button";
import { FileDialog } from "./FileDialog";
import { TextField } from "./fields";
import { BrowseError, extensionOk, type FileBrowser, type PickMode } from "./fileBrowse";
import { ft, orList } from "./fileStrings";
import { classes, type Native } from "./native";
import { keptRead } from "../../state/kept";
import { useKept } from "./useKept";

const FIELD = "ui-path-field flex min-inline-0 flex-col gap-1";
const ROW = "flex min-inline-0 items-center gap-2 [&_.ui-text-field]:flex-1 [&_.ui-text-field]:min-inline-0 [&_.ui-text-field]:font-mono [&_.ui-text-field[aria-invalid=true]]:border-bad-text [&_.ui-text-field[data-draft]]:border-dashed";

type InputNative = Native<HTMLInputElement, JSX.InputHTMLAttributes<HTMLInputElement>>;

/** A committed path: its whole path and, when checked or chosen, what it is. */
export interface PathPick {
  path: string;
  kind: FsKind | null;
}

export interface PathFieldProps extends Omit<InputNative, "onBlur" | "onKeyDown" | "accept"> {
  /** The field's visible label, and part of Browse…'s accessible name. */
  label: string;
  /** The row the field stands in shows what it is already (a settings row): the label is for screen readers only. */
  labelHidden?: boolean;
  mode: PickMode;
  browser: FileBrowser;
  value?: string;
  placeholder?: string;
  disabled?: boolean;
  extensions?: readonly string[];
  writable?: boolean;
  /** Where the dialog opens when `value` is empty or cannot be listed: a folder, or several (the first that lists). */
  start?: string | readonly string[];
  /** `start` is still being learned: the dialog, opened meanwhile, waits for it (FileDialog's). */
  startPending?: boolean;
  /** The dialog's title; by `mode` when absent. */
  dialogTitle?: string;
  /** Each keystroke (the library's own; a plugin view gets no such event). */
  onInput?: ((text: string) => void);
  /** False: typed text is committed as it is, unchecked. True when absent. */
  verify?: boolean;
  /** Typed text as a whole path (a setting relative to the workspace folder); as it is when absent. */
  resolve?: ((text: string) => string);
  /** The caller's own rule for a pick, typed or chosen: a reason it is refused, or null. */
  accept?: ((path: string, kind: FsKind) => string | null);
  /** A reason from elsewhere (the server refused the saved value), shown under the field. */
  error?: string | null;
  onChange?: ((pick: PathPick) => void);
  /**
   * A setting saved as soon as it is committed: Enter commits typed text even with `verify` false
   * (the form around does not submit), and Escape calls `onRevert` and puts `value` back, while
   * text is typed or `onRevert` says it put something back (a refused path the caller still holds);
   * any other Escape is left to the panel or dialog around.
   */
  saveAtOnce?: boolean;
  /**
   * Typed text is committed only by Enter or a pick in the dialog, never by leaving the field (a
   * half-typed path is not saved by a click on Browse). While it differs from `value`, a hint under
   * the field says it is not saved; Escape (with `saveAtOnce`) puts `value` back. Off when absent.
   */
  enterOnly?: boolean;
  /** Escape with `saveAtOnce`: true when the caller put a value back. */
  onRevert?: () => boolean;
  /** The owner's name (useKept.ts): the text typed and not committed, and the folder the dialog browsed to, are kept under it. */
  keep?: string;
}

/** The longest typed text kept. */
const MAX_DRAFT = 4096;

/** An error as words: its message, or the value as text. */
function messageOf(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export function PathField(props: PathFieldProps) {
  const [own, rest] = splitProps(props, [
    "label", "labelHidden", "mode", "browser", "value", "placeholder", "disabled", "extensions", "writable", "start", "startPending",
    "dialogTitle", "onInput", "verify", "resolve", "accept", "error", "onChange", "class", "id", "aria-describedby", "aria-invalid",
    "saveAtOnce", "onRevert", "enterOnly", "keep",
  ]);
  // Taken once, when the field is made: every id of this field (its error's too) carries it.
  const ownId = `ui-path-field-${createUniqueId()}`;
  const inputId = () => own.id ?? ownId;
  const errorId = () => `${inputId()}-error`;
  // What is typed and not yet the caller's value; its Browse dialog being open is never kept.
  const [draft, setDraft] = useKept<string | null>(() => own.keep, "draft", null, keptRead.text(MAX_DRAFT), { continuous: true });
  const [checkError, setCheckError] = createSignal<string | null>(null);
  const [checking, setChecking] = createSignal(false);
  const [open, setOpen] = createSignal(false);
  /** The typed text was committed (Enter): it is no draft, whatever the caller shows meanwhile. */
  const [sent, setSent] = createSignal(false);
  /** The text last committed or checked, so Enter then leaving the field checks once. */
  let lastSent: string | null = null;
  let ticket = 0;

  // A new value from the caller replaces what was typed.
  createEffect(on(() => own.value, () => {
    setDraft(null);
    setCheckError(null);
    setSent(false);
    lastSent = null;
  }, { defer: true }));

  const text = () => draft() ?? own.value ?? "";
  /** `enterOnly`: text typed, not committed, that is not the value shown by the caller. */
  const unsaved = () => own.enterOnly === true && draft() !== null && !sent() && draft() !== (own.value ?? "");
  const whole = (t: string) => (own.resolve ? own.resolve(t) : t);
  const shownError = () => checkError() ?? own.error ?? null;

  /** Why a checked path does not do, or null. */
  const refusal = (kind: FsKind, access: "read" | "write", path: string): string | null => {
    if (kind === "other") return ft("stat.other");
    if (own.mode === "folder" && kind !== "folder") return ft("stat.wantFolder");
    if (own.mode === "file" && kind !== "file") return ft("stat.wantFile");
    const exts = own.extensions ?? [];
    if (own.mode === "file" && !extensionOk(path, exts)) return ft("stat.extension", { list: orList(exts.map((e) => `.${e}`)) });
    if ((own.writable ?? false) && access === "read") return ft("stat.readOnly");
    return own.accept?.(path, kind) ?? null;
  };

  const commit = async (typed: string) => {
    const t = typed.trim();
    if (draft() === null || t === lastSent) return;
    lastSent = t;
    setSent(true);
    if (own.verify === false || t === "") {
      own.onChange?.({ path: t, kind: null });
      return;
    }
    ticket += 1;
    const mine = ticket;
    setChecking(true);
    try {
      const stat = await own.browser.stat(whole(t));
      if (mine !== ticket) return;
      const why = refusal(stat.kind, stat.access, stat.path);
      setCheckError(why);
      if (why === null) own.onChange?.({ path: stat.path, kind: stat.kind });
    } catch (e) {
      if (mine !== ticket) return;
      const r = e instanceof BrowseError ? e.reason : null;
      setCheckError(r === null || r === "unreadable" ? messageOf(e) : ft(`stat.${r}`));
    } finally {
      if (mine === ticket) setChecking(false);
    }
  };

  const describedBy = () => [own["aria-describedby"], shownError() ? errorId() : undefined].filter(Boolean).join(" ") || undefined;
  const dialogValue = () => (text().trim() === "" ? undefined : whole(text().trim()));

  return (
    <div class={classes(FIELD, own.class)} data-path-field="">
      <label for={inputId()} class={own.labelHidden ? "sr-only" : "text-xs text-muted"}>{own.label}</label>
      <div class={ROW}>
        <TextField
          {...rest}
          id={inputId()}
          spellcheck={false}
          autocomplete="off"
          placeholder={own.placeholder}
          value={text()}
          disabled={own.disabled ?? false}
          aria-invalid={shownError() ? "true" : own["aria-invalid"]}
          aria-describedby={describedBy()}
          onInput={(v) => {
            setDraft(v);
            setCheckError(null);
            setSent(false);
            lastSent = null;
            ticket += 1;
            setChecking(false);
            own.onInput?.(v);
          }}
          onKeyDown={(e) => {
            if (e.isComposing) return;
            // Typed here, or committed and refused (the caller holds that text): Escape puts the value back.
            if (e.key === "Escape" && own.saveAtOnce === true) {
              const typed = draft() !== null;
              if (own.onRevert?.() !== true && !typed) return;
              e.preventDefault();
              e.stopPropagation();
              setDraft(null);
              setCheckError(null);
              setSent(false);
              lastSent = null;
              ticket += 1;
              setChecking(false);
              return;
            }
            if (e.key !== "Enter" || (own.verify === false && own.saveAtOnce !== true)) return;
            // A checked field commits on Enter; the form around it does not submit.
            e.preventDefault();
            void commit(e.currentTarget.value);
          }}
          onBlur={(e) => { if (own.enterOnly !== true) void commit(e.currentTarget.value); }}
          data-draft={unsaved() ? "" : undefined}
        />
        <Button
          size="large"
          disabled={own.disabled ?? false}
          aria-haspopup="dialog"
          aria-label={ft("field.browseLabel", { label: own.label })}
          data-action="browse"
          onPress={() => { setOpen(true); }}
        >
          {ft("field.browse")}
        </Button>
      </div>
      <Show when={shownError()}>
        {(m) => <p class="m-0 text-xs text-bad-text" role="alert" id={errorId()} data-part="path-error">{m()}</p>}
      </Show>
      <Show when={unsaved()}>
        <p class="m-0 text-xs text-muted" data-part="path-draft">{ft("field.draft")}</p>
      </Show>
      <Show when={checking()}>
        <output class="m-0 block text-xs text-muted">{ft("field.checking")}</output>
      </Show>
      <FileDialog
        open={open()}
        title={own.dialogTitle}
        mode={own.mode}
        browser={own.browser}
        extensions={own.extensions}
        writable={own.writable}
        value={dialogValue()}
        start={own.start}
        startPending={own.startPending}
        accept={own.accept}
        keep={own.keep}
        onChoose={(path, kind) => {
          setOpen(false);
          setCheckError(null);
          setSent(true);
          lastSent = path;
          own.onChange?.({ path, kind });
        }}
        onClose={() => { setOpen(false); }}
      />
    </div>
  );
}
