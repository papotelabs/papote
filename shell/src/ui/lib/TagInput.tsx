// `ui-tag-input`: a list of short texts as chips in a field. Enter or a comma adds what is typed (a
// pasted text with commas or new lines adds each part), Backspace in an empty field takes the last
// tag back, each chip has a remove button, and leaving the field adds what is left in it. The
// caller owns the tags: every change calls back with the whole list. With `keep`, the text typed
// and not yet a tag is kept (a draft: written 300 ms after the last key).

import { For, createUniqueId, splitProps } from "solid-js";
import { fill } from "../../state/catalog";
import { keptRead } from "../../state/kept";
import { useKept } from "./useKept";
import { FieldFrame, noteAttrs, type Notes } from "./FieldNote";
import { addTags, cutCodePoints } from "./formModel";
import { FORM_EN } from "./formStrings";
import { Icon } from "./Icon";
import { DISABLED, FOCUS_INSET, TAG_PILL, TOUCH } from "./look";
import { classes, cx, type Native } from "./native";

const BOX = cx(
  "ui-tag-input m-0 flex min-inline-0 flex-wrap items-center gap-1 rounded-sm border border-border-strong bg-surface px-[0.4rem] py-[0.25rem] text-sm text-text",
  "focus-within:border-accent has-[input:focus-visible]:outline-2 has-[input:focus-visible]:outline-offset-2 has-[input:focus-visible]:outline-accent has-[input:focus-visible]:outline-solid",
  "data-[disabled=true]:opacity-60",
  TOUCH,
);
const TAG = cx(TAG_PILL, "gap-1 py-[0.1rem] ps-2 pe-1");
const TAG_REMOVE = cx("inline-flex flex-none cursor-pointer items-center rounded-pill border-0 bg-transparent p-[0.1rem] text-muted hover:text-text", FOCUS_INSET, DISABLED);

export interface TagInputProps extends Notes, Omit<Native<HTMLFieldSetElement>, "onInput"> {
  label: string;
  value: readonly string[];
  placeholder?: string;
  /** A remove button's name, `{tag}` filled in. */
  removeLabel?: string;
  maxTags: number;
  maxLength?: number;
  disabled?: boolean;
  onChange?: (tags: string[]) => void;
  /** The owner's name (useKept.ts): the text typed and not yet made a tag is kept under it. */
  keep?: string;
}

/** The longest half-typed text kept. */
const MAX_DRAFT = 2000;

export function TagInput(props: TagInputProps) {
  const [own, rest] = splitProps(props, ["label", "value", "placeholder", "removeLabel", "maxTags", "maxLength", "disabled", "hint", "error", "onChange", "keep", "class"]);
  const id = createUniqueId();
  const [text, setText] = useKept(() => own.keep, "draft", "", keptRead.text(MAX_DRAFT), { continuous: true });
  let field: HTMLInputElement | undefined;
  const add = (typed: string) => {
    const next = addTags(own.value, typed, own.maxTags, own.maxLength);
    setText("");
    if (field) field.value = "";
    if (next.length !== own.value.length) own.onChange?.(next);
  };
  /** At the tag limit the field takes no more text, but keeps the focus and Backspace still takes the last tag back. */
  const full = () => own.value.length >= own.maxTags;
  const remove = (tag: string) => {
    own.onChange?.(own.value.filter((t) => t !== tag));
    field?.focus();
  };
  return (
    <FieldFrame id={`${id}-note`} label={own.label} hint={own.hint} error={own.error}>
      <fieldset {...rest} class={classes(BOX, own.class)} aria-label={own.label} data-disabled={own.disabled === true ? "true" : undefined}>
        <For each={own.value}>
          {(tag) => (
            <span class={TAG} data-tag={tag}>
              <span class="min-inline-0 truncate">{tag}</span>
              <button
                type="button"
                class={TAG_REMOVE}
                disabled={own.disabled ?? false}
                aria-label={fill(own.removeLabel ?? FORM_EN.removeTag, { tag })}
                title={fill(own.removeLabel ?? FORM_EN.removeTag, { tag })}
                onClick={() => { remove(tag); }}
              >
                <Icon name="x" />
              </button>
            </span>
          )}
        </For>
        <input
          ref={(el) => { field = el; }}
          type="text"
          class="min-inline-[6rem] flex-1 border-0 bg-transparent px-1 py-[0.2rem] text-sm text-text outline-none max-regular:text-[16px]"
          aria-label={own.label}
          placeholder={own.value.length === 0 ? (own.placeholder ?? FORM_EN.tagPlaceholder) : undefined}
          value={text()}
          disabled={own.disabled ?? false}
          readOnly={full()}
          {...noteAttrs(`${id}-note`, own)}
          onInput={(e) => {
            let v = e.currentTarget.value;
            // A comma, or a paste with several, ends the tag at once.
            if (/[,\n]/.test(v)) add(v);
            else {
              // Not the input's `maxLength`: it counts UTF-16 units, the server counts characters.
              if (own.maxLength !== undefined && own.maxLength > 0) {
                const cut = cutCodePoints(v, own.maxLength);
                if (cut !== v) e.currentTarget.value = v = cut;
              }
              setText(v);
            }
          }}
          onKeyDown={(e) => {
            if (e.isComposing) return;
            if (e.key === "Enter" && text().trim() !== "") {
              e.preventDefault();
              e.stopPropagation();
              add(text());
            } else if (e.key === "Backspace" && text() === "" && own.value.length > 0) {
              own.onChange?.(own.value.slice(0, -1));
            }
          }}
          onBlur={() => { if (text().trim() !== "") add(text()); }}
        />
      </fieldset>
    </FieldFrame>
  );
}
