// The conversations panel's look (mockup: generic/styles.css, the panel), as Tailwind class lists
// (src/styles/tailwind.css). Each list is written whole, for Tailwind to find it here. The frame's
// panes (Activity, a plugin's pane) and other screens reuse the panel's head, faces, dots and links.
//
// The panel is the `dock` container. Its narrow rules stay at 26rem and 28rem, not a size class:
// they follow the panel's own width (26rem is its default), which no window breakpoint matches.

import type { ConversationState } from "@bindings/ConversationState";
import { DISCLOSURE, TOUCH } from "../lib/look";
import type { MdLook } from "../lib/MarkdownTree";
import { DOC_LOOK } from "../lib/markdownLook";
import { cx } from "../lib/native";
import { CHIPS_ON_ACCENT } from "../links/chipLook";

/** The panel: a column the width of its pane, and the container its narrow rules read. */
export const DOCK = "relative flex-col min-block-0 min-inline-0 bg-surface @container/dock";

/** A pane's head: its title (an h2), its counts, its buttons. */
export const DOCK_HEAD = cx(
  "flex flex-none items-center gap-2 min-block-[3.1rem] border-be border-border py-2 pe-2 ps-4 [&_h2]:text-sm [&_h2]:font-bold",
  "@max-[26rem]/dock:ps-3",
);

/** The full page's heading (/conversations), in a pane's head. */
export const DOCK_H1 = "text-md font-bold";
/**
 * A conversation's state : its tone, a mark that reads without colour,
 * and the state waiting for the person (needs you) drawn strongest. Also the list head's "⏸ 2 need you".
 */
const ST_BASE = "inline-flex flex-none items-center gap-[0.25rem] rounded-pill border px-[0.5rem] py-[0.05rem] text-xs leading-[1.5] whitespace-nowrap";
export const ST: Record<ConversationState, string> = {
  working: cx(ST_BASE, "border-transparent bg-pending-bg text-pending-text"),
  "needs-you": cx(ST_BASE, "border-bad-border bg-bad-bg font-bold text-bad-text"),
  "your-turn": cx(ST_BASE, "border-accent-line bg-accent-soft font-semibold text-accent-text"),
  // ✓ Done: nothing left; calm, near – Ended, its mark in the ok tone (mockup: .st-done).
  done: cx(ST_BASE, "border-transparent bg-surface-2 text-ok-text"),
  ended: cx(ST_BASE, "border-border bg-surface-2 text-muted"),
};

/**
 * The state's mark inside the chip: Working's ◐ turns, slower than a spinner (the list holds many),
 * and stands still when the person asks for less motion.
 */
export const ST_MARK: Record<ConversationState, string> = {
  working: "inline-block leading-none animate-[ui-spin_2s_linear_infinite] motion-reduce:animate-none",
  "needs-you": "",
  "your-turn": "",
  done: "",
  ended: "",
};

/** One view of the panel (the list, the start form, a conversation). `cv`: Home's frame and the Stop button find it. */
export const CV = "cv relative flex min-block-0 flex-1 flex-col";

/* ---------- The list ---------- */

/** The list (a SelectList, which draws its rows and group labels): its place in the panel. */
export const CLIST = "flex-1 px-2 pbs-0 pbe-3";
export const CLIST_COUNT = "font-medium tracking-[0] normal-case";
/**
 * A row's content, inside the list's row; an ended conversation reads quieter (the mockup's .ctr.ended), its chip says – Ended.
 * A conversation that needs you has a bar in the bad tone along its start, in the row's padding.
 */
export const CROW = cx(
  "relative flex min-inline-0 flex-1 items-start gap-3 data-[state=ended]:text-muted",
  "data-[state=needs-you]:before:absolute data-[state=needs-you]:before:inset-y-0 data-[state=needs-you]:before:start-[-0.45rem]",
  "data-[state=needs-you]:before:inline-[3px] data-[state=needs-you]:before:rounded-pill data-[state=needs-you]:before:bg-bad-text data-[state=needs-you]:before:content-['']",
);
/**
 * One nesting level's indent: the agent icon's width. No row reserves a gutter, so every top-level
 * row's icon starts at the same edge, with or without children.
 */
