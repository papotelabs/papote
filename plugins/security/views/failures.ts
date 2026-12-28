// How the Security views tell a failure (plugin authoring guide › Failures and starts go through
// toasts): never as text or a callout in their layout. A read that failed is a danger toast with
// the backend's words and Retry, told once and not at each poll (`ReadTeller`), and the findings'
// place says "Findings not loaded", muted, with Retry, when there is nothing to show. An action
// refused (Stop, Take back) is a toast; Mark safe's refusal is its dialog's `error`.

import { wordedTellers } from "@papote/plugin-common/failures";
import type { PanelKey } from "./panel/strings.ts";
import type { Key } from "./strings.ts";

/** The toasts' ids: a failure told again replaces its toast. */
export const TOAST = { read: "security-tab-findings", action: "security-tab-action", panel: "security-panel-findings" } as const;

/** The tellers in the tab's words, and in the Dashboard panel's. */
export const tabTellers = wordedTellers<Key>("retry");
export const panelTellers = wordedTellers<PanelKey>("retry");
