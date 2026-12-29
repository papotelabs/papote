import assert from "node:assert/strict";
import { test } from "node:test";
import { childEnv, cmdExe, envValue, findProgram, pathFolders } from "./childEnv.mjs";
import { missingNotes, resolveCommand, run, stepEnv } from "./exec.mjs";

/** An `exists` that knows `paths`, whatever their case (as Windows' file system). */
const among = (...paths) => {
  const known = new Set(paths.map((p) => p.toLowerCase()));
  return (p) => known.has(p.toLowerCase());
};
const everywhere = () => true;

const narrow = {
  Path: "C:\\Program Files\\nodejs",
  SystemRoot: "C:\\WINDOWS",
  SystemDrive: "C:",
  APPDATA: "C:\\Users\\me\\AppData\\Roaming",
  LOCALAPPDATA: "C:\\Users\\me\\AppData\\Local",
  USERPROFILE: "C:\\Users\\me",
};
const node = "C:\\Program Files\\nodejs\\node.exe";

test("win32: a narrow PATH gains the folders of npm, pnpm, System32, Git and cargo", () => {
  const { env, added } = childEnv({ env: narrow, platform: "win32", execPath: node, exists: everywhere });
  assert.deepEqual(added, [
    "C:\\Users\\me\\AppData\\Roaming\\npm",
    "C:\\Users\\me\\AppData\\Local\\pnpm",
    "C:\\WINDOWS\\System32",
    "C:\\Program Files\\Git\\cmd",
    "C:\\Users\\me\\AppData\\Local\\Programs\\Git\\cmd",
    "C:\\Users\\me\\.cargo\\bin",
  ]);
  assert.equal(env.Path, ["C:\\Program Files\\nodejs", ...added].join(";"));
  assert.equal(env.PATH, undefined, "the key PATH is held under is kept, not doubled");
  assert.equal(env.PATHEXT, ".COM;.EXE;.BAT;.CMD");
  assert.equal(env.ComSpec, "C:\\WINDOWS\\System32\\cmd.exe");
  assert.equal(narrow.Path, "C:\\Program Files\\nodejs", "the environment given is not changed");
});

test("win32: node's folder and PNPM_HOME are added, only folders that exist", () => {
  const env = { PATH: "D:\\tools", PNPM_HOME: "D:\\pnpm-home", SystemRoot: "C:\\WINDOWS", USERPROFILE: "C:\\Users\\me" };
  const exists = among("C:\\Program Files\\nodejs", "D:\\pnpm-home", "C:\\WINDOWS\\System32");
  const r = childEnv({ env, platform: "win32", execPath: node, exists });
  assert.deepEqual(r.added, ["C:\\Program Files\\nodejs", "D:\\pnpm-home", "C:\\WINDOWS\\System32"]);
  assert.equal(r.env.PATH, "D:\\tools;C:\\Program Files\\nodejs;D:\\pnpm-home;C:\\WINDOWS\\System32");
  assert.equal(r.env.ComSpec, undefined, "no cmd.exe there: ComSpec stays unset");
});

test("win32: a folder PATH already holds is not added again, whatever its case, slashes or quotes", () => {
  const env = {
    ...narrow,
    Path: 'c:\\program files\\NODEJS\\;"C:\\Users\\me\\AppData\\Roaming\\npm";C:/Windows/system32;C:\\Users\\me\\.cargo\\bin;;D:\\mine',
  };
  const r = childEnv({ env, platform: "win32", execPath: node, exists: among("C:\\Users\\me\\AppData\\Local\\pnpm", "C:\\WINDOWS\\System32") });
  assert.deepEqual(r.added, ["C:\\Users\\me\\AppData\\Local\\pnpm"]);
  assert.equal(r.env.Path, `${env.Path};C:\\Users\\me\\AppData\\Local\\pnpm`, "what PATH holds is kept as it is");
});

