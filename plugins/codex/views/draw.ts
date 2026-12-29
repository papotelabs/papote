// What the tab and the panel draw alike: the reads of the two sources (each on its own, so one
// failing never hides the other), the overall line, a service, the CLI that is not set up, the
// sign-in help and the usage limits' note. Only `ui-*` components; the words come from strings.ts.
// What every provider plugin shares is in `@papote/plugin/provider`.

import {
  cliEmpty, createReader, field, overallLine, providersLink, readSource, readStatusAs, serviceLook, serviceRow, small,
  type CliAbsence, type FailedPlace, type ProviderReader, type Source,
} from "@papote/plugin/provider";
import { el, type ElementNode } from "@papote/plugin/view";
import { cliOf, isStatusRead, type CodexCli, type Service, type StatusRead } from "../shared/types.ts";
import type { Key, Strings } from "./strings.ts";

export { Region, loading, providersLink, readRefreshMinutes, sentence, small, type Source } from "@papote/plugin/provider";

/** Where OpenAI says how to install the Codex CLI. */
export const INSTALL_GUIDE = "https://github.com/openai/codex";
/** The status page's address, until a read says its own. */
export const STATUS_PAGE = "https://status.openai.com";

/** `s` whose "Reading…" names what is read: the words of `key`. */
export const naming = (s: Strings, key: Key): Strings => ({ ...s, t: (k, vars) => s.t(k === "reading" ? key : k, vars) });

/** The Codex CLI's state; `refresh` detects it again (`codex --version`). */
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

/** The overall line: the status pill every provider draws. */
export const overall = (status: StatusRead["status"], s: Strings) => overallLine(status, s.t("allOk"));

/** One service and its state, in a mark and words. */
export const service = (x: Service, s: Strings) => serviceRow(x, s, serviceLook);

/** Where the read of the CLI's state is told, in the tab and the panel alike: one toast for both. */
export const cliPlace = (s: Strings): FailedPlace => ({ id: "read:cli", what: s.t("cliNotLoaded"), locale: s.locale });

/**
 * No `codex` is ready for the plugin (`missing`, `notGranted` or `blocked`): not set up, never a
 * failure, with the one remedy of its state in the shared words (`cliEmpty`). `short` is the
 * panel's: the badge and one line.
 */
export function cliAbsent(state: CliAbsence, s: Strings, short = false): ElementNode[] {
  return cliEmpty({
    locale: s.locale, state, plugin: "codex", program: "codex", name: s.t("cliName"), title: s.t("noCli"), icon: "square-terminal",
    install: { command: s.t("installCommand"), guide: { href: INSTALL_GUIDE, label: s.t("installGuide") } }, settingsLabel: s.t("pluginSettings"),
  }, short);
}

/** A sentence of the sign-in (`signIn`, `signInNote`): `codex login` as code, and the link to the providers. */
export function signInHelp(s: Strings, key: "signIn" | "signInNote" = "signIn", quiet = false) {
  return el("ui-text", { size: "small", ...(quiet ? { emphasis: "low" as const } : {}) }, s.rich(key, {
    command: el("ui-code", {}, [s.t("signInCommand")]),
    providers: providersLink(s.locale),
  }));
}

/** That the CLI reports no plan and no usage limits, and where Codex shows them. */
export function limitsNote(s: Strings) {
  return el("ui-stack", { gap: 1 }, [
    el("ui-text", {}, s.rich("limitsNone", { command: el("ui-code", {}, [s.t("limitsCommand")]) })),
    small(s.t("limitsWhere")),
  ]);
}
