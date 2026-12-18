# Safe mode

Safe mode starts Papote with no plugin's interface changes. It exists for the case where a plugin that changes Papote's own window (a power plugin) breaks it, so the person can no longer reach the screen that removes or fixes it. Part of [[Features]].

## What the person can do

- **Ways in:** start the app with `--safe-mode`, set the environment variable `PAPOTE_SAFE_MODE=1`, hold Shift as the desktop app starts (Windows only), press Shift while the boot screen shows, or add `?safe-mode` to the address in a browser.
- A banner under the top bar says: "Safe mode: plugins' interface changes are off. Remove or fix a plugin in Settings › Plugins, then restart Papote."

## What to expect

- Off: every plugin's interface changes and every view that runs in the page itself. Conversations, settings and everything else work as usual, as do plugin views that run apart from the page.
- Once on, safe mode stays on until Papote is started again. Restart Papote normally after removing or fixing the plugin.