export const CROW_STEP_REM = 1.5;
/** Where a level's guide line stands from that level's edge: under the centre of its agent icon (1.5rem wide). */
export const CROW_GUIDE_REM = 0.75;
/**
 * A nested row's guide lines, one per level above it (mockup: conversations, indent fix, `.kids`):
 * 1px in the strong border's colour, the row's content 0.75rem to its right. The list is flat
 * (SelectList), so each row draws its own stretch of every line, reaching through its row's padding
 * and border and the gap above it (SelectList's ITEM and LIST) to meet the row before's.
 */
export const CROW_GUIDE = "pointer-events-none absolute inset-bs-[calc(-0.55rem_-_3px)] inset-be-[calc(-0.55rem_-_1px)] inline-[1px] bg-border-strong";
/** A parent's fold toggle, right after its title: it rises into the row's padding rather than push the title down. */
export const CROW_FOLD = "flex flex-none -mbs-[0.2rem]";
export const CROW_MAIN = "flex min-inline-0 flex-1 flex-col gap-[1px] leading-[1.3]";
export const CROW_TOP = "flex min-inline-0 items-baseline gap-2";
/** The title wraps to two lines before it is cut, so a long title still reads. */
export const CROW_TITLE = "min-inline-0 line-clamp-2 text-sm font-semibold break-words";
export const CROW_TITLE_ENDED = "min-inline-0 line-clamp-2 text-sm font-medium break-words";
export const CROW_WHEN = "ms-auto flex-none text-xs whitespace-nowrap text-muted";
export const CROW_META = "truncate text-xs text-muted";
/** A row's tags (TagList.tsx): one line of pills under the meta text; those that do not fit wrap out of sight. */
export const CROW_TAGS = "mbs-[2px] flex max-block-[1.25rem] min-inline-0 flex-wrap gap-1 overflow-hidden";
/** The row's state chip, words and mark, over its cost; a very narrow panel keeps the mark alone. */
export const CROW_SIDE = "flex flex-none flex-col items-end gap-[4px] @max-[20rem]/dock:[&_.st-l]:sr-only";
export const COST = "text-xs text-muted tabular-nums";
/** Home's list tools (mockup: .list-tools): the search above the filter chips. */
export const LIST_TOOLS = "flex flex-none flex-col gap-2 border-be border-border px-3 py-2";
/** The search's pill (mockup: .search; Marketplace's SEARCH, smaller): it draws the frame and the focus ring, the library field inside it none. */
export const LIST_SEARCH = cx(
  "flex min-inline-0 items-center gap-2 rounded-pill border border-border-strong bg-surface px-[0.75rem] py-[0.3rem] text-sm",
  "focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-accent focus-within:outline-solid",
  "[&_.sico]:inline-[1rem] [&_.sico]:block-[1rem] [&_.sico]:text-muted",
  "[&_.ui-text-field]:min-block-0 [&_.ui-text-field]:min-inline-0 [&_.ui-text-field]:flex-1 [&_.ui-text-field]:rounded-none [&_.ui-text-field]:border-0",
  "[&_.ui-text-field]:bg-transparent [&_.ui-text-field]:p-0 [&_.ui-text-field]:[font:inherit] [&_.ui-text-field]:outline-none",
);
export const LIST_CHIPS = "flex flex-wrap gap-1";
/** While the list is filtered: how many rows are left, then Clear at the line's end. */
export const LIST_FILTERED = "flex min-inline-0 items-center justify-between gap-2 text-xs text-muted";
export const CLIST_FOOT ="flex flex-none items-center gap-2 border-bs border-border bg-bg px-3 py-2";

/* ---------- Popovers and menus ---------- */

/** A popover's or menu's small heading ("Move to", "Agent"). */
export const POP_LABEL = "px-2 py-1 text-xs font-bold text-muted";
/** A menu's error line, in the label's place. */
export const POP_LABEL_ERROR = "px-2 py-1 text-xs font-bold text-bad-text";
/** A menu row drawn by hand (the workspace switcher's Home); its words take `POP_ITEM_TEXT`. */
export const POP_ITEM = cx(
  "flex inline-full items-center gap-2 rounded-sm border border-transparent bg-transparent px-[0.5rem] py-[0.35rem] text-start text-sm text-inherit no-underline",
  "hover:bg-surface-2",
  TOUCH,
);
export const POP_ITEM_TEXT = "min-inline-0 flex-1 truncate";
export const POP_SEP = "my-1 block-[1px] flex-none bg-border";
/** "Move to a workspace": as wide as its list, within the window. */
export const MOVE_POP = "inline-[min(17rem,calc(100%-1rem))]";
export const MOVE_NOTE = "px-2 py-1 text-xs text-muted";