test("win32: nothing to add leaves PATH untouched; HOME stands in for USERPROFILE", () => {
  const full = { PATH: "C:\\a", HOME: "C:\\Users\\me" };
  assert.equal(childEnv({ env: full, platform: "win32", execPath: "", exists: () => false }).env.PATH, "C:\\a");
  const r = childEnv({ env: { HOME: "C:\\Users\\me" }, platform: "win32", execPath: "node.exe", exists: everywhere });
  assert.deepEqual(r.added, ["C:\\Users\\me\\.cargo\\bin"]);
  assert.equal(r.env.PATH, "C:\\Users\\me\\.cargo\\bin", "an unset PATH starts no empty entry");
});

test("win32: PATHEXT gains what it lacks only when .CMD is missing; a set ComSpec is kept", () => {
  const build = (/** @type {Record<string, string>} */ env) => childEnv({ env: { ...narrow, ...env }, platform: "win32", execPath: node, exists: everywhere }).env;
  assert.equal(build({ PATHEXT: ".EXE;.PY" }).PATHEXT, ".EXE;.PY;.COM;.BAT;.CMD");
  assert.equal(build({ PATHEXT: ".exe;.cmd;.PY" }).PATHEXT, ".exe;.cmd;.PY");
  assert.equal(build({ PATHEXT: "" }).PATHEXT, ".COM;.EXE;.BAT;.CMD");
  const own = build({ COMSPEC: "D:\\shell\\cmd.exe", Pathext: ".EXE" });
  assert.equal(own.COMSPEC, "D:\\shell\\cmd.exe");
  assert.equal(own.ComSpec, undefined);
  assert.equal(own.Pathext, ".EXE;.COM;.BAT;.CMD");
  assert.equal(own.PATHEXT, undefined);
});

test("linux: only node's folder and ~/.cargo/bin are added, case kept, no Windows variable", () => {
  const env = { PATH: "/usr/bin:/bin", HOME: "/home/me", APPDATA: "/x", PNPM_HOME: "/home/me/.pnpm", SystemRoot: "/win" };
  const r = childEnv({ env, platform: "linux", execPath: "/opt/node/bin/node", exists: everywhere });
  assert.deepEqual(r.added, ["/opt/node/bin", "/home/me/.cargo/bin"]);
  assert.deepEqual(r.env, { ...env, PATH: "/usr/bin:/bin:/opt/node/bin:/home/me/.cargo/bin" });
  const held = childEnv({ env: { PATH: "/opt/node/bin/:/Home/me/.cargo/bin", HOME: "/home/me" }, platform: "linux", execPath: "/opt/node/bin/node", exists: everywhere });
  assert.deepEqual(held.added, ["/home/me/.cargo/bin"], "a trailing slash is the same folder, another case is not");
  assert.deepEqual(childEnv({ env: { PATH: "/usr/bin" }, platform: "linux", execPath: "/opt/node/bin/node", exists: () => false }).env, { PATH: "/usr/bin" });
});

test("envValue and pathFolders: Windows' names ignore case, Unix's do not", () => {
  assert.equal(envValue({ Path: "a" }, "PATH", "win32"), "a");
  assert.equal(envValue({ Path: "a" }, "PATH", "linux"), undefined);
  assert.equal(envValue({ PATH: "" }, "PATH", "linux"), undefined);
  assert.deepEqual(pathFolders({ Path: 'C:\\a;;"C:\\b c"; ' }, "win32"), ["C:\\a", "C:\\b c"]);
  assert.deepEqual(pathFolders({ PATH: "/a::/b" }, "linux"), ["/a", "/b"]);
  assert.deepEqual(pathFolders({}, "linux"), []);
});

