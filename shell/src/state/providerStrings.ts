// The words Papote says about the provider that runs a conversation (wiki: Claude Code provider ›
// What the person sees): the demo strip, "Demo" beside the chip's dot, the outside agent's model
// and notice lines, "est." beside its costs, the plan's usage, a provider's wait, and Settings ›
// Providers & models (keys `page.` to `tiers.`), and the "No AI provider found" dialog (`np.`). The shell has no
// i18n layer yet (wiki: UI component guidelines, "What exists"), so this is their English
// catalogue, the pattern of ui/lib/fileStrings.ts: named placeholders, numbers and times by `Intl`.

const EN = {
  "demo.chip": "Demo",
  "demo.lead": "Demo provider: no model is called, it only echoes your message.",
  "demo.reason": "Why: {reason}.",
  "demo.connect": "To connect one, install Claude Code and run {login}, or set {key}, then press {detect}.",
  "demo.detect": "Detect in Settings › Agents & models › Providers",
  "demo.choose": "Choose another provider in the agent chip to have a model answer.",
  "demo.label": "Demo provider: no model is called",
  "ran": "{provider} ran {model}",
  "est": "est.",
  "est.title": "An estimate at list price: the plan covers this provider's turns.",
  "plan.label": "Plan:",
  "plan.fiveHour": "5-hour window",
  "plan.sevenDay": "7-day",
  "plan.used": "{window} {used}",
  "plan.resets": "{window}, resets {when}",
  "plan.resetSince": "{window} reset since the last report",
  "plan.overage": "paid extra usage in use",
  "plan.limited": "limit reached",
  "plan.limitedUntil": "limit reached until {when}",
  "plan.none": "No usage reported yet: it shows after a turn.",
  "wait": "{provider} asks to wait {duration}",
  "wait.until": "{provider} asks to wait until {when} ({duration})",
  "wait.left": "{duration} left",
  // Settings › Agents & models › Providers (ui/settings/Providers.tsx).
  "page.scopeTitle": "For every workspace on this computer",
  "page.lead": "The providers Papote can run conversations on, and the one new conversations start on.",
  "list.label": "Providers",
  "list.loading": "Loading the providers…",
  "list.error": "The providers could not be listed: {error}.",
  "list.empty": "No provider is listed yet. Press Detect to look for them.",
  "retry": "Try again",
  "detect": "Detect",
  "detect.busy": "Detecting…",
  "detect.never": "Not detected yet",
  "detect.at": "Last detected {when} · from the environment Papote started with",
  "detect.failed": "Detect failed: {error}.",
  // Badges, in the case of the other badges ("Default", "Every workspace").
  "state.available": "Available",
  "state.not-configured": "Not configured",
  "state.not-supported-yet": "Detected, not supported yet",
  "kind.api": "API",
  "kind.outside-agent": "Outside agent",
  "kind.demo": "Demo",
  // Why a row is not configured, by its problem (state/providers.ts `problemLine`), and the one action that fixes it (`rowFix`).
  "problem.no-key": "Papote found no API key for {provider}.",
  "problem.bad-key": "{provider} refused the API key Papote has.",
  "problem.not-found": "{provider} is not installed, or Papote cannot find it.",
  "problem.not-found.api": "{provider} is not running on this computer.",
  "problem.too-old": "This version of {provider} is too old for Papote.",
  "problem.not-signed-in": "{provider} is installed, but not signed in.",
  "problem.check-failed": "Papote could not run {provider}.",
  "fix.setKey": "Set the API key",
  "fix.setKeyLabel": "Set the API key: {provider}",
  "fix.addPlugin": "Add the plugin",
  "fix.addPluginLabel": "Add the plugin: {provider}, where its API key is set",
  "fix.detect": "Detect again",
  "fix.detectLabel": "Detect again: {provider}",
  "advice.not-found": "Install it, then detect again.",
  "advice.too-old": "Update it, then detect again.",
  "advice.not-signed-in": "Sign in with it in a terminal, then detect again.",
  "advice.check-failed": "Check that it starts in a terminal, then detect again.",
  "models": "Models:",
  "default.mark": "Default",
  "default.yours": "your choice",
  "default.make": "Make default",
  "default.makeLabel": "Make default: {provider}",
  "default.making": "Saving…",
  "default.failed": "The default could not be changed: {error}.",
  "choice.automatic": "Default for new conversations: automatic. Papote picks the first available of the Anthropic API, Claude Code, then the demo.",
  "choice.forced": "Default for new conversations: {provider}.",
  "choice.saved": "Default for new conversations: {provider}, your choice.",
  "choice.toAutomatic": "Automatic",
  "choice.unavailable": "Your default, {saved}, is not available now; {used} is used.",
  "forced.PAPOTE_PROVIDER": "Set by PAPOTE_PROVIDER; unset it and start Papote again to choose here.",
  "forced.--provider": "Set by the --provider option Papote was started with; start it without it to choose here.",
  "env.note": "Detect reads the environment Papote started with. If you set a key or install a command after that, start Papote again from the place where it is set. Claude Code installed in ~/.local/bin, and signing in with claude auth login, are seen at once.",
  "unsupported.note": "Not supported yet: any OpenAI-compatible URL.",
  "advice.ollama.notFound": "Start it, then detect again. It needs no key; pull a model with ollama pull if it has none.",
  // A row's advice by its problem (state/providers.ts `adviceLine`): the variable comes before the plugin's key.
  "advice.bad-key": "Replace the refused key with a working one: in {variable}, then start Papote again; or, if {variable} is not set, in the {provider} plugin's settings, then press Detect.",
  "advice.bad-key.noVariable": "Replace the refused key with a working one: in its environment variable, then start Papote again; or in the {provider} plugin's settings, then press Detect.",
  // Settings › Providers & models › Tiers (ui/settings/Tiers.tsx).
  "tiers.title": "Tiers",
  "tiers.lead": "The model an agent gets when its file asks for a tier (fast, balanced or best). Pick one per provider, or keep Papote's default.",
  "tiers.loading": "Loading the tiers…",
  "tiers.error": "The tiers could not be listed: {error}.",
  "tiers.empty": "No provider is available, so no tier can be mapped yet.",
  "tiers.provider": "{provider} tiers",
  "tiers.fast": "Fast",
  "tiers.balanced": "Balanced",
  "tiers.best": "Best",
  "tiers.select": "{tier} model on {provider}",
  "tiers.defaultOption": "Default: {model}",
  "tiers.defaultNone": "Default: none",
  "tiers.gone": "{model} (not offered now)",
  "tiers.saved": "your choice",
  "tiers.byDefault": "Papote's default",
  "tiers.goneNote": "Your choice, {model}, is not offered now: the default runs.",
  "tiers.standsIn": "no model mapped: uses {tier}",
  "tiers.unmapped": "no model mapped",
  "tiers.noneMapped": "No tier is mapped on {provider}: an agent that asks for one skips the model in its file.",
  "tiers.saving": "Saving…",
  "tiers.failed": "{tier} on {provider} could not be set: {error}.",
  // "No AI provider found", the dialog after the boot (ui/frame/NoProviderDialog.tsx).
  "np.title": "No AI provider found",
  "np.readyTitle": "{provider} is ready",
  "np.lead": "Papote needs a provider to run its agents. Until you set one up, it runs the {demo}, which calls no model and only echoes your messages.",
  "np.demo": "demo",
  "np.readyLead": "New conversations now start on {provider}, {kind}. The demo is off.",
  "np.easiest": "easiest",
  "np.kind.claude-code": "on your Claude subscription",
  "np.kind.anthropic": "pay as you go, with an API key",
  "np.kind.gemini-cli": "with your Google account or a Gemini API key",
  "np.how.claude-code": "Install it, then sign in with {login}. No key needed.",
  "np.how.anthropic": "Create a key in the Claude Console and set {key}, then start Papote again.",
  "np.how.claude-code.too-old": "Update it with {update}, then press Detect again.",
  "np.how.claude-code.not-signed-in": "Sign in with {login}, then press Detect again.",
  "np.how.claude-code.check-failed": "Papote could not run it: check that {version} works, then press Detect again.",
  "np.how.gemini-cli": "Install it with {install}, then run {gemini} once to sign in with a Google account, or set {geminiKey} and start Papote again.",
  "np.how.gemini-cli.not-signed-in": "Run {gemini} once to sign in with a Google account, then press Detect again; or set {geminiKey} and start Papote again.",
  "np.guide": "Setup guide ↗",
  "np.guideLabel.claude-code": "Claude Code setup guide, opens in your browser",
  "np.guideLabel.anthropic": "Anthropic API getting started, opens in your browser",
  "np.guideLabel.gemini-cli": "Gemini CLI setup guide, opens in your browser",
  "np.checked": "Checked at {time}, when Papote started.",
  "np.checkedNever": "Not checked yet.",
  "np.detecting": "Looking for claude, gemini and API keys…",
  "np.again": "Checked again at {time}: still no provider Papote can use.",
  "np.found": "Checked again at {time}: {provider} found.",
  "np.found.claude-code": "Checked again at {time}: Claude Code found and signed in.",
  "np.found.gemini-cli": "Checked again at {time}: Gemini CLI found and signed in.",
  "np.env": "Papote sees an API key or a changed {path} only once it is started again from the place where you set them. Installing {claude} in {bin}, and signing in with {login}, are seen by Detect again at once.",
  // The same, when the server runs on another machine (state/noProvider.ts `serverPlace`): {server}
  // is "np.server.named" or "np.server".
  "np.how.claude-code.remote": "Install it on {server}, then sign in there with {login}. No key needed.",
  "np.how.anthropic.remote": "Create a key in the Claude Console and set {key} in the server's environment, then restart the server.",
  "np.how.claude-code.too-old.remote": "Update it on {server} with {update}, then press Detect again.",
  "np.how.claude-code.not-signed-in.remote": "Sign in there, on {server}, with {login}, then press Detect again.",
  "np.how.claude-code.check-failed.remote": "Papote could not run it on {server}: check there that {version} works, then press Detect again.",
  "np.how.gemini-cli.remote": "Install it on {server} with {install}, then run {gemini} there once to sign in with a Google account, or set {geminiKey} in the server's environment and restart the server.",
  "np.how.gemini-cli.not-signed-in.remote": "Run {gemini} there, on {server}, once to sign in with a Google account, then press Detect again; or set {geminiKey} in the server's environment and restart the server.",
  "np.checked.remote": "Checked at {time}, when the server started.",
  "np.env.remote": "The server sees an API key or a changed {path} only once it is restarted from the place where you set them, on {server}. Installing {claude} in {bin} there, and signing in there with {login}, are seen by Detect again at once.",
  "np.server.named": "the server ({host})",
  "np.server": "the server's machine",
  "np.settings": "Settings › Agents & models › Providers",
  "np.continue": "Continue with the demo",
  "np.detect": "Detect again",
  "np.detectTitle": "Look for the providers again",
  "np.start": "Start",
} as const;

export type ProviderStringKey = keyof typeof EN;

/**
 * A sentence cut at its placeholders, for a view that draws some values as elements (`code`):
 * text pieces as strings, a placeholder as `{ name }`.
 */
export function ptParts(key: ProviderStringKey): (string | { name: string })[] {
  return EN[key].split(/(\{\w+\})/).filter((p) => p !== "").map((p) => (/^\{\w+\}$/.test(p) ? { name: p.slice(1, -1) } : p));
}

/** The text of `key`, its `{name}` placeholders filled from `values` (numbers in the locale). */
export function pt(key: ProviderStringKey, values: Record<string, string | number> = {}): string {
  return EN[key].replace(/\{(\w+)\}/g, (whole, name: string) => {
    const value = values[name];
    if (value === undefined) return whole;
    return typeof value === "number" ? new Intl.NumberFormat().format(value) : value;
  });
}
