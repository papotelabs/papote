// A streaming ustar writer for `upload`: the files to send go to the server as one tar stream
// over ssh, so no tar program is needed here (Git Bash's GNU tar reads `C:` as a remote host,
// Windows' bsdtar is not always first on PATH). Regular files only; the server's tar makes the
// folders. Owner root/0, mode 0644, the file's own mtime.

import fs from "node:fs";
import { once } from "node:events";

const BLOCK = 512;

/** @param {Buffer} b @param {number} at @param {number} len @param {number} value */
function octal(b, at, len, value) {
  const text = value.toString(8).padStart(len - 1, "0");
  if (text.length > len - 1) throw new Error(`tar: ${value} does not fit ${len - 1} octal digits`);
  b.write(`${text}\0`, at, len, "ascii");
}

/**
 * The 512-byte ustar header of a regular file. A `/`-separated `name` longer than 100 bytes is
 * split at a `/` into prefix (155) and name (100); one that cannot be is refused.
 * @param {string} name @param {number} size @param {number} mtimeSeconds
 */
export function header(name, size, mtimeSeconds) {
  if (!/^[A-Za-z0-9._+-][A-Za-z0-9._+/-]*$/.test(name) || name.split("/").includes("..")) {
    throw new Error(`tar: refusing the name ${JSON.stringify(name)}`);
  }
  let prefix = "";
  let rest = name;
  if (Buffer.byteLength(name) > 100) {
    const cut = name.lastIndexOf("/", 155);
    if (cut <= 0 || name.length - cut - 1 > 100) throw new Error(`tar: ${name} is too long for ustar`);
    prefix = name.slice(0, cut);
    rest = name.slice(cut + 1);
  }
  const b = Buffer.alloc(BLOCK);
  b.write(rest, 0, 100, "utf8");
  octal(b, 100, 8, 0o644);
  octal(b, 108, 8, 0);
  octal(b, 116, 8, 0);
  octal(b, 124, 12, size);
  octal(b, 136, 12, Math.floor(mtimeSeconds));
  b.fill(" ", 148, 156);
  b.write("0", 156, 1, "ascii");
  b.write("ustar\0", 257, 6, "ascii");
  b.write("00", 263, 2, "ascii");
  b.write(prefix, 345, 155, "utf8");
  let sum = 0;
  for (const byte of b) sum += byte;
  b.write(`${sum.toString(8).padStart(6, "0")}\0 `, 148, 8, "ascii");
  return b;
}

/** Writes `chunk` to `out`, waiting when it asks to. @param {NodeJS.WritableStream} out @param {Buffer} chunk */
async function put(out, chunk) {
  if (!out.write(chunk)) await once(out, "drain");
}

/**
 * Streams a tar of `files` (`name` in the archive, `path` on disk) into `out`, then ends it.
 * A file that changes size while being read is refused.
 * @param {{ name: string, path: string }[]} files @param {NodeJS.WritableStream} out
 */
export async function writeTar(files, out) {
  for (const f of files) {
    const st = fs.statSync(f.path);
    await put(out, header(f.name, st.size, st.mtimeMs / 1000));
    let sent = 0;
    for await (const chunk of fs.createReadStream(f.path)) {
      sent += chunk.length;
      await put(out, chunk);
    }
    if (sent !== st.size) throw new Error(`tar: ${f.path} changed while being sent`);
    const pad = (BLOCK - (st.size % BLOCK)) % BLOCK;
    if (pad > 0) await put(out, Buffer.alloc(pad));
  }
  await put(out, Buffer.alloc(BLOCK * 2));
  out.end();
}
