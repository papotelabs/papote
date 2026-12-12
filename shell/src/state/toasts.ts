// The shell's toasts: the bell's (state/notifications.ts pushes them, a plugin's `notice` among
// them, carried by its stored `notification` of kind `notice`) and plugin views' own. Views read
// `toasts.list` and call `toasts.dismiss`; none of them sees the socket.

import { createToastList } from "./toastList";

export const toasts = createToastList();
