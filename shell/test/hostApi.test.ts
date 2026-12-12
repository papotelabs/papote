// @vitest-environment jsdom
// The `papote` host API (plugins/hostApi.ts, wiki: Plugin sandbox › Hooks): only the namespaces the
// plugin declared, writers only with "write", every subscription, token and command ended with the
// plugin, and a plugin callback that throws logged with its name, never thrown into the shell.

import type { PapoteCommandInfo, PapoteHost } from "@papote/plugin/page";
import { createRoot, createSignal } from "solid-js";
import { afterEach, describe, expect, it } from "vitest";
import { makeHost, type HostDeps } from "../src/plugins/hostApi";
import { addHostCommand, hostCommands, removeHostCommands } from "../src/state/hostCommands";
import { watchValue } from "../src/state/pluginHosts";

const flush = async () => { for (let i = 0; i < 3; i++) await new Promise((r) => setTimeout(r, 0)); };

function fakeDeps() {
  const [address, setAddress] = createSignal("/w/dev");
  const [mode, setMode] = createSignal<"light" | "dark">("light");
  const went: string[] = [];
  const tokens = new Map<string, Record<string, string> | null>();
  const commands: { plugin: string; id: string; run: () => void }[] = [];
  const errors: string[] = [];
  const deps: HostDeps = {
    navigation: { current: address, go: (to) => { went.push(to); setAddress(to); } },
    workspaces: { list: () => [{ slug: "dev", name: "Dev" }], current: () => "dev", open: () => undefined },
    tabs: { list: () => [{ id: "board", title: "Board", plugin: "board" }], current: () => "board", open: () => undefined },
    conversations: { list: () => [], current: () => null, open: () => undefined, start: () => undefined },
    theme: { mode, tokens: () => ({ text: "#000" }), setTokens: (plugin, t) => { tokens.set(plugin, t); } },
    commands: {
      list: (): PapoteCommandInfo[] => [],
      add: (plugin, _name, c) => { commands.push({ plugin, id: c.id, run: c.run }); },
      remove: () => undefined,
      removeAll: (plugin) => { for (let i = commands.length - 1; i >= 0; i--) if (commands[i]?.plugin === plugin) commands.splice(i, 1); },
    },
    watch: watchValue,
    error: (message) => { errors.push(message); },
  };
  return { deps, setAddress, setMode, went, tokens, commands, errors };
}

const skin = { id: "skin", name: "Skin" };

