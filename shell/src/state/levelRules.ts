// The approval level editor's pure part (wiki: Permissions and approval levels › 4, 8): a rule's
// words, where a new rule goes, moving and changing rows, and what a workspace changes in a level.
// The server is the judge of every item and of which rows can never match (`neverUsed`); the checks
// here only catch what is plainly not an item before asking, and place a new row.

import type { ApprovalLevel, LevelOverride, LevelRule, LevelState, Matched, NeverUsed, SizeCondition, StateOverride } from "../api/levelWire";

/** The kinds a rule may name, in the order Add rule lists them, with an example target for each. */
export const RULE_KINDS: readonly { kind: string; example: string }[] = [
  { kind: "program", example: "bash" },
  { kind: "tool", example: "git.push" },
  { kind: "agent.call", example: "nested:rust.writer" },
  { kind: "settings.change", example: "maxCostPerTurn" },
  { kind: "plugin.add", example: "docker" },
  { kind: "plugin.grant", example: "docker:network:https://quay.io" },
  { kind: "page", example: "https://example.org" },
  { kind: "network", example: "https://*.docker.io" },
  { kind: "embed", example: "https://example.org" },
  { kind: "files.read", example: "${workspace}/**" },
  { kind: "files.write", example: "${workspace}/out/**" },
  { kind: "files.cache", example: "${cache}/**" },
  { kind: "secret", example: "git/token" },
  { kind: "capability", example: "clipboard.write" },
  { kind: "workspace.delete", example: "*" },
];

/** The size conditions, in the order the select lists them. */
export const SIZE_CONDITIONS: readonly SizeCondition[] = ["any", "medium-or-large", "large"];

/** The states, in the order the segmented control lists them. */
export const STATES: readonly LevelState[] = ["allow", "ask", "deny"];

/** The condition a rule has: absent reads as any size. */
export function conditionOf(rule: { size?: SizeCondition }): SizeCondition {
  return rule.size ?? "any";
}

/** The kind of an item written `kind:target` (the text before the first colon), or "". */
export function kindOf(item: string): string {
  const at = item.indexOf(":");
  return at < 0 ? "" : item.slice(0, at);
}

/** The target of an item written `kind:target`. */
export function targetOf(item: string): string {
  const at = item.indexOf(":");
  return at < 0 ? item : item.slice(at + 1);
}

/** One kind's sentence: `t` is the target, `any` when it is `*`, `item` the whole item. */
type Words = (t: string, any: boolean, item: string) => string;

const place = (s: string) => s.replace("${workspace}", "the workspace").replace("${data}", "Papote's data").replace("${cache}", "the cache");

function programWords(t: string, any: boolean, item: string): string {
  if (any) return "Runs any program";
  return isGlob(item) ? `Runs any program matching ${t}` : `Runs ${t}`;
}

function toolWords(t: string, any: boolean): string {
  if (any) return "Calls any plugin tool";
  return t.endsWith(".*") ? `Calls any tool of ${t.slice(0, -2)}` : `Calls ${t}`;
}

function pluginGrantWords(t: string, any: boolean): string {
  if (any) return "Adds any permission to any plugin";
  const at = t.indexOf(":");
  if (at < 0) return `Adds any permission to ${t}`;
  const inner = itemWords(t.slice(at + 1));
  return `Adds to ${t.slice(0, at)}: ${inner.charAt(0).toLowerCase()}${inner.slice(1)}`;
}

