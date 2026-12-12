// A component's hold on a topic: subscribed while it lives, following the name as it changes.

import { createEffect, createSignal, onCleanup, untrack, type Accessor } from "solid-js";
import type { TopicState, Topics } from "../api/topics";

const EMPTY: TopicState<never> = { status: "loading", error: null, errorCode: null, data: undefined };

/**
 * Subscribes to the topic `name()` names while the calling component lives; `null` subscribes to
 * nothing. Only `name` is tracked: acquiring reads the connection's state, and a reconnect must
 * not drop the subscription (and the data shown) to take a new one.
 */
export function useTopicOf<T>(topics: Topics, name: Accessor<string | null>): Accessor<TopicState<T>> {
  const [state, setState] = createSignal<TopicState<T>>(EMPTY);
  createEffect(() => {
    const topic = name();
    if (topic === null) {
      setState(() => EMPTY);
      return;
    }
    const handle = untrack(() => topics.acquire<T>(topic));
    setState(() => handle.state);
    onCleanup(() => {
      handle.release();
    });
  });
  return state;
}
