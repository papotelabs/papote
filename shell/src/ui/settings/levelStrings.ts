// The words of Settings › Agents › Approval levels and Risk sizes (ApprovalLevels.tsx, LevelRules.tsx,
// RiskSizes.tsx, SizeChip.tsx) and of This workspace › Approval levels (WorkspaceLevels.tsx), as the
// other `*Strings.ts`: the shell's English catalogue for them, values put in by name, numbers in
// the locale, plurals by the locale's rules (state/catalog.ts). Items (`program:bash`) and level
// names are shown as they are.

import { catalogue } from "../../state/catalog";

const EN = {
  title: "Approval levels",
  intro: "A level says what an agent may do without asking, what it asks about and what is refused. Each conversation picks one in its agent chip; they are the same in every workspace, and a workspace may change one for itself, in the card below.",
  loading: "Loading the levels…",
  "new.button": "New level",
  "new.name": "Name of the new level",
  "new.placeholder": "Careful",
  "new.copyOf": "A copy of {level}.",
  "new.copyOfThis": "A copy of this level.",
  "new.create": "Create",
  cancel: "Cancel",
  name: "Name",
  description: "What it is for",
  delete: "Delete",
  reset: "Reset to Papote's",
  "delete.title": "Delete {level}?",
  "delete.conversations.one": "{count} conversation",
  "delete.conversations.other": "{count} conversations",
  "delete.defaults.one": "{count} default",
  "delete.defaults.other": "{count} defaults",
  "delete.uses": "{conversations} and {defaults} use it. They move to Only most important.",
  // The rules table
  "rules.label": "Rules of {level}, first match wins",
  "locked.words": "{words}: always asks, whatever is below.",
  "locked.wordsLarge": "{words}, when it is large: always asks, whatever is below.",
  "locked.tag": "Locked",
  "locked.state": "Ask",
  "rule.drag": "Drag to move this rule",
  "rule.size": "Size condition of {item}",
  "rule.state": "What {item} does",
  "rule.onceATurn": "once a turn",
  "rule.up": "Move {item} up",
  "rule.down": "Move {item} down",
  "rule.remove": "Remove {item}",
  "else.name": "Everything else",
  "else.words": "An act no row above names.",
  "else.state": "What everything else does",
  // Add rule
  "add.kind": "Add rule",
  "add.target": "Value or pattern",
  "add.button": "Add",
  "add.help": "A value, or a pattern with {star} in it ({example}). It goes above the first rule that would hide it.",
  // Try it
  "try.label": "Try it",
  "try.button": "Try",
  "try.empty": "Type an act, such as program:bash.",
  "try.answer": "{state}{once}: answered by {row}.",
  "try.once": " (once a turn)",
  // A size (SizeChip, the size controls)
  "size.small": "small",
  "size.medium": "medium",
  "size.large": "large",
  "size.title": "A {size} permission",
  // The add-a-row form of Risk sizes and of a workspace's levels (ItemRowForm.tsx)
  "row.target": "Value or pattern",
  "row.add": "Add",
  // Settings › Agents › Risk sizes (RiskSizes.tsx)
  "sizes.title": "Risk sizes",
  "sizes.intro": "Every permission has a size: small, medium or large. A level's rule may name a size, and every card shows it. The most specific row gives the size, a value beating a pattern; an item no row names has its kind's size. A workspace cannot change a size, so a size means the same everywhere.",
  "sizes.resetAll": "Reset all to Papote's",
  "sizes.loading": "Loading the sizes…",
  "sizes.changed": "Changed",
  "sizes.yours": "Yours",
  "sizes.lowered": "Papote rates this {size}.",
  "sizes.rowSize": "Size of {item}",
  "sizes.reset": "Reset",
  "sizes.remove": "Remove",
  "sizes.resetLabel": "Reset {item}",
  "sizes.removeLabel": "Remove {item}",
  "sizes.declaredBy": "declared by {plugin}",
  "sizes.add": "Add a row",
  "sizes.addSize": "Size of the new row",
  "sizes.taken": "{item} has a row already: change its size above.",
  "sizes.overrides": "Overrides the {size} that {plugin} declares.",
  "sizes.addTool": "Size a plugin tool",
  "sizes.pickTool": "Choose a tool",
  "sizes.addToolSize": "Size of the tool",
  "sizes.toolDeclares": "Its plugin declares it {size}.",
  "sizes.toolTaken": "{item} has a row already.",
  "sizes.toolsLoading": "Reading the plugins' tools…",
  "sizes.noTools": "No plugin added to this workspace has a tool.",
  "sizes.toolsFailed": "The tools of {plugins} could not be read.",
  // Settings › This workspace › Approval levels (WorkspaceLevels.tsx)
  "ws.title": "In {workspace}",
  "ws.intro": "Each level is the same in every workspace. {workspace} may add rows to one and change the state of a row it inherits; the rest is edited in the card above.",
  "ws.level": "Level",
  "ws.revertAll": "Revert all",
  "ws.loading": "Loading the level…",
  "ws.retry": "Try again",
  "ws.rows": "{level} in {workspace}",
  "ws.addedHere": "Added here",
  "ws.overridden": "Overridden",
  "ws.inherited": "Inherited",
  "ws.rowState": "What {item} does here",
  "ws.removeAdded": "Remove {item} from here",
  "ws.revert": "Revert",
  "ws.revertLabel": "Revert {item}",
  "ws.elseState": "What everything else does here",
  "ws.wordsWhen": "{words} · {condition}",
  "ws.when.medium-or-large": "medium or large",
  "ws.when.large": "large only",
  "ws.add": "Add a row here",
  "ws.addState": "What the new row does",
  "ws.taken": "{item} is added here already: change its state above.",
} as const;

export type LevelKey = keyof typeof EN;

const words = catalogue(EN);
/** The text of `key`, with `{name}` put in from `values`. */
export const lv = words.t;
/** The text of `base`'s plural form for `count` (`{count}` is put in too). */
export const lvCount = words.count;
/** The text of `key` cut around `{slot}`, for an element drawn there. */
export const lvAround = words.around;
