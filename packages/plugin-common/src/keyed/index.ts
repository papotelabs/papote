// The views the key-based provider plugins (Mistral, Mammouth, OpenAI) share: the tab
// (`startTab`) and the Dashboard panel (`startPanel`), each started by a plugin's view with what
// the plugin is (`KeyedProvider`), the check of the backend's answer, the model and the words.
// Bundled into each plugin's views by esbuild. The backend half is each plugin's own
// `status.read`, which passes on the core's `provider.status`.

export type { KeyedProvider, OwnWords } from "./plugin.ts";
export { KEY_SECRET, priceOf, statusOf, type KeyFound, type ModelPriceUsd, type ProviderModel, type ProviderPluginStatus, type ProviderState, type Tier, type TierRow } from "./types.ts";
export { chosenBy, columnsOf, defaultModel, hasKey, keyLook, keyRefused, modelLabel, pricedCount, stateLook, type Chosen } from "./model.ts";
export { strings, type Key, type Strings } from "./strings.ts";
export { startTab } from "./tab.ts";
export { startPanel } from "./panel.ts";
