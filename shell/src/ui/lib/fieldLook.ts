// The look of a text field drawn in a box with a leading search icon or a trailing key hint (the
// mockup's branch filter, `.br-filter`): the box takes the field's border and focus ring, the input
// inside has neither. lib/fields.tsx draws it. Pure: the tests read it.

import { DISABLED, TOUCH } from "./look";
import { cx } from "./native";

/** The box: the field's border and fill, the accent border and focus ring while the input inside has focus. */
export const FIELD_BOX = cx(
  "ui-text-field-box flex items-center gap-2 rounded-sm border border-border-strong bg-surface px-[0.55rem] text-sm text-text",
  "focus-within:border-accent has-[input:focus-visible]:outline-2 has-[input:focus-visible]:outline-offset-2 has-[input:focus-visible]:outline-accent has-[input:focus-visible]:outline-solid",
  "data-[disabled=true]:opacity-60 [&>.ui-icon]:flex-none [&>.ui-icon]:inline-[1rem] [&>.ui-icon]:block-[1rem] [&>.ui-icon]:text-muted",
  "max-regular:min-inline-0",
  TOUCH,
);

/** A value or a placeholder longer than its field ends with an ellipsis, rather than cut mid-word. */
export const FIELD_CLIP = "text-ellipsis placeholder:text-ellipsis";

/** The input in the box: no border, fill or ring of its own; 16 px text on a phone, so it does not zoom. */
export const FIELD_BARE = cx(
  "ui-text-field min-inline-0 flex-1 border-0 bg-transparent px-0 py-[0.4rem] text-sm font-normal text-text outline-none focus-visible:outline-none",
  FIELD_CLIP,
  "max-regular:text-[16px]",
  DISABLED,
);

/** The key hint at the box's end (the mockup's `.kbd`). */
export const FIELD_KEY_HINT = "ui-text-field-key flex-none rounded-[4px] border border-border-strong bg-surface px-[0.3rem] py-[0.15rem] font-mono text-xs leading-none font-semibold text-muted";