/* ---------- One conversation: its head ---------- */

/** ←, the face, the title over the chip and meta line, the state, Stop and ⋯. A narrow panel shows the state's mark alone. */
export const CONVO_HEAD = cx(
  "flex flex-none items-center gap-2 min-block-[3.1rem] border-be border-border p-2",
  "[&_.back-btn]:text-[1.05rem] [&_.back-btn]:text-muted [&_.back-btn:hover]:text-accent-text",
  "@max-[28rem]/dock:[&_.st-l]:sr-only",
  "@max-[26rem]/dock:gap-1 @max-[26rem]/dock:px-2 @max-[26rem]/dock:py-1",
);
export const CV_ID = "flex min-inline-0 flex-[1_1_auto] flex-col";
/** The title, the open conversation's and the start form's: it cuts its words. */
export const CONVO_TITLE = "m-0 flex min-inline-0 text-sm leading-[1.2] font-semibold";
export const CONVO_TITLE_TEXT = "min-inline-0 truncate";
/** The second line: the agent chip, then where and the cost, which give way first. */
export const CV_SUB = "mbs-[2px] flex min-inline-0 items-center gap-[0.3rem] self-stretch text-xs text-muted [&_.ui-chip]:py-[0.05rem]";
export const CV_META = "min-inline-0 flex-[0_3_auto] truncate text-xs text-muted";
export const STOP_ERROR = "m-0 flex-none border-be border-border px-3 py-1";
/** The banner of a hidden automated run, opened read only (AutomatedRun.tsx): under the head. */
export const RUN_BANNER = "m-0 flex-none border-be border-border bg-surface-2 px-3 py-2 text-xs text-muted [overflow-wrap:anywhere]";
/** The context's size, after the cost in the head's meta line. */
export const CONTEXT_SIZE = "tabular-nums whitespace-nowrap";

/** A link-looking button or link inside text. `tool-link` marks it for a parent that places it (a store page's back link, storeLook.ts). */
export const TOOL_LINK = "tool-link border-0 bg-transparent p-0 text-[length:inherit] text-accent-text underline underline-offset-2";

/* ---------- Faces and dots ---------- */

/* Agents wear their avatar (ui/brand/Avatar.tsx), in the conversation's head and the start form's. */

/** The conversation head's blank avatar while the conversation loads: the size of a 24 px avatar. */
export const FACE_PENDING = "inline-block inline-[1.5rem] block-[1.5rem] flex-none rounded-[50%] bg-surface-2";

/** A provider's dot; `prov-dot`: a pressed segment rings it (ui/lib/fields.tsx). */
const DOT = "prov-dot inline-block inline-[8px] block-[8px] flex-none rounded-[50%]";
/**
 * By `providerDot`'s name (state/pame.ts), each written whole. One fill for both themes, at 3:1 or
 * more on `--surface` in the light palette and the dark one (test/providerDots.test.ts).
 */
const DOT_FILL: Record<string, string> = {
  "p-anthropic": cx(DOT, "bg-[#d97757]"),
  "p-openai": cx(DOT, "bg-[#10a37f]"),
  "p-ollama": cx(DOT, "bg-[#7a8b2e]"),
  "p-mistral": cx(DOT, "bg-[#e0690b]"),
  "p-mammouth": cx(DOT, "bg-[#d14d8b]"),
  "p-google": cx(DOT, "bg-[#4285f4]"),
  "p-claude-code": cx(DOT, "bg-[#c15f3c]"),
  "p-demo": cx(DOT, "bg-[#8a7fd6]"),
  "p-other": cx(DOT, "bg-border-strong"),
};
/** The dot's classes for a `providerDot` name; an unknown one gets the neutral dot. */
export function provDot(name: string): string {
  return DOT_FILL[name] ?? cx(DOT, "bg-border-strong");
}

/* ---------- The agent chip and its panel ---------- */

/** The chip's wrapper: the chip keeps its width, its model and agent name give way on a narrow line. */
export const PK = cx(
  "relative inline-flex min-inline-0 max-inline-full flex-[0_0_auto]",
  "[&>.ui-chip]:min-inline-0 [&>.ui-chip]:max-inline-full [&>.ui-chip]:overflow-hidden [&>.ui-chip]:text-text",
);
export const PK_SEP = "flex-none text-muted";
export const PK_AGENT = "min-inline-0 flex-[0_1_auto] truncate";
export const PK_MODEL = "min-inline-[1.5rem] flex-[0_10_auto] truncate";
export const PK_EFFORT = "flex-none";
/** The approval mode, when not the default: it gives way before the model and the agent. */
export const PK_APPROVAL = "min-inline-[1rem] flex-[0_100_auto] truncate";

