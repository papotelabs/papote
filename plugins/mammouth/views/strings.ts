// The Mammouth plugin's words, for its tab and its Dashboard panel, by key with named
// placeholders, and the locale's numbers, prices, plurals and relative ages (wiki: UI component
// guidelines › 1. Text: i18n). English only until Papote gives plugins catalogues: a locale
// without its own falls back to `en`, while numbers, prices and plurals follow the view's locale
// all the same. The pattern is the Claude plugin's. A sentence that holds an element (a link, a
// variable's name) is one string too, its element a placeholder that `rich` fills.

import { fillerFor, formats, richText, supported, type Child, type RichPart } from "@papote/plugin/view";

const EN = {
  title: "Mammouth",
  intro: "Papote's Mammouth provider as it last detected it: its state, where its API key comes from, its models with their prices, and its tiers.",
  refresh: "Refresh",
  actions: "Mammouth actions",
  moreActions: "More actions",
  reading: "Reading…",
  detecting: "Detecting the providers again: this can take a few seconds.",
  detected: "Detected {age}",
  notDetected: "Not detected yet",
  failed: "Could not read the Mammouth provider's state: {reason}",
  providers: "Settings › Providers & models",
  pluginSettings: "the Mammouth plugin's settings",
  accountPage: "your Mammouth account's API settings",

  providerHeading: "Provider",
  "state.available": "Available",
  "state.not-configured": "Not configured",
  "state.not-supported-yet": "Not supported yet",
  isDefault: "Runs new conversations",
  notDefault: "Not the default provider",
  providerSub: "As Papote's Mammouth provider detected it. The default provider is chosen in {providers}.",

  keyHeading: "API key",
  "key.env": "Found in {variable}",
  "key.secret": "Found in Papote's secret store",
  "key.none": "No key found",
  "key.locked": "Secret store locked",
  keyEnvText: "The environment variable {variable} holds it; it comes before the key in {settings}.",
  keySecretText: "The key typed in {settings}, kept in Papote's secret store. Papote never shows it.",
  keyNoneText: "Set {variable} before starting Papote, or type the key in {settings}, then press Refresh.",
  keyGetText: "Get a key in {account}. API credits are separate from the Mammouth chat subscription.",
  keyLockedText: "{variable} is not set and Papote's secret store is locked, so whether a key is kept there is not known. Unlock it, then press Refresh.",
  "key.refused.env": "Refused by Mammouth: the key in {variable}",
  "key.refused.secret": "Refused by Mammouth: the key in Papote's secret store",
  "key.refused": "Refused by Mammouth",
  keyRefusedEnvText: "Mammouth refused the key in {variable}. Put a working key in {variable}, then start Papote again; or remove {variable} and type the key in {settings}.",
  keyRefusedSecretText: "Mammouth refused the key typed in {settings}. Type a working one there, then press Refresh.",
  keyRefusedText: "Mammouth refused the key. Replace it in {variable}, then start Papote again, or in {settings}, then press Refresh.",
  keyNewText: "Make a new key in {account}, and check that the account has API credits.",

  modelsHeading: "Models",
  "models.one": "{count} model",
  "models.other": "{count} models",
  fromApi: "{models}, as Mammouth's API listed them at the last detection.",
  fromBuiltIn: "{models}, from Papote's built-in list: Mammouth's API was not asked.",
  fromBuiltInFailed: "{models}, from Papote's built-in list.",
  listFailed: "Mammouth's model list could not be read: {reason}. Papote's built-in list is shown.",
  noModels: "No model offered.",
  colModel: "Model",
  colId: "Id",
  colInput: "Input",
  colOutput: "Output",
  noPrice: "Not known",
  pricesNote: "Prices in US dollars per million tokens, as Papote's price table holds them. A model without one is counted at Mammouth's dearest price by Papote's cost cap.",
  noPrices: "Papote knows no price for these models: its cost cap counts each at Mammouth's dearest price.",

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

  docsHeading: "Documentation",
  docsText: "Mammouth's API documentation opens in your browser. Papote knows of no public status page for Mammouth, so none is shown.",
  docsLink: "Mammouth API quick start",

  openTab: "Open the Mammouth tab",
  defaultModel: "Default model",
  modelCount: "Models",
  none: "None",
  setKey: "Set the key in {settings}.",
  replaceKeyEnv: "Replace the refused key in {variable}, then start Papote again. New keys: {account}.",
  replaceKeySecret: "Replace the refused key in {settings}. New keys: {account}.",
  replaceKey: "Replace the refused key in {variable} or {settings}. New keys: {account}.",

  justNow: "just now",
} as const;

export type Key = keyof typeof EN;
type Plural = Key extends infer K ? (K extends `${infer B}.other` ? B : never) : never;

const CATALOGUES: Record<string, Partial<Record<Key, string>>> = { en: EN };

/** The words and formats of one locale. */
export interface Strings {
  locale: string;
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

export function strings(locale: string): Strings {
  const loc = supported(locale);
  const words: Record<Key, string> = { ...EN, ...CATALOGUES[loc.split("-")[0] ?? "en"] };
  const number = new Intl.NumberFormat(loc);
  const usd = new Intl.NumberFormat(loc, { style: "currency", currency: "USD", minimumFractionDigits: 2, maximumFractionDigits: 4 });
  const rules = new Intl.PluralRules(loc);
  const format = (v: string | number) => (typeof v === "number" ? number.format(v) : v);
  const fill = fillerFor(loc);
  const ages = formats(loc);
  return {
    locale: loc,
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
