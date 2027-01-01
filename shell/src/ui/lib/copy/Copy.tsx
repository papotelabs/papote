// `ui-copy-button` and `ui-code-block` as the library draws them (wiki: UI lib gaps › Copy). The
// button puts a text on the clipboard through `copy` (which says whether it worked) and, for about
// two seconds, shows a check and "Copied"; a refusal is the button's tooltip and `onError`. The
// code block is a monospace `pre` with the button in its corner, beside the code. `copy` is the caller's: a plugin
// view's goes through its grant (ui/plugins/RemoteCopy.tsx).

import { Show, createSignal, onCleanup } from "solid-js";
import { SCROLL_FOCUS } from "../scrollFocus";
import type { Size, Tone } from "@papote/plugin";
import { Button, IconButton } from "../Button";
import { cx } from "../native";
import { useKeptScroll } from "../keptScroll";
import { COPIED_MS, COPY_WORDS, clipboardFailed, type CopyFailure } from "./copyModel";

export interface CopyButtonProps {
  /** What a press copies. */
  text: string;
  /** Writes it: `null` when it is on the clipboard, else why not. A rejection (or a throw) is a `clipboard-failed`. */
  copy: (text: string) => Promise<CopyFailure | null>;
  /** The button's words; without it the button is an icon alone. */
  label?: string;
  /** The icon-only button's accessible name. */
  copyLabel?: string;
  copiedLabel?: string;
  size?: Size;
  tone?: Tone;
  disabled?: boolean;
  class?: string;
  ref?: (el: HTMLButtonElement) => void;
  "data-node"?: string;
  onCopied?: () => void;
  onError?: (failure: CopyFailure) => void;
}

export function CopyButton(props: CopyButtonProps) {
  const [copied, setCopied] = createSignal(false);
  const [failure, setFailure] = createSignal<CopyFailure | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => { clearTimeout(timer); });
  const settle = (failed: CopyFailure | null) => {
    clearTimeout(timer);
    setFailure(failed);
    setCopied(failed === null);
    if (failed === null) props.onCopied?.(); else props.onError?.(failed);
    timer = setTimeout(() => { setCopied(false); setFailure(null); }, COPIED_MS);
  };
  const press = () => {
    // Called inside the click: the clipboard write starts in the person's gesture.
    // The async arrow runs at once, so the write starts in the gesture; a throw or a rejection both land in `catch`.
    const [copy, text] = [props.copy, props.text];
    void (async () => copy(text))()
      .catch(clipboardFailed)
      .then(settle);
  };
  const copyName = () => props.copyLabel || COPY_WORDS.copy;
  const copiedName = () => props.copiedLabel || COPY_WORDS.copied;
  const shown = () => (copied() ? copiedName() : props.label || copyName());
  const title = () => failure()?.message ?? shown();
  return (
    <>
      <Show
        when={props.label}
        fallback={
          <IconButton
            ref={props.ref}
            class={props.class}
            data-node={props["data-node"]}
            icon={copied() ? "check" : "copy"}
            label={shown()}
            title={title()}
            size={props.size}
            tone={failure() === null ? props.tone : "danger"}
            disabled={props.disabled}
            onPress={press}
          />
        }
      >
        <Button
          ref={props.ref}
          class={props.class}
          data-node={props["data-node"]}
          icon={copied() ? "check" : "copy"}
          title={title()}
          size={props.size}
          tone={failure() === null ? props.tone : "danger"}
          disabled={props.disabled}
          onPress={press}
        >
          {copied() ? copiedName() : props.label}
        </Button>
      </Show>
      <output class="sr-only">{copied() ? copiedName() : failure()?.message ?? ""}</output>
    </>
  );
}

/**
 * The code, then its corner (the language, the copy button) at the top of the end edge, beside it
 * rather than over it: no line, wrapped or scrolled sideways, ever runs under them.
 */
const BLOCK = "ui-code-block flex min-inline-0 flex-row rounded-md border border-border bg-surface-2";
const PRE = "m-0 min-inline-0 flex-1 overflow-auto p-3 pie-2 font-mono text-[0.85em] leading-[1.5] text-text";
const CORNER = "ui-code-block-corner flex flex-none items-center gap-2 self-start p-1";
const LANGUAGE = "ui-code-block-language select-none text-[0.7rem] text-muted";

export interface CodeBlockProps {
  text: string;
  copy: (text: string) => Promise<CopyFailure | null>;
  language?: string;
  /** The block's accessible name. */
  label?: string;
  wrap?: boolean;
  copyLabel?: string;
  copiedLabel?: string;
  "data-node"?: string;
  ref?: (el: HTMLElement) => void;
  onCopied?: () => void;
  onError?: (failure: CopyFailure) => void;
  /** The owner's name for this block (useKept.ts): the code's scroll place is kept under it. */
  keep?: string;
}

export function CodeBlock(props: CodeBlockProps) {
  const keptRef = useKeptScroll(() => props.keep);
  return (
    <div ref={(el) => { props.ref?.(el); }} class={BLOCK} data-node={props["data-node"]}>
      <pre
        ref={keptRef}
        class={cx(PRE, props.wrap ? "whitespace-pre-wrap [overflow-wrap:anywhere]" : "whitespace-pre")}
        role="group"
        {...SCROLL_FOCUS}
        aria-label={props.label || undefined}
        data-language={props.language || undefined}
      >
        <code>{props.text}</code>
      </pre>
      <div class={CORNER}>
        <Show when={props.language}><span class={LANGUAGE} aria-hidden="true">{props.language}</span></Show>
        <CopyButton
          text={props.text}
          copy={props.copy}
          copyLabel={props.copyLabel}
          copiedLabel={props.copiedLabel}
          onCopied={props.onCopied}
          onError={props.onError}
        />
      </div>
    </div>
  );
}
