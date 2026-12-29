// A provider row's problem as the shell reads it. Ollama with no model pulled is `no-model`; a
// core older than that problem said `not-found` with the detail "no model is pulled yet", read here
// as `no-model` too, so "not running" is said only of an Ollama that does not answer. Pure.

import type { ProviderProblem } from "@bindings/ProviderProblem";
import type { ProviderStatus } from "@bindings/ProviderStatus";

/** An older core's detail for an Ollama that answers with no model. */
const NO_MODEL_DETAIL = /\bno model\b/i;

/** The row's problem; null for none. */
export function problemOf(row: Pick<ProviderStatus, "id" | "problem" | "detail">): ProviderProblem | null {
  if (row.problem === "not-found" && row.id === "ollama" && NO_MODEL_DETAIL.test(row.detail)) return "no-model";
  return row.problem;
}