describe("makeHost", () => {
  it("has only the namespaces the plugin declared", () => {
    const { deps } = fakeDeps();
    const { host } = makeHost(skin, { navigation: "read", theme: "write" }, deps);
    expect(Object.keys(host).sort()).toEqual(["navigation", "theme"]);
    expect(host.tabs).toBeUndefined();
    expect(host.conversations).toBeUndefined();
    expect(host.commands).toBeUndefined();
    expect(host.navigation?.current()).toBe("/w/dev");
  });

  it("has no writer for a read-only hook, and checks what a writer is given", () => {
    const { deps, went } = fakeDeps();
    const read = makeHost(skin, { navigation: "read", tabs: "read", workspaces: "read", conversations: "read", theme: "read", commands: "read" }, deps).host;
    expect(read.navigation?.go).toBeUndefined();
    expect(read.tabs?.open).toBeUndefined();
    expect(read.workspaces?.open).toBeUndefined();
    expect(read.conversations?.open).toBeUndefined();
    expect(read.conversations?.start).toBeUndefined();
    expect(read.theme?.setTokens).toBeUndefined();
    expect(read.commands?.add).toBeUndefined();
    const write = makeHost(skin, { navigation: "write", tabs: "write" }, deps).host;
    write.navigation?.go?.("/w/dev/board");
    expect(went).toEqual(["/w/dev/board"]);
    expect(() => write.navigation?.go?.("https://evil.example/")).toThrow(TypeError);
    expect(() => write.navigation?.go?.("//evil.example/")).toThrow(TypeError);
    expect(() => write.tabs?.open?.("nope")).toThrow(TypeError);
  });

  it("ends every subscription, its tokens and its commands with the plugin", async () => {
    const { deps, setAddress, setMode, tokens, commands } = fakeDeps();
    const made = makeHost(skin, { navigation: "read", theme: "write", commands: "write" }, deps);
    const seen: string[] = [];
    const modes: string[] = [];
    const host: PapoteHost = made.host;
    host.navigation?.onChange((a) => { seen.push(a); });
    host.theme?.onChange((t) => { modes.push(t.mode); });
    host.theme?.setTokens?.({ accent: "#c33" });
    host.commands?.add?.({ id: "hello", title: "Hello", run: () => undefined });
    expect(tokens.get("skin")).toEqual({ "--accent": "#c33" });
    expect(commands.map((c) => c.id)).toEqual(["hello"]);
    setAddress("/w/dev/board");
    setMode("dark");
    await flush();
    expect(seen).toEqual(["/w/dev/board"]);
    expect(modes).toEqual(["dark"]);
    made.dispose();
    setAddress("/w/dev/other");
    setMode("light");
    await flush();
    expect(seen).toEqual(["/w/dev/board"]);
    expect(modes).toEqual(["dark"]);
    expect(tokens.get("skin")).toBeNull();
    expect(commands).toEqual([]);
    // Ended: reads answer nothing, writers do nothing.
    expect(host.navigation?.current()).toBe("");
    host.commands?.add?.({ id: "again", title: "Again", run: () => undefined });
    expect(commands).toEqual([]);
  });

  it("stops one subscription when asked", async () => {
    const { deps, setAddress } = fakeDeps();
    const { host } = makeHost(skin, { navigation: "read" }, deps);
    const seen: string[] = [];
    const stop = host.navigation?.onChange((a) => { seen.push(a); });
    setAddress("/a");
    await flush();
    stop?.();
    setAddress("/b");
    await flush();
    expect(seen).toEqual(["/a"]);
  });

  it("logs a callback that throws or rejects with the plugin's name, and goes on", async () => {
    const { deps, setAddress, errors, commands } = fakeDeps();
    const { host } = makeHost(skin, { navigation: "read", commands: "write" }, deps);
    host.navigation?.onChange(() => { throw new Error("boom"); });
    host.commands?.add?.({ id: "bad", title: "Bad", run: () => Promise.reject(new Error("late")) });
    setAddress("/a");
    await flush();
    commands[0]?.run();
    await flush();
    expect(errors).toEqual(["Papote: Skin's interface code failed: boom", "Papote: Skin's interface code failed: late"]);
  });
});

describe("commands added from page code", () => {
  afterEach(() => { removeHostCommands("skin"); });

  it("refuse a key Papote keeps, or one that is no key, as a manifest's would be", () => {
    expect(() => { addHostCommand("skin", "Skin", { id: "a", title: "A", keys: ["Mod+K"], run: () => undefined }); }).toThrow(/kept by Papote/);
    expect(() => { addHostCommand("skin", "Skin", { id: "a", title: "A", keys: ["Esc"], run: () => undefined }); }).toThrow(/kept by Papote/);
    expect(() => { addHostCommand("skin", "Skin", { id: "a", title: "A", keys: ["Mod+Hyper+Q"], run: () => undefined }); }).toThrow(/not a key/);
    expect(hostCommands()).toEqual([]);
  });

  it("are listed signed with the plugin's name, replaced by id, and removed with it", () => {
    createRoot((dispose) => {
      addHostCommand("skin", "Skin", { id: "a", title: "A", keys: ["Mod+Shift+B"], run: () => undefined });
      addHostCommand("skin", "Skin", { id: "a", title: "A again", keys: [], run: () => undefined });
      expect(hostCommands().map((c) => [c.def.ownerName, c.def.id, c.def.title, c.def.palette])).toEqual([["Skin", "a", "A again", true]]);
      removeHostCommands("skin");
      expect(hostCommands()).toEqual([]);
      dispose();
    });
  });
});
