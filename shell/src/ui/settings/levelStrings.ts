// The words of Settings › Agents & models › Approval levels and Risk sizes (ApprovalLevels.tsx, LevelRules.tsx,
// LockedRows.tsx, AlwaysDeny.tsx, RiskSizes.tsx, SizeChip.tsx), as the
// other `*Strings.ts`: the shell's English catalogue for them, values put in by name, numbers in
// the locale, plurals by the locale's rules (state/catalog.ts). Items (`program:bash`) and level
// names are shown as they are.

import { catalogue } from "../../state/catalog";

const EN = {
  title: "Approval levels",
  intro: "A level says what an agent may do without asking, what it asks about and what is refused. Each conversation picks one in its agent chip. Always Allow on a command's card adds a row at the top of the conversation's level, here.",
  introTemplate: "The levels a workspace created later is given. Reset puts a built-in level back to Papote's rows, here only.",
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
  "locked.words": "Asks on every level that asks at all, whatever is below.",
  "locked.wordsLarge": "When it is large: asks on every level that asks at all, whatever is below.",
  "locked.tag": "Locked · Ask",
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
  // A row named in a sentence: Try it's answer, a "Never used" note (levelRowNames.ts)
  "row.rule": "“{words}” (rule {number})",
  "row.ruleNumber": "rule {number}",
  "row.denied": "“{words}” in Always deny",
  "row.alwaysDeny": "Always deny",
  "row.locked": "the locked row “{words}”",
  "row.lockedAny": "a locked row",
  "never.above": "Never used: “{words}” above covers it first.",
  "never.by": "Never used: {row} covers it first.",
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
  "sizes.filter": "Filter the sizes",
  "sizes.noMatch": "No size matches “{filter}”.",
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
  "sizes.taken": "{item} has a row already: change its size in the list.",
  "sizes.overrides": "Overrides the {size} that {plugin} declares.",
  "sizes.addTool": "Size a plugin tool",
  "sizes.pickTool": "Choose a tool",
  "sizes.addToolSize": "Size of the tool",
  "sizes.toolDeclares": "Its plugin declares it {size}.",
  "sizes.toolTaken": "{item} has a row already.",
  "sizes.toolsLoading": "Reading the plugins' tools…",
  "sizes.noTools": "No plugin added to this workspace has a tool.",
  "sizes.toolsFailed": "The tools of {plugins} could not be read.",
  // The locked rows, above everything (LockedRows.tsx)
  "lockedRows.title": "Locked rows",
  "lockedRows.intro": "A level that asks at all answers these first, before Always deny and its own rules: no row can make them allow. A level with no Ask row never asks, so they do not apply to it.",
  "lockedRows.none": "The locked rows show once a level is read.",
  "lockedRows.neverAsks": "This level never asks: none of its rows is Ask, so the locked rows do not apply to it. Only a deny refuses.",
  // Always deny (AlwaysDeny.tsx)
  "deny.title": "Always deny",
  "deny.intro": "Refused at once, with no card, whatever the level says. A Never on a command's card adds its program or host here.",
  "deny.introTemplate": "Refused at once, with no card, whatever the level says. A workspace created later starts with this list.",
  "deny.label": "Always deny, checked in order",
  "deny.loading": "Loading the list…",
  "deny.empty": "Nothing is always denied.",
  "deny.add": "Always deny",
  "deny.state": "Deny",
  "deny.remove": "Remove {item} from Always deny",
  "deny.taken": "{item} is always denied already.",
  "deny.retry": "Try again",
} as const;

export type LevelKey = keyof typeof EN;

const words = catalogue(EN);
/** The text of `key`, with `{name}` put in from `values`. */
export const lv = words.t;
/** The text of `base`'s plural form for `count` (`{count}` is put in too). */
export const lvCount = words.count;
/** The text of `key` cut around `{slot}`, for an element drawn there. */
export const lvAround = words.around;
