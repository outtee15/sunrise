// Packs the Windows installer: the launcher with the loader and plugins after
// its image, in the format crates/inject/src/payload.rs reads.
//
//   node web/tools/pack-windows.ts <launcher.exe> <loader.dll> <plugins dir> <out.exe>
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { brotliCompressSync, constants } from "node:zlib";

const [launcher, loader, plugins, out] = process.argv.slice(2);
if (!out) throw new Error("usage: pack-windows.ts <launcher.exe> <loader.dll> <plugins dir> <out.exe>");

// Kept out of the catalog too: a template and the harness's probe.
const UNLISTED = ["example.wasm", "canary.wasm"];

const dll = readFileSync(loader);
const version = /sunrise-version:([0-9A-Za-z.-]+);/.exec(dll.toString("latin1"))?.[1];
if (!version) throw new Error(`${loader} carries no sunrise-version marker`);

const work = mkdtempSync(join(tmpdir(), "sunrise-pack-"));
try {
   mkdirSync(join(work, "files", "plugins"), { recursive: true });
   writeFileSync(join(work, "files", "sunrise.dll"), dll);
   writeFileSync(join(work, "files", "version.txt"), version);
   const names = readdirSync(plugins).filter((name) => name.endsWith(".wasm") && !UNLISTED.includes(name));
   if (names.length === 0) throw new Error(`${plugins} holds no plugins`);
   for (const name of names) copyFileSync(join(plugins, name), join(work, "files", "plugins", name));
   // Windows' own tar: Git's reads the drive letter as a host name.
   const tar = process.platform === "win32" ? join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe") : "tar";
   execFileSync(tar, ["--format=ustar", "-cf", "payload.tar", "files"], { cwd: work });
   const packed = brotliCompressSync(readFileSync(join(work, "payload.tar")), {
      params: { [constants.BROTLI_PARAM_QUALITY]: 11, [constants.BROTLI_PARAM_LGWIN]: 24 },
   });
   const length = Buffer.alloc(8);
   length.writeBigUInt64LE(BigInt(packed.length));
   const exe = Buffer.concat([readFileSync(launcher), packed, length, Buffer.from("SUNRISE-PAYLOAD1")]);
   writeFileSync(out, exe);
   console.log(`${out}: Sunrise ${version}, ${names.length} plugins, ${(exe.length / 1e6).toFixed(1)} MB`);
} finally {
   rmSync(work, { recursive: true, force: true });
}
