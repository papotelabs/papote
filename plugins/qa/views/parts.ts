// Small pieces both the findings table and the detail draw: the badges of a finding's kind,
// severity and state, and the link to the conversation fixing it.

import { el, type Tone, type WireElement } from "@papote/plugin/view";
import type { Finding, FindingKind, FindingState, RunState, Severity } from "../shared/types.ts";
import { conversationLink } from "./model.ts";
import type { Key, Strings } from "./strings.ts";

const KIND: Record<FindingKind, { key: Key; icon: string }> = {
  bug: { key: "kindBug", icon: "bug" },
  spec: { key: "kindSpec", icon: "file-text" },
  ui: { key: "kindUi", icon: "layout-dashboard" },
};
const SEVERITY: Record<Severity, { key: Key; tone: Tone }> = {
  high: { key: "sevHigh", tone: "danger" },
  medium: { key: "sevMedium", tone: "warning" },
  low: { key: "sevLow", tone: "neutral" },
};
const STATE: Record<FindingState, { key: Key; tone: Tone }> = {
  new: { key: "stateNew", tone: "primary" },
  fixing: { key: "stateFixing", tone: "warning" },
  fixed: { key: "stateFixed", tone: "success" },
  ignored: { key: "stateIgnored", tone: "neutral" },
};
export const RUN_STATE: Record<RunState, { key: Key; tone: Tone }> = {
  running: { key: "runRunning", tone: "warning" },
  done: { key: "runDone", tone: "success" },
  stopped: { key: "runStopped", tone: "neutral" },
  failed: { key: "runFailed", tone: "danger" },
};

/** The words of a kind, a severity, a state. */
export const kindWord = (s: Strings, kind: FindingKind): string => s.t(KIND[kind].key);
export const severityWord = (s: Strings, severity: Severity): string => s.t(SEVERITY[severity].key);
export const stateWord = (s: Strings, state: FindingState): string => s.t(STATE[state].key);

export const kindBadge = (s: Strings, kind: FindingKind): WireElement => el("ui-badge", { icon: KIND[kind].icon }, [kindWord(s, kind)]);
export const severityBadge = (s: Strings, severity: Severity): WireElement => el("ui-badge", { tone: SEVERITY[severity].tone }, [severityWord(s, severity)]);
export const stateBadge = (s: Strings, state: FindingState): WireElement => el("ui-badge", { tone: STATE[state].tone, mark: true }, [stateWord(s, state)]);

/** "Fixing in: <title>" with a link to the conversation, for a finding being fixed; null for another. */
export function fixingLink(s: Strings, finding: Finding): WireElement | null {
  const conversation = finding.fixConversation;
  if (finding.state !== "fixing" || !conversation) return null;
  return el("ui-text", { size: "small" }, [`${s.t("fixingIn")} `, el("ui-link", { href: conversationLink(conversation.id) }, [conversation.title])]);
}
