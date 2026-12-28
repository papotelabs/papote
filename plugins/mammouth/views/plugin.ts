// What the Mammouth plugin is, for the views it shares with the other key-based provider plugins
// (@papote/plugin-common/keyed): its id (the provider's), its key's variable, where a Mammouth
// account makes its API keys, and Mammouth's API documentation, which its tab links to. No status
// page: Papote knows of no public one for Mammouth. Its model list is long, so it takes the tab's
// width.

import type { KeyedProvider } from "@papote/plugin-common/keyed";

export const PLUGIN: KeyedProvider = {
  id: "mammouth",
  name: "Mammouth",
  icon: "layers",
  keyVariable: "MAMMOUTH_API_KEY",
  outside: "https://info.mammouth.ai/docs/api-quick-start/",
  account: "https://mammouth.ai/app/account/settings/api",
  wideModels: true,
  words: {
    outsideHeading: "Documentation",
    outsideText: "Mammouth's API documentation opens in your browser. Papote knows of no public status page for Mammouth, so none is shown.",
    outsideLink: "Mammouth API quick start",
    keyGetText: "Get a key in {account}. API credits are separate from the Mammouth chat subscription.",
    keyNewText: "Make a new key in {account}, and check that the account has API credits.",
    tiersSub: "Agents ask for a tier; each runs this model. Change them in Settings › Agents & models › Model tiers, which lists only the providers Papote can run now: Mammouth appears there once it has a key Mammouth accepts. Until then these are Papote's defaults.",
    pricesNote: "Prices in US dollars per million tokens, as Papote's price table holds them. A model without one is counted at Mammouth's dearest price by Papote's cost cap.",
  },
};
