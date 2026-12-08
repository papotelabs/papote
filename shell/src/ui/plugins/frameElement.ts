// Makes the element of a checked frame (plugins/frameOrigin.ts): the iframe, its sandbox and
// `allow` set before its address so it never loads without them, or the refusal line in its place.
// Shared by `ui-frame` (RemoteFrame.tsx) and a page view's `ctx.frame`.

import type { FramePlan } from "../../plugins/frameOrigin";
import { VIEW_FAILED_COMPACT } from "./viewLook";

/** The frame's box: a block that fills its slot's width, its height given in rem or filling the box. */
const FRAME = "ui-frame block inline-full border-0 rounded-sm";

/** Whether this browser takes `credentialless` (Chromium: the frame gets no cookies of its own). */
function takesCredentialless(doc: Document): boolean {
  const view = doc.defaultView;
  return view !== null && "credentialless" in view.HTMLIFrameElement.prototype;
}

/** The iframe for `plan`, or, when it was refused, a line saying why (`role="alert"`). */
export function frameElement(plan: FramePlan, doc: Document = document): HTMLElement {
  if (!plan.ok) {
    const line = doc.createElement("p");
    line.className = VIEW_FAILED_COMPACT;
    line.setAttribute("role", "alert");
    line.dataset.frameRefused = "";
    line.textContent = `This frame was not shown. ${plan.message}`;
    return line;
  }
  const frame = doc.createElement("iframe");
  frame.className = FRAME;
  frame.title = plan.title;
  if (plan.sandbox !== null) frame.setAttribute("sandbox", plan.sandbox);
  if (plan.allow !== "") frame.setAttribute("allow", plan.allow);
  frame.setAttribute("referrerpolicy", "no-referrer");
  frame.setAttribute("loading", "lazy");
  if (takesCredentialless(doc)) frame.setAttribute("credentialless", "");
  frame.style.blockSize = plan.height === null ? "100%" : `${String(plan.height)}rem`;
  frame.dataset.frameOrigin = plan.origin;
  // Last: the frame loads only once everything that bounds it is set.
  frame.src = plan.src;
  return frame;
}
