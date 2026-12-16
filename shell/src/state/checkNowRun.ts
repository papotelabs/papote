// The Papote card's Check now (state/checkNow.ts), wired to Papote's update store, the plugins'
// sources and offers, and Update all's confirmation, as the digest toast's Update now opens it
// (state/pluginUpdateNews.ts): Papote's own update listed first when on offer.

import { checkPluginSources, createCheckNow } from "./checkNow";
import { papoteUpdate } from "./papoteUpdateStep";
import { openUpdateAll } from "./pluginUpdateNews";
import { pluginUpdates } from "./pluginUpdates";
import { updates } from "./updateClient";

export const checkNow = createCheckNow({
  checkPapote: () => updates.check(),
  checkPlugins: () => checkPluginSources(),
  hasUpdates: () => pluginUpdates.offers.length > 0 || papoteUpdate() !== null,
  offerUpdates: openUpdateAll,
});
