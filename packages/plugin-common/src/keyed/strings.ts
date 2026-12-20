// The words of a key-based provider plugin's tab and Dashboard panel, by key with named
// placeholders, and the locale's numbers, prices, plurals and relative ages (wiki: UI component
// guidelines › 1. Text: i18n). The shared words name the provider as `{provider}`, filled once
// with the plugin's name; a plugin's own words (`KeyedProvider.words`) come over them. English
// only until Papote gives plugins catalogues: a locale without its own falls back to `en`, while
// numbers, prices and plurals follow the view's locale all the same. A sentence that holds an
// element (a link, a variable's name) is one string too, its element a placeholder that `rich`
// fills.

import { fillerFor, formats, richText, supported, type Child, type RichPart } from "@papote/plugin/view";
import type { KeyedProvider } from "./plugin.ts";

const EN = {
  title: "{provider}",
  intro: "Papote's {provider} provider as it last detected it: its state, where its API key comes from, its models with their prices, and its tiers.",
  refresh: "Refresh",
  actions: "{provider} actions",
  moreActions: "More actions",
  reading: "Reading…",
  detecting: "Detecting the providers again: this can take a few seconds.",
  detected: "Detected {age}",
  notDetected: "Not detected yet",
  failed: "Could not read the {provider} provider's state: {reason}",
  providers: "Settings › Providers & models",
  pluginSettings: "the {provider} plugin's settings",
  accountPage: "your {provider} account's API settings",

  providerHeading: "Provider",
  "state.available": "Available",
  "state.not-configured": "Not configured",
  "state.not-supported-yet": "Not supported yet",
  isDefault: "Runs new conversations",
  notDefault: "Not the default provider",
  providerSub: "As Papote's {provider} provider detected it. The default provider is chosen in {providers}.",

  keyHeading: "API key",
  "key.env": "Found in {variable}",
  "key.secret": "Found in Papote's secret store",
  "key.none": "No key found",
  "key.locked": "Secret store locked",
  keyEnvText: "The environment variable {variable} holds it; it comes before the key in {settings}.",
  keySecretText: "The key typed in {settings}, kept in Papote's secret store. Papote never shows it.",
  keyNoneText: "Set {variable} before starting Papote, or type the key in {settings}, then press Refresh.",
  keyGetText: "Get a key in {account}.",
  keyLockedText: "{variable} is not set and Papote's secret store is locked, so whether a key is kept there is not known. Unlock it, then press Refresh.",
  "key.refused.env": "Refused by {provider}: the key in {variable}",
  "key.refused.secret": "Refused by {provider}: the key in Papote's secret store",
  "key.refused": "Refused by {provider}",
  keyRefusedEnvText: "{provider} refused the key in {variable}. Put a working key in {variable}, then start Papote again; or remove {variable} and type the key in {settings}.",
  keyRefusedSecretText: "{provider} refused the key typed in {settings}. Type a working one there, then press Refresh.",
  keyRefusedText: "{provider} refused the key. Replace it in {variable}, then start Papote again, or in {settings}, then press Refresh.",
  keyNewText: "Make a new key in {account}.",

  modelsHeading: "Models",
  "models.one": "{count} model",
  "models.other": "{count} models",
  fromApi: "{models}, as {provider}'s API listed them at the last detection.",
  fromBuiltIn: "{models}, from Papote's built-in list: {provider}'s API was not asked.",
  fromBuiltInFailed: "{models}, from Papote's built-in list.",
  listFailed: "{provider}'s model list could not be read: {reason}. Papote's built-in list is shown.",
  noModels: "No model offered.",
  colModel: "Model",
  colId: "Id",
  colInput: "Input",
  colOutput: "Output",
  noPrice: "Not known",
  pricesNote: "Prices in US dollars per million tokens, input and output, as Papote's price table holds them.",
  noPrices: "Papote knows no price for these models: its cost cap counts each at {provider}'s dearest price.",

  tiersHeading: "Tiers",
  tiersSub: "Agents ask for a tier; each runs this model. Change them in {providers}.",
  colTier: "Tier",
  colChosen: "Chosen by",
  "tier.fast": "Fast",
  "tier.balanced": "Balanced",
  "tier.best": "Best",
  unmapped: "Not mapped",
  standsIn: "Not mapped: {tier} runs in its place",
  chosenYou: "You",
  chosenPapote: "Papote's default",
  chosenGone: "Your choice {model} is not offered",
  noTiers: "No tier on this provider.",

  // The tab's last section, each plugin's own (its status page, its docs).
  outsideHeading: "",
  outsideText: "",
  outsideLink: "",

  openTab: "Open the {provider} tab",
  defaultModel: "Default model",
  modelCount: "Models",
  none: "None",
  setKey: "Set the key in {settings}.",
  replaceKeyEnv: "Replace the refused key in {variable}, then start Papote again.",
  replaceKeySecret: "Replace the refused key in {settings}.",
  replaceKey: "Replace the refused key in {variable} or {settings}.",
  // Follows each of the three above when the plugin names where keys are made.
  newKeys: "New keys: {account}.",

  justNow: "just now",
} as const;

