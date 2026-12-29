// What the OpenAI plugin is, for the views it shares with the other key-based provider plugins
// (@papote/plugin-common/keyed): its id (the provider's), its key's variable, where an OpenAI
// account makes its API keys, and OpenAI's service status page, which its tab links to (the Codex
// plugin reads that page's services).

import type { KeyedProvider } from "@papote/plugin-common/keyed";

export const PLUGIN: KeyedProvider = {
  id: "openai",
  name: "OpenAI",
  icon: "hexagon",
  keyVariable: "OPENAI_API_KEY",
  outside: "https://status.openai.com",
  account: "https://platform.openai.com/api-keys",
  words: {
    outsideHeading: "Service status",
    outsideText: "OpenAI's own page says whether its API is up. It opens in your browser.",
    outsideLink: "status.openai.com",
  },
};