const WORDS: Readonly<Record<string, Words>> = {
  program: programWords,
  tool: toolWords,
  "agent.call": (t, any) => (any ? "Calls any other agent" : `Calls the agent ${t.replace(/^[a-z]+:/, "")}`),
  "settings.change": (t, any) => (any ? "Changes any setting" : `Changes the setting ${t}`),
  "plugin.add": (t, any) => (any ? "Adds any plugin" : `Adds the plugin ${t}`),
  "plugin.grant": pluginGrantWords,
  page: (t, any) => (any ? "Opens any page" : `Opens pages of ${t}`),
  network: (t, any) => (any ? "Connects anywhere" : `Connects to ${t}`),
  embed: (t, any) => (any ? "Shows any address in a frame" : `Shows ${t} in a frame`),
  "files.read": (t) => `Reads ${place(t)}`,
  "files.write": (t) => `Writes ${place(t)}`,
  "files.cache": (t) => `Keeps cache files in ${place(t)}`,
  secret: (t) => `Reads the secret ${t}`,
  capability: (t) => `Uses ${t}`,
  "workspace.delete": () => "Deletes a workspace",
};

/** What an item lets happen, in a sentence; a glob says what it covers. The server's words are the reference. */
export function itemWords(item: string): string {
  const words = Object.hasOwn(WORDS, kindOf(item)) ? WORDS[kindOf(item)] : undefined;
  if (words === undefined) return item;
  const t = targetOf(item);
  return words(t, t === "*", item);
}

/** A rule item as typed, or why it is not one. */
export type RuleItem = { ok: true; item: string } | { ok: false; error: string };

/** Reads the kind and the target a person typed in Add rule. */
export function ruleItem(kind: string, target: string): RuleItem {
  const text = target.trim();
  if (!RULE_KINDS.some((k) => k.kind === kind)) return { ok: false, error: "Choose what the rule is about." };
  if (text === "") return { ok: false, error: "Type a name, or a pattern with * in it." };
  if (/\s/.test(text) && kind !== "files.read" && kind !== "files.write" && kind !== "files.cache") {
    return { ok: false, error: "No spaces here: one name, or a pattern with * in it." };
  }
  return { ok: true, item: `${kind}:${text}` };
}

/** Whether `item` is a glob (its target has a `*`). */
export function isGlob(item: string): boolean {
  return targetOf(item).includes("*");
}

/** A pattern as a regular expression: `**` crosses folders, `*` stays inside a name. */
function pattern(glob: string): RegExp {
  const escape = (text: string) => text.replace(/[.+?^${}()|[\]\\]/g, String.raw`\$&`);
  const body = glob
    .split("**")
    .map((deep) => deep.split("*").map(escape).join("[^/]*"))
    .join(".*");
  return new RegExp(`^${body}$`);
}

/** Whether `upper` covers all of `item`: the same kind, and its glob matches the other's target. */
export function covers(upper: string, item: string): boolean {
  if (kindOf(upper) !== kindOf(item)) return false;
  const [from, to] = [targetOf(upper), targetOf(item)];
  if (from === to) return true;
  if (!from.includes("*")) return false;
  // A glob inside a glob: matched as text, which is how the server's "covers" starts too.
  return pattern(from).test(to) || pattern(from).test(to.replaceAll("*", "x"));
}

/** Where a new rule goes: above the first rule that would hide it, else at the end. */
export function insertionIndex(rules: readonly LevelRule[], item: string): number {
  const at = rules.findIndex((r) => covers(r.item, item));
  return at < 0 ? rules.length : at;
}

/** `rules` with `rule` added where it is not hidden. */
export function withRule(rules: readonly LevelRule[], rule: LevelRule): LevelRule[] {
  const next = [...rules];
  next.splice(insertionIndex(rules, rule.item), 0, rule);
  return next;
}

/** `rules` with the one at `from` moved to `to` (both clamped); the same list when nothing moves. */
export function moveRule(rules: readonly LevelRule[], from: number, to: number): LevelRule[] {
  const target = Math.max(0, Math.min(rules.length - 1, to));
  if (from < 0 || from >= rules.length || from === target) return [...rules];
  const next = [...rules];
  const [moved] = next.splice(from, 1);
  if (moved !== undefined) next.splice(target, 0, moved);
  return next;
}

