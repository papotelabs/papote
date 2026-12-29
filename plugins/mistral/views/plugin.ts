// What the Mistral plugin is, for the views it shares with the other key-based provider plugins
// (@papote/plugin-common/keyed): its id (the provider's), its key's variable, where a Mistral
// account makes its API keys, and Mistral's service status page, which its tab links to.

import type { KeyedProvider } from "@papote/plugin-common/keyed";

export const PLUGIN: KeyedProvider = {
  id: "mistral",
  name: "Mistral",
  icon: "wind",
  keyVariable: "MISTRAL_API_KEY",
  outside: "https://status.mistral.ai",
  account: "https://console.mistral.ai/api-keys",
  words: {
    outsideHeading: "Service status",
    outsideText: "Mistral's own page says whether its API is up. It opens in your browser.",
    outsideLink: "status.mistral.ai",
  },
};