/** A section of the panel; the next ones are ruled off from the one above. */
export const PP_SEC = "flex flex-col gap-[2px]";
export const PP_SEC_NEXT = "flex flex-col gap-[2px] mbs-1 border-bs border-border pbs-2";
/** A section that does not apply: its heading and choices greyed (a line says why). */
export const PP_LABEL_OFF = cx(POP_LABEL, "opacity-50");
export const PP_SEGMENTED = "mx-2 mbe-1";
export const PP_SEGMENTED_OFF = "mx-2 mbe-1 opacity-50";
export const PP_WHY = "m-0 px-2 pbe-1 text-xs text-muted";
export const PP_BUTTON = "mx-2 mbe-1 self-start";
export const PP_ERROR = "mx-2 mbs-1";
/** Investigate under an error of the panel, inset as the error is. */
export const PP_INVESTIGATE = "inline-flex flex-wrap items-center gap-2 mx-2 mbs-1";
export const PP_CACHE = "m-0 mbs-1 border-bs border-border px-2 pbs-2 pbe-1 text-xs text-muted";
export const PP_FOOT = "mbs-1 border-bs border-border px-2 pbs-2 pbe-1 text-xs";
export const PP_FOOT_WHY = "m-0 text-xs text-muted";

/* ---------- Messages ---------- */

/**
 * The messages, scrolled. In a panel narrower than its default they take its width, and a core
 * card's buttons wrap their words (ui/cards).
 */
export const MESSAGES = cx(
  "relative flex flex-1 flex-col gap-3 overflow-auto p-4",
  "@max-[26rem]/dock:p-3",
  "@max-[26rem]/dock:[&_[data-owner=papote]_.ui-button]:text-start @max-[26rem]/dock:[&_[data-owner=papote]_.ui-button]:whitespace-normal",
);
/**
 * A message off screen is not laid out (Frontend performance principles 12): `content-visibility`,
 * with the height it last had kept as its size, a few lines before it is first drawn.
 */
const MSG_SKIPPED = "[content-visibility:auto] [contain-intrinsic-block-size:auto_4rem]";
export const MSG_USER = cx(
  MSG_SKIPPED,
  "max-inline-[94%] self-end rounded-ss-lg rounded-se-lg rounded-es-lg rounded-ee-sm bg-accent px-3 py-2 text-sm text-on-accent [&_a]:text-on-accent",
  CHIPS_ON_ACCENT, // its link chips, in the colours that read on the accent
  "@max-[26rem]/dock:max-inline-[88%]",
);
/** A message another conversation's agent sent (IncomingMessage.tsx): the person's bubble's place and shape, in the warning tint. */
export const MSG_INCOMING = cx(
  MSG_SKIPPED,
  "flex max-inline-[94%] flex-col gap-1 self-end rounded-ss-lg rounded-se-lg rounded-es-lg rounded-ee-sm border border-pending-border bg-pending-bg px-3 py-2 text-sm text-pending-text",
  "@max-[26rem]/dock:max-inline-[88%]",
);
export const MSG_INCOMING_HEAD = "flex min-inline-0 items-center gap-1 text-xs font-medium";
export const MSG_INCOMING_LINK = "min-inline-0 truncate text-pending-text underline underline-offset-2 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent";
export const MSG_AGENT = cx(
  MSG_SKIPPED,
  "flex inline-[94%] max-inline-[94%] gap-2 self-start text-sm",
  "@max-[26rem]/dock:inline-full @max-[26rem]/dock:max-inline-full",
);
export const MSG_BODY = "flex min-inline-0 flex-1 flex-col gap-2";
export const MSG_TEXT = "m-0 whitespace-pre-wrap [overflow-wrap:anywhere]";
/** A settled reply drawn as Markdown (MessageMarkdown.tsx): its blocks a little apart, long words broken. */
export const MSG_MD = "flex min-inline-0 flex-col gap-2 [overflow-wrap:anywhere]";
export const MSG_MD_LOOK: MdLook = {
  ...DOC_LOOK,
  // A reply's headings stay near its text's size: the conversation holds many.
  heading: {
    1: "m-0 text-lg font-semibold leading-[1.3] [&:not(:first-child)]:mbs-1",
    2: "m-0 text-[1.0625rem] font-semibold leading-[1.35] [&:not(:first-child)]:mbs-1",
    3: "m-0 text-md font-semibold leading-[1.4] [&:not(:first-child)]:mbs-1",
    4: "m-0 text-md font-semibold",
    5: "m-0 text-sm font-semibold",
    6: "m-0 text-sm font-semibold text-muted",
  },
};
export const MSG_THINKING_TEXT = "m-0 whitespace-pre-wrap [overflow-wrap:anywhere] text-muted";
/** The block of text that streams in ends with it. */
export const CARET = "inline-block inline-[0.5em] block-[1em] ms-[1px] rounded-[1px] bg-accent align-[-0.15em] animate-caret motion-reduce:animate-none";
/**
 * The person's queued messages, after the turn's content (QueuedMessages.tsx): each bubble the
 * person's, faded and dashed until the agent reads it, with its label and Cancel under it.
 */