/** `rules` with row `index` changed by `change`; "once a turn" is kept only on Ask. */
export function changeRule(rules: readonly LevelRule[], index: number, change: Partial<LevelRule>): LevelRule[] {
  return rules.map((rule, i) => {
    if (i !== index) return rule;
    const next: LevelRule = { ...rule, ...change };
    if (next.size === "any") delete next.size;
    if (next.state !== "ask" || next.onceATurn !== true) delete next.onceATurn;
    return next;
  });
}

/** `rules` without row `index`. */
export function withoutRule(rules: readonly LevelRule[], index: number): LevelRule[] {
  return rules.filter((_, i) => i !== index);
}

/** The words for one row of a level: where a `Matched` points. */
export function matchedName(matched: Matched): string {
  if (matched.row === "locked") return matched.index === 0 ? "the locked row for large permissions" : "the locked row for deleting a workspace";
  if (matched.row === "rule") return `rule ${matched.index + 1}`;
  return "Everything else";
}

/** The rule above that hides rule `index`, as a sentence, or null when nothing does. */
export function neverUsedNote(level: ApprovalLevel, never: readonly NeverUsed[], index: number): string | null {
  const found = never.find((n) => n.rule === index);
  if (found === undefined) return null;
  const by = found.covered_by;
  const above = by.row === "rule" ? level.rules[by.index]?.item : undefined;
  return above !== undefined ? `Never used: ${above} covers it first.` : `Never used: ${matchedName(by)} covers it first.`;
}

/** A state's word, as the buttons say it. */
export function stateWord(state: LevelState): string {
  if (state === "allow") return "Allow";
  return state === "ask" ? "Ask" : "Deny";
}

/** A size condition in words, as the select says it. */
export function conditionWord(condition: SizeCondition): string {
  if (condition === "large") return "Large only";
  if (condition === "medium-or-large") return "Medium or large";
  return "Any size";
}

/** A rule in the order it is shown: its item, then what it applies to and what it does. */
export function ruleLine(rule: LevelRule): string {
  const when = conditionOf(rule) === "any" ? "" : ` · ${conditionWord(conditionOf(rule)).toLowerCase()}`;
  return `${rule.item}${when} → ${stateWord(rule.state)}`;
}

/** What the person's workspace changes in `level` to make `merged`: the diff the server stores. */
export function overrideOf(global: ApprovalLevel, merged: ApprovalLevel): LevelOverride {
  const added = Math.max(0, merged.rules.length - global.rules.length);
  const states: StateOverride[] = [];
  global.rules.forEach((rule, i) => {
    const here = merged.rules[added + i];
    if (here !== undefined && here.state !== rule.state) {
      states.push({ item: rule.item, ...(rule.size === undefined ? {} : { size: rule.size }), state: here.state });
    }
  });
  const override: LevelOverride = { level: global.id, added: merged.rules.slice(0, added), states };
  if (merged.everythingElse !== global.everythingElse) override.everythingElse = merged.everythingElse;
  return override;
}

/** Whether a workspace changes nothing in a level: no row added, no state changed. */
export function overrideIsEmpty(change: LevelOverride): boolean {
  return change.added.length === 0 && change.states.length === 0 && change.everythingElse === undefined;
}

/** The state `rule` has in a workspace whose changes are `change`: its own when it is not changed. */
export function stateHere(change: LevelOverride, rule: LevelRule): LevelState {
  const found = change.states.find((s) => s.item === rule.item && (s.size ?? "any") === conditionOf(rule));
  return found?.state ?? rule.state;
}

/** `change` with the state of the inherited `rule` set to `state`; back to the level's own drops the entry. */
export function withStateHere(change: LevelOverride, rule: LevelRule, state: LevelState): LevelOverride {
  const others = change.states.filter((s) => !(s.item === rule.item && (s.size ?? "any") === conditionOf(rule)));
  const states: StateOverride[] =
    state === rule.state ? others : [...others, { item: rule.item, ...(rule.size === undefined ? {} : { size: rule.size }), state }];
  return { ...change, states };
}
