// The names tool calls are read by in the open conversation (state/format.ts toolWords): its
// workspace's plugins by their display name, a linked MCP server by its name. ConversationView
// provides them, so each step, running row and tool group reads them without a prop threaded through
// every message. Outside a conversation (a test, a preview) no name is known: the id's rule applies.

import type { McpLinksSnapshot } from "@bindings/McpLinksSnapshot";
import { createContext, useContext, type JSX } from "solid-js";
import { useTopic } from "../../state/client";
import { toolWords } from "../../state/format";
import { nameIn } from "../../state/pluginAdmin";
import { usePlugins } from "../../state/plugins";

const ToolNamesContext = createContext<(owner: string) => string | undefined>(() => undefined);

/** Gives the calls drawn under it the names of `workspace`'s plugins and of the linked MCP servers. */
export function ToolNamesProvider(props: { workspace: string | null; children: JSX.Element }) {
  const plugins = usePlugins(() => props.workspace);
  const links = useTopic<McpLinksSnapshot>(() => "mcpLinks");
  const nameOf = (owner: string): string | undefined => {
    const plugin = nameIn(plugins().data, owner);
    if (plugin !== owner) return plugin;
    return links().data?.links.find((l) => l.id === owner)?.name;
  };
  return <ToolNamesContext.Provider value={nameOf}>{props.children}</ToolNamesContext.Provider>;
}

/** A tool call's name in words, its owner by the name the conversation's workspace knows it by. */
export function useToolWords(): (tool: string) => string {
  const nameOf = useContext(ToolNamesContext);
  return (tool) => toolWords(tool, nameOf);
}
