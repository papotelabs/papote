// What the tab and the panel draw alike: the reads of the two sources (each on its own, so one
// failing never hides the other), the overall line, a service, the sign-in help and the usage
// limits' note. Only `ui-*` components; the words come from strings.ts. What every provider
// plugin shares is in `@papote/plugin/provider`.

import {
  createReader, field, overallLook, overallRow, overallText, readSource, readStatusAs, serviceLook, serviceRow, small, type ProviderReader, type Source,
} from "@papote/plugin/provider";
import { el, workspaceLink } from "@papote/plugin/view";
import { cliOf, isStatusRead, type CodexCli, type Service, type StatusRead } from "../shared/types.ts";
import type { Strings } from "./strings.ts";

export { Region, failure, loading, readRefreshMinutes, small, type Source } from "@papote/plugin/provider";

/** The address of Settings › Providers & models (the Codex provider's page). */
export const PROVIDERS = workspaceLink(["settings", "providers"]);

/** The status page's address, until a read says its own. */
export const STATUS_PAGE = "https://status.openai.com";

/** The Codex CLI's state; `refresh` runs `codex --version` again. */
export const readCli = (refresh = false): Promise<Source<CodexCli>> =>
  readSource("cli.inspect", refresh ? { refresh: true } : {}, (v) => cliOf(field(v, "cli")));

/** The status page; `fresh` skips the answer the backend shares for a minute. */
export const readStatus = (fresh = false): Promise<Source<StatusRead>> => readStatusAs(isStatusRead, fresh);

/** What a view does with each source's answer. */
export interface Sinks {
  cli(value: Source<CodexCli>): void;
  status(value: Source<StatusRead>): void;
}

export type Reader = Omit<ProviderReader, "extra">;

export const reader = (sinks: Sinks): Reader => createReader({ cli: readCli, status: readStatus }, sinks);

/** The overall line: a mark and words. */
export function overall(status: StatusRead["status"], s: Strings) {
  return overallRow(overallLook(status.indicator), overallText(status.indicator, status.description, s.t("allOk")));
}

/** One service and its state, in a mark and words. */
export const service = (x: Service, s: Strings) => serviceRow(x, s, serviceLook);

/** "Run codex login in a terminal, then press Detect in Settings › Providers & models." */
export function signInHelp(s: Strings) {
  return el("ui-text", { size: "small" }, s.rich("signIn", {
    command: el("ui-code", {}, [s.t("signInCommand")]),
    providers: providersLink(s),
  }));
}

/** The link to Settings › Providers & models, where the Codex provider is set. */
export function providersLink(s: Strings) {
  return el("ui-link", { href: PROVIDERS }, [s.t("providers")]);
}

/** That the CLI reports no plan and no usage limits, and where Codex shows them. */
export function limitsNote(s: Strings) {
  return el("ui-stack", { gap: 1 }, [
    el("ui-text", {}, s.rich("limitsNone", { command: el("ui-code", {}, [s.t("limitsCommand")]) })),
    small(s.t("limitsWhere")),
  ]);
}
