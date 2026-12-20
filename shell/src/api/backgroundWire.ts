// Background activities over the wire: the topic `background` (BackgroundSnapshot: `slots`, each an
// activity or `null`, patched with `set ["slots", i]`) and the three methods by which this
// connection declares its own, for the shell, the desktop app around it (`part: "app"`) or a
// plugin's view (`plugin` and `workspace`). An activity belongs to the connection that began it
// and ends when that connection closes.

import type { BackgroundBeginParams } from "@bindings/BackgroundBeginParams";
import type { BackgroundBeginResult } from "@bindings/BackgroundBeginResult";
import type { BackgroundEndParams } from "@bindings/BackgroundEndParams";
import type { BackgroundUpdateParams } from "@bindings/BackgroundUpdateParams";

/** The topic's name: instance-wide, every workspace's activities and those of none. */
export const BACKGROUND_TOPIC = "background";

/** The activities' methods, merged into `Methods`. */
export interface BackgroundMethods {
  /** Begins one; answers its id. `-32602` without a label, `-32002` past the source's cap (32 for Papote, 8 for a plugin, per workspace) or 256 in all. */
  "background.begin": { params: BackgroundBeginParams; result: BackgroundBeginResult };
  /** Changes one this connection began (`null` clears the detail, the estimate or the progress); `-32001` for another's or one that ended. Answers `{}`. */
  "background.update": { params: BackgroundUpdateParams; result: unknown };
  /** Ends one; ending one that ended already is no error. Answers `{}`. */
  "background.end": { params: BackgroundEndParams; result: unknown };
}