export const QUEUED = "flex flex-col items-end gap-2";
export const QUEUED_ITEM = "flex max-inline-[94%] flex-col items-end gap-1 @max-[26rem]/dock:max-inline-[88%]";
export const QUEUED_BUBBLE =
  "rounded-ss-lg rounded-se-lg rounded-es-lg rounded-ee-sm border border-dashed border-accent bg-surface-2 px-3 py-2 text-sm";
export const QUEUED_TOOLS = "flex items-center gap-2";
export const QUEUED_LABEL = "text-xs text-muted";
export const QUEUED_NOTE = "m-0 self-stretch text-end text-xs text-muted";
export const CUT = "text-xs text-bad-text";
export const CUT_STOPPED = "text-xs text-muted";
export const SYSLINE = "self-center rounded-pill bg-surface-2 px-[0.6rem] py-[0.15rem] text-center text-xs text-muted";
/**
 * A message or card of a nested run (`papote.call_agent`, mode `nested`): set in from the start
 * under a line, one step further for each call down (`--nest`, 1 to 3).
 */
export const NESTED = "flex flex-col gap-2 border-s-2 border-border ms-[calc(var(--nest,1)*0.75rem)] ps-3";
/** The line that opens a nested run: who was called, and by whom. */
export const NESTED_HEAD = "m-0 text-xs font-semibold text-muted";
/** A nested run's first message, the task its caller wrote: not the person's bubble. */
export const NESTED_TASK = "self-stretch rounded-sm bg-surface-2 px-3 py-2 text-sm";
/** A tool the agent called. */
export const STEP = "flex inline-fit max-inline-full items-center gap-2 rounded-sm bg-surface-2 px-[0.5rem] py-[0.2rem] text-xs text-muted";
/** A tool that runs: the live turn's mark at its start, its time at its end. */
export const STEP_LIVE = cx(STEP, "text-text");
export const STEP_ELAPSED = "ms-1 text-muted tabular-nums";
/** A finished tool's ✓ or ✕, an unanswered or declined call's mark, and a group's ⚠ when only some of its calls failed. */
export const STEP_MARK = { done: "text-ok-text", failed: "text-bad-text", waiting: "text-muted", declined: "text-muted", partial: "text-pending-text" } as const;
/** Tool calls in a row, folded (ToolGroup.tsx): grows open and shrinks closed. */
export const TOOL_GROUP = cx(DISCLOSURE, "group/tools");
/** Its summary: a step's chip with a chevron that turns when open. */
export const TOOL_GROUP_SUMMARY = cx(
  STEP,
  "cursor-pointer list-none select-none hover:text-text [&::-webkit-details-marker]:hidden",
);
export const TOOL_GROUP_CHEVRON = "inline-block shrink-0 transition-transform duration-150 group-open/tools:rotate-90 motion-reduce:transition-none";
/** Its mark, its count and its failed count: one line each, never narrowed by a long list of tools. */
export const TOOL_GROUP_FIXED = "shrink-0 whitespace-nowrap";
/** Which tools, how many times: the one part that gives way, cut with an ellipsis (the title has it whole). */
export const TOOL_GROUP_TOOLS = "min-inline-0 truncate";
/** The calls, under the summary. */
export const TOOL_GROUP_BODY = "flex flex-col gap-2 pbs-2 ps-3";
/** A later reply folded whole: its blocks, spaced as the group's. */
export const TOOL_GROUP_REPLY = "flex flex-col gap-2";