test("cmd.exe: ComSpec, else SystemRoot's System32, else windir's, else the bare name", () => {
  assert.equal(cmdExe({ ComSpec: "D:\\x\\cmd.exe", SystemRoot: "C:\\WINDOWS" }), "D:\\x\\cmd.exe");
  assert.equal(cmdExe({ COMSPEC: "D:\\x\\cmd.exe" }), "D:\\x\\cmd.exe");
  assert.equal(cmdExe({ ComSpec: "", SystemRoot: "C:\\WINDOWS" }), "C:\\WINDOWS\\System32\\cmd.exe");
  assert.equal(cmdExe({ windir: "C:\\Windows" }), "C:\\Windows\\System32\\cmd.exe");
  assert.equal(cmdExe({}), "cmd.exe");
});

test("resolveCommand: a shim starts through cmd.exe's full path, its arguments still checked", () => {
  const args = ["/d", "/s", "/c", "pnpm", "run", "lint"];
  assert.deepEqual(resolveCommand("pnpm", ["run", "lint"], "win32", { ComSpec: "D:\\x\\cmd.exe" }), { file: "D:\\x\\cmd.exe", args });
  assert.deepEqual(resolveCommand("pnpm", ["run", "lint"], "win32", { SystemRoot: "C:\\WINDOWS" }), { file: "C:\\WINDOWS\\System32\\cmd.exe", args });
  assert.deepEqual(resolveCommand("pnpm", ["run", "lint"], "win32", {}), { file: "cmd.exe", args });
  assert.deepEqual(resolveCommand("cargo", ["fmt"], "win32", { ComSpec: "D:\\x\\cmd.exe" }), { file: "cargo", args: ["fmt"] });
  assert.deepEqual(resolveCommand("pnpm", ["lint"], "linux", { ComSpec: "D:\\x\\cmd.exe" }), { file: "pnpm", args: ["lint"] });
  assert.throws(() => resolveCommand("pnpm", ["a&b"], "win32", { ComSpec: "D:\\x\\cmd.exe" }), /refusing/);
});

test("findProgram: each folder in PATH's order, with PATHEXT's extensions on Windows", () => {
  const env = { Path: "C:\\a;C:\\b", PATHEXT: ".EXE;.CMD" };
  assert.equal(findProgram("pnpm", env, "win32", among("C:\\b\\pnpm.cmd")), "C:\\b\\pnpm.CMD");
  assert.equal(findProgram("pnpm", env, "win32", among("C:\\a\\pnpm.cmd", "C:\\b\\pnpm.exe")), "C:\\a\\pnpm.CMD");
  assert.equal(findProgram("pnpm", { Path: "C:\\a" }, "win32", among("C:\\a\\pnpm.bat")), "C:\\a\\pnpm.BAT");
  assert.equal(findProgram("pnpm", env, "win32", among("C:\\a\\pnpm")), null, "the extensionless sh script is not a program");
  assert.equal(findProgram("pnpm", { PATH: "/a:/b" }, "linux", among("/b/pnpm")), "/b/pnpm");
  assert.equal(findProgram("pnpm", {}, "linux", everywhere), null);
});

test("a program that is not found is missing, with the folders searched", () => {
  const r = run("prepush-no-such-program", [], { cwd: process.cwd(), capture: true });
  assert.equal(r.missing, true);
  assert.equal(r.program, "prepush-no-such-program");
  assert.deepEqual(r.searched, pathFolders(stepEnv(), process.platform));
  assert.ok(r.searched.length > 0);
  assert.deepEqual(missingNotes({ program: "pnpm", searched: ["C:\\a", "C:\\b"] }), ["pnpm was not found on PATH", "folders searched: C:\\a; C:\\b"]);
  assert.deepEqual(missingNotes({ program: "pnpm", searched: [] }), ["pnpm was not found on PATH", "folders searched: none (PATH is empty)"]);
});

test("the children's environment finds node itself, and is built once", () => {
  assert.equal(stepEnv(), stepEnv());
  const r = run("node", ["-e", "process.stdout.write(String(1 + 1))"], { cwd: process.cwd(), capture: true });
  assert.deepEqual({ code: r.code, stdout: r.stdout, missing: r.missing }, { code: 0, stdout: "2", missing: false });
});
