// `ui-text-field` from a view: the shell owns the value (typing shows at once and is sent with a
// rising seq), and the field is a combobox for the suggestions the view answers with (`suggest`,
// kept per field in the runtime): a popup under it, ↓ ↑ Enter Escape handled here, the choice put
// in the field and sent as `pick` (wiki: Remote rendering, "Text fields: the shell owns the value").
// `autoFocus`: focused with its text selected once shown (in a dialog, when it opens), only as
// ui/lib/focusGate.ts allows (focus in the view, on nothing, or the person's gesture in it); `maxLength`:
// the longest text typed (1 to 10,000; none otherwise). A `search` field's ArrowDown, with no
// suggestions open, moves to the list after it (ui/lib/filterList.ts).

import { createEffect, createSignal, on } from "solid-js";
import { keyHintOf, maxLengthOf, textOf } from "../../plugins/components";
import { TextField as LibTextField } from "../lib/fields";
import { Noted, noteAttrs } from "../lib/FieldNote";
import { notesOf } from "../lib/formModel";
import { Suggestions } from "../lib/Suggestions";
import { listAfter } from "../lib/filterList";
import { fieldTakesEscape, suggestionId, suggestionKey } from "../lib/suggestionKeys";
import { bind, flag, type Part } from "./remoteCtx";

export const TextField: Part = (props) => {
  const id = () => props.node.id;
  const label = () => textOf(props.node.props.label) || "Text";
  const listId = () => `${props.ctx.domId}-${id()}-suggestions`;
  const noteId = () => `${props.ctx.domId}-${id()}-note`;
  const notes = () => notesOf(props.node.props);
  const items = () => props.ctx.rt.suggestions.of(id());
  const [input, setInput] = createSignal<HTMLInputElement>();
  const [focused, setFocused] = createSignal(false);
  const [active, setActive] = createSignal(-1);
  const open = () => focused() && items().length > 0;
  // A new answer starts with no item active: Enter still submits what was typed.
  createEffect(on(() => items().map((i) => i.value).join("\n"), () => { setActive(-1); }));
  const pick = (index: number) => {
    const item = items()[index];
    if (item) props.ctx.rt.pick(id(), item.value);
  };
  const close = () => { props.ctx.rt.suggestions.clear(id()); };
  const search = () => flag(props.node.props.search);
  const value = () => textOf(props.node.props.value);
  /** A filter with text empties on Escape (its overlay closes on the next); open suggestions close first. `data-own-escape`: overlay.ts's OWN_ESCAPE. */
  const ownsEscape = () => fieldTakesEscape({ suggestions: open(), search: search(), value: value() });
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.isComposing) return;
    const action = suggestionKey(e.key, open() ? items().length : 0, active());
    if (action === null && e.key === "Escape" && search() && value() !== "") {
      e.preventDefault();
      e.stopPropagation();
      props.ctx.rt.input(id(), "");
      return;
    }
    if (action === null && e.key === "ArrowDown" && search() && !(e.altKey || e.ctrlKey || e.metaKey || e.shiftKey)) {
      const list = e.currentTarget instanceof HTMLElement ? listAfter(e.currentTarget) : null;
      if (list === null) return;
      e.preventDefault();
      list.focus();
      return;
    }
    if (action === null) return;
    e.preventDefault();
    e.stopPropagation();
    if (action.kind === "move") setActive(action.to);
    else if (action.kind === "pick") pick(action.index);
    else close();
  };
  return (
    <>
      <Noted id={noteId()} hint={notes().hint} error={notes().error} grow={flag(props.node.props.grow)}>
      <LibTextField
        {...noteAttrs(noteId(), notes())}
        ref={(el) => { setInput(el); bind(el, id(), props.ctx); }}
        class={flag(props.node.props.grow) ? "flex-1 min-inline-0" : undefined}
        label={label()}
        labelHidden={flag(props.node.props.labelHidden)}
        placeholder={textOf(props.node.props.placeholder)}
        value={value()}
        disabled={flag(props.node.props.disabled)}
        search={search()}
        keyHint={keyHintOf(props.node.props.keyHint)}
        autoFocus={flag(props.node.props.autoFocus)}
        focusRoot={() => props.ctx.root()}
        maxLength={maxLengthOf(props.node.props.maxLength)}
        data-own-escape={ownsEscape() ? "true" : undefined}
        data-node={id()}
        role="combobox"
        aria-autocomplete="list"
        aria-expanded={open()}
        aria-controls={listId()}
        aria-activedescendant={open() && active() >= 0 ? suggestionId(listId(), active()) : undefined}
        onFocus={() => { setFocused(true); }}
        onBlur={() => { setFocused(false); close(); }}
        onKeyDown={onKeyDown}
        onClear={() => { props.ctx.rt.input(id(), ""); }}
        onInput={(value) => { props.ctx.rt.input(id(), value); }}
        onSubmit={(value) => { close(); props.ctx.rt.event(id(), "submit", { value }); }}
      />
      </Noted>
      <Suggestions
        id={listId()}
        anchor={input()}
        open={open()}
        items={items()}
        active={active()}
        field={label()}
        onPick={pick}
        onHover={setActive}
      />
    </>
  );
};