export type Key = keyof typeof EN;
type Plural = Key extends infer K ? (K extends `${infer B}.other` ? B : never) : never;

const CATALOGUES: Record<string, Partial<Record<Key, string>>> = { en: EN };

/** The words and formats of one plugin in one locale. */
export interface Strings {
  locale: string;
  /** The plugin the words are for: the views read its links and its layout from it. */
  plugin: KeyedProvider;
  t(key: Key, vars?: Record<string, string | number>): string;
  /**
   * The sentence `key` as `el` children: each `{name}` of `parts` an element (or a function
   * making one), each of `vars` its text, filled in one pass (SDK `richText`).
   */
  rich(key: Key, parts: Readonly<Record<string, RichPart>>, vars?: Record<string, string | number>): Child[];
  /** A word of a family (`state`, `key`, `tier`) by its value, or the value itself when the family has none. */
  word(family: "state" | "key" | "tier", value: string, vars?: Record<string, string | number>): string;
  plural(key: Plural, count: number, vars?: Record<string, string | number>): string;
  /** An amount in US dollars, in the locale's way (`$4.00`, `1,36 $US`). */
  usd(amount: number): string;
  /** How long ago, in words (`3 minutes ago`, `just now`). */
  ago(ms: number, now: number): string;
}

/** The sentences that end with where keys are made, for a plugin that names the place. */
const WITH_NEW_KEYS = ["replaceKeyEnv", "replaceKeySecret", "replaceKey"] as const satisfies readonly Key[];

/** `plugin`'s words in a language: the shared ones, its own over them, the provider named. */
function wordsOf(plugin: KeyedProvider, language: string): Record<Key, string> {
  const words: Record<Key, string> = { ...EN, ...CATALOGUES[language], ...plugin.words };
  if (plugin.account !== undefined) {
    for (const key of WITH_NEW_KEYS) words[key] = `${words[key]} ${words.newKeys}`;
  }
  for (const key of Object.keys(words) as Key[]) words[key] = words[key].replaceAll("{provider}", plugin.name);
  return words;
}

export function strings(plugin: KeyedProvider, locale: string): Strings {
  const loc = supported(locale);
  const words = wordsOf(plugin, loc.split("-")[0] ?? "en");
  const number = new Intl.NumberFormat(loc);
  const usd = new Intl.NumberFormat(loc, { style: "currency", currency: "USD", minimumFractionDigits: 2, maximumFractionDigits: 4 });
  const rules = new Intl.PluralRules(loc);
  const format = (v: string | number) => (typeof v === "number" ? number.format(v) : v);
  const fill = fillerFor(loc);
  const ages = formats(loc);
  return {
    locale: loc,
    plugin,
    t: (key, vars) => fill(words[key], vars),
    rich: (key, parts, vars = {}) => {
      const texts = Object.fromEntries(Object.entries(vars).map(([name, v]) => [name, format(v)]));
      return richText(words[key], { ...texts, ...parts });
    },
    word: (family, value, vars) => {
      const key = `${family}.${value}`;
      return Object.hasOwn(words, key) ? fill(words[key as Key], vars) : value.replaceAll("-", " ");
    },
    plural: (key, count, vars) => {
      const form = `${key}.${rules.select(count)}`;
      const text = form in words ? words[form as Key] : words[`${key}.other`];
      return fill(text, { count, ...vars });
    },
    usd: (amount) => usd.format(amount),
    ago: (ms, now) => ages.ago(ms, now, words.justNow),
  };
}
