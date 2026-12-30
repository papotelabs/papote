// The bell store's requests answered by hand (bell.test.ts, bellDismiss.test.ts): each call waits
// until the test settles it.

import type { NotificationParams } from "@bindings/NotificationParams";
import type { NotificationsDismissedParams } from "@bindings/NotificationsDismissedParams";
import type { NotificationsDismissParams } from "@bindings/NotificationsDismissParams";
import type { NotificationsListParams } from "@bindings/NotificationsListParams";
import type { NotificationsListResult } from "@bindings/NotificationsListResult";
import type { NotificationsReadParams } from "@bindings/NotificationsReadParams";
import type { BellRequests, createBell } from "../src/state/bell";

export function entry(n: number, more: Partial<NotificationParams> = {}): NotificationParams {
  return { id: `n_${String(n).padStart(4, "0")}`, kind: "notify", title: `t${String(n)}`, at: n * 1000, read: false, workspace: "dev", ...more };
}

interface Pending<P, R> {
  params: P;
  resolve: (r: R) => void;
  reject: (e: unknown) => void;
}

export function fakeRequests() {
  const lists: Pending<NotificationsListParams, NotificationsListResult>[] = [];
  const marks: { ids: string[] | null; workspace: string | null; conversation?: string; resolve: (r: NotificationsReadParams) => void; reject: (e: unknown) => void }[] = [];
  const dismisses: Pending<NotificationsDismissParams, NotificationsDismissedParams>[] = [];
  const requests: BellRequests = {
    list: (params) => new Promise((resolve, reject) => { lists.push({ params, resolve, reject }); }),
    markRead: (ids) => new Promise((resolve, reject) => { marks.push({ ids, workspace: null, resolve, reject }); }),
    markAllRead: (scope) => new Promise((resolve, reject) => { marks.push({ ids: null, workspace: scope.workspace ?? null, conversation: scope.conversation, resolve, reject }); }),
    dismiss: (params) => new Promise((resolve, reject) => { dismisses.push({ params, resolve, reject }); }),
  };
  return { requests, lists, marks, dismisses };
}

export const ids = (bell: ReturnType<typeof createBell>) => bell.state.entries.map((e) => e.id);