/* ---------- The live turn (TurnLines.tsx) ---------- */

/** The agent's name heading its turn, with the live mark while it is there. */
export const TURN_WHO = "m-0 flex items-center gap-[7px] text-xs font-semibold text-muted tabular-nums";
/** "Done · 41 sec" after an earlier turn's last reply (in-app.html's done line). */
export const DONE_TAIL = "m-0 text-xs text-muted tabular-nums";
/** Opening a conversation: the glide alone in the message area, its line under it. */
export const OPENING = "flex flex-1 flex-col items-center justify-center gap-3 p-4 pbe-[3.75rem] text-center";
export const OPENING_TEXT = "m-0 text-sm font-semibold text-text";
export const OPENING_COUNT = "-mt-2 m-0 text-xs text-muted tabular-nums";

/* ---------- A reply's instructions (PromptSourcesButton.tsx) ---------- */

/** The line the button sits on: beside the turn's name line, or alone on a reply whose instructions changed. */
export const MSG_HEAD = "flex flex-wrap items-center gap-x-2 gap-y-1";
/** Around the button: muted, as the done line; changed, the button's own accent tone. */
export const PROMPT_PLACE = "inline-flex text-muted";
/** Its popover's content. */
export const PROMPT_POP = "flex max-block-[min(28rem,70vh)] flex-col gap-1 overflow-auto p-2 text-sm";
export const PROMPT_LIST = "m-0 mbe-1 flex list-none flex-col gap-1 p-0";
export const PROMPT_ROW = "flex flex-col gap-[1px] px-2 py-1 [overflow-wrap:anywhere]";
export const PROMPT_ROW_TOP = "flex flex-wrap items-center gap-x-2";
export const PROMPT_KIND = "font-medium";
export const PROMPT_PATH = "text-xs";
/** Where it comes from and its fingerprint, under its name. */
export const PROMPT_META = "flex flex-wrap items-center gap-x-2 text-xs text-muted";
/** "Added", "Removed", "Changed": a word, so it reads without colour. */
export const PROMPT_CHANGE = { added: "text-xs font-semibold text-ok-text", removed: "text-xs font-semibold text-bad-text", changed: "text-xs font-semibold text-pending-text" } as const;
export const PROMPT_NOTE = "m-0 px-2 pbe-1 text-xs text-muted";

/** A message’s Thinking: grows open and shrinks closed. */
export { DISCLOSURE as THINKING } from "../lib/look";
export const THINKING_SUMMARY = "cursor-pointer text-xs text-muted";
export const THINKING_TEXT = "m-0 text-xs whitespace-pre-wrap text-muted";

/* ---------- The composer and the start form ---------- */

export const COMPOSER = "relative flex-none border-bs border-border p-3";
/** The message form: its top line is the splitter that sizes the text box (COMPOSER_SPLITTER), not a border. */
export const COMPOSER_FORM = "relative flex-none p-3";
/** The splitter as the form's top line, across its whole width, over its padding. */
export const COMPOSER_SPLITTER = "-mt-3 -mx-3 mb-3";
/** The box draws the frame; its text area draws none (a phone's 16px keeps the page from zooming). */
export const COMPOSER_BOX = cx(
  "flex flex-col gap-2 rounded-md border border-border-strong bg-surface px-3 py-2",
  "[&_.ui-text-area]:min-block-0 [&_.ui-text-area]:inline-full [&_.ui-text-area]:resize-none [&_.ui-text-area]:rounded-none",
  "[&_.ui-text-area]:border-0 [&_.ui-text-area]:bg-transparent [&_.ui-text-area]:p-0 [&_.ui-text-area]:text-sm [&_.ui-text-area]:outline-none",
  "max-regular:[&_.ui-text-area]:text-[16px]",
  // The height the composer's top line dragged it to; unset, the box keeps its two rows.
  "[&_.ui-text-area]:h-(--composer-h)",
);
/** An ended conversation's foot, in the composer's place: what it says, then Reopen. */
export const ENDED_FOOT = "flex flex-wrap items-center gap-2";
/** Send at the end of the row, also when the row wraps. */
export const COMPOSER_TOOLS = "flex flex-wrap items-center gap-2 gap-y-[0.4rem] [&>.ui-button[data-tone=primary]]:ms-auto";
export const HINT = "text-xs text-muted";
export const START_FORM = "flex min-block-0 flex-1 flex-col gap-3 overflow-auto p-4";
export const LABEL = "flex flex-col gap-[0.2rem] text-xs font-semibold text-muted";
export const FORM_ROW = "flex flex-wrap items-center gap-2";

/* ---------- The veil over a conversation being compacted (CompactingVeil.tsx) ---------- */

/** The messages and the composer, which the veil covers; the head and its lines stay out of it. */
export const VEILED = "relative flex min-block-0 flex-1 flex-col";
/** Covered: a stacking context of its own, so nothing under the veil rises over it and the veil's level stays inside. */
export const VEILED_COVERED = "relative isolate flex min-block-0 flex-1 flex-col";
/** The messages' part and the composer's: no box of their own, so both are laid out as without it. */
export const VEILED_PART = "contents";
/** The composer held while the veil is lifted: dimmed, as a disabled control is. */
export const VEILED_HELD = "contents [&>*]:opacity-50";
/**
 * The veil's live region, by what it shows. `off`: in the page with nothing drawn, so the veil is
 * announced when it comes. `veil`: the theme's background, see-through and blurred, over the
 * messages and the composer, its words centred; in the theme's own colours, so it sits with both
 * the light and the dark palette. `lifted`: one line above the composer.
 */
export const VEIL: Record<"off" | "veil" | "lifted", string> = {
  off: "sr-only",
  veil: cx(
    "absolute inset-0 z-30 flex flex-col items-center justify-center overflow-auto p-4 text-center text-text",
    "bg-bg/70 backdrop-blur-[3px]",
  ),
  lifted: "flex flex-none flex-wrap items-center gap-2 border-bs border-border bg-surface-2 px-3 py-1 text-xs text-muted",
};
/** The veil's words, in a column no wider than a short line. */
export const VEIL_BOX = "flex max-inline-full inline-[20rem] flex-col items-center gap-2";
export const VEIL_TITLE = "m-0 text-sm font-semibold";
export const VEIL_DETAIL = "m-0 text-xs text-muted tabular-nums";
/** The bar across the column; the button a step under it. */
export const VEIL_BAR = "self-stretch";
export const VEIL_LIFT = "mbs-2";
/** The lifted veil's line: its words take the room, Show veil ends it. */
export const VEIL_LIFTED_TEXT = "m-0 min-inline-0 flex-1 tabular-nums";

/* ---------- What the provider says (ProviderNotes.tsx) ---------- */

/** The demo announced above a composer or Home's prompt: muted, the demo's dot leading it. */
export const DEMO_STRIP = "flex items-start gap-2 rounded-md border border-border bg-surface-2 px-3 py-2 text-xs text-muted";
/** Places the demo's dot (`provDot("p-demo")`) on the strip's first line. */
export const DEMO_DOT_PLACE = "mbs-[0.35em]";
export const DEMO_TEXT = "m-0 min-inline-0 [overflow-wrap:anywhere] [&_.ui-code]:whitespace-nowrap";
export const DEMO_LEAD = "font-semibold text-text";
/** Its place in the composer and on Home: above the box. */
export const DEMO_IN_COMPOSER = "mbe-2";
/** "Demo" beside the chip's dot. */
export const PK_DEMO = "flex-none text-muted";
/** Under the conversation's head: the model the outside agent ran, then the turn's notice. */
export const RUN_LINES = "flex flex-none flex-wrap items-baseline gap-x-3 gap-y-[2px] border-be border-border bg-bg px-3 py-1 text-xs text-muted";
export const RUN_LINES_EMPTY = "contents";
export const RUN_RAN = "min-inline-0 [overflow-wrap:anywhere]";
export const RUN_NOTICE = "min-inline-0 empty:hidden [overflow-wrap:anywhere] text-pending-text";
/** "est." after a cost. */
export const EST = "no-underline cursor-help";
/** The plan's usage in the chip's panel; at a limit, in the bad tone. */
export const PLAN_LINE = "m-0 px-2 pbe-1 text-xs text-muted";
export const PLAN_LINE_LIMITED = "m-0 px-2 pbe-1 text-xs text-bad-text";
export const PLAN_PART = "whitespace-nowrap";

/* ---------- A prepared conversation's note (PreparedNote.tsx) ---------- */

/** The provider's suggested next message (NextMessage.tsx): a row above the composer's box. */
export const NEXT_MESSAGE = "mbe-2 flex min-inline-0 items-center gap-2";
export const NEXT_MESSAGE_LEAD = "flex-none text-xs text-muted";

/** A plugin proposed the conversation and its task is unsent (ProposedNote.tsx): above the composer's box. */
export const PROPOSED_NOTE = "mbe-2 rounded-md border border-border bg-surface-2 px-3 py-2 text-xs text-muted [overflow-wrap:anywhere]";

/** What the preset's setup asked for and the workspace lacked: above the composer's box. */
export const PREPARED_NOTE = "mbe-2 flex items-start gap-2 rounded-md border border-border bg-surface-2 px-3 py-2 text-xs text-muted";
export const PREPARED_NOTE_LINES = "m-0 flex min-inline-0 flex-1 flex-col gap-1 p-0 list-none [overflow-wrap:anywhere]";

/* ---------- The review of a conversation an agent prepared (ReviewPanel.tsx) ---------- */

/** The messages' region while the review stands in its place: out of the layout, still in the page, so its scroll following stays attached. */
export const MESSAGES_AWAY = "hidden";

/* ---------- Go to the top, to the latest message (ScrollEnds.tsx) ---------- */

/** The messages and the buttons floating over their bottom right corner, which do not scroll with them. */
export const MESSAGES_FRAME = "relative flex min-block-0 flex-1 flex-col";
/** The messages while the buttons show: room at their end, so the last line never sits under them. */
export const MESSAGES_CLEAR = "pbe-[3.25rem]! max-regular:pbe-[4rem]!";
/** The two buttons, side by side, in the corner; the room between them lets clicks through to the messages. */
export const ENDS = "pointer-events-none absolute inset-be-3 end-4 z-2 flex gap-1 @max-[26rem]/dock:end-3";
/**
 * A button: a round tile over the text, faded out when there is nowhere to go (never focusable then),
 * and out of the row, so the other one keeps the corner rather than a gap where this one was.
 */
const END_BUTTON = cx(
  "pointer-events-auto rounded-full! border-border! bg-surface! shadow-pop hover:bg-surface-2!",
  "transition-[opacity,visibility] duration-150 motion-reduce:transition-none",
);
export const END: Record<"shown" | "hidden", string> = {
  shown: cx(END_BUTTON, "visible opacity-100"),
  hidden: cx(END_BUTTON, "invisible absolute! opacity-0"),
};
/** The panel: the conversation's body under its head, scrolled when the task is long. */
export const REVIEW = "flex min-block-0 flex-1 flex-col gap-3 overflow-auto p-4 @max-[26rem]/dock:p-3";
export const REVIEW_TITLE = "m-0 text-md font-semibold";
export const REVIEW_LEAD = "m-0 text-sm text-muted [overflow-wrap:anywhere]";
/** Its setup (ReviewSetup.tsx): the title, the pickers' row, Works in, the tags, one under another. */
export const REVIEW_SETUP = "flex flex-col gap-3";
export const REVIEW_TITLE_FIELD = "max-inline-[36rem]";
/** Labelled pickers side by side, wrapping onto more rows in a narrow panel. */
export const REVIEW_ROW = "flex min-inline-0 flex-wrap items-end gap-x-3 gap-y-2 [&_.ui-select]:max-inline-[16rem]";
/** The approval level's line under the pickers. */
export const REVIEW_NOTE = "-mbs-1 m-0 text-xs text-muted [overflow-wrap:anywhere]";
/** The folder beside Works in: its chip, its path and whose it is. */
export const REVIEW_PLACE = "flex min-inline-0 flex-wrap items-center gap-2 pbe-[0.3rem] text-sm [overflow-wrap:anywhere]";
export const REVIEW_FORM = "flex flex-col gap-2";
/** The task's box: many rows, resized by its corner, never narrower than the panel. */
export const REVIEW_TASK = "min-block-[8rem] inline-full resize-y";
/** The hint, then Reject and Send at the end, also when the row wraps. */
export const REVIEW_TOOLS = "flex flex-wrap items-center gap-2";
export const REVIEW_ACTIONS = "ms-auto flex flex-wrap items-center gap-2";
/** Reject's question: the optional reason, what it does, and its buttons. */
export const REVIEW_REJECT = "flex flex-col gap-2 rounded-sm border border-bad-border p-3";
export const REVIEW_REJECT_BUTTONS = "flex flex-wrap justify-end gap-2";
