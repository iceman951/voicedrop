// Builds the Windows installers for a release: `bun run release`.
// Rust puts the paths of source files into the program, and those contain the user name of whoever
// builds it. This build replaces them, checks that none is left, and writes SHA256SUMS.txt.

import { createHash } from "node:crypto";
import { mkdirSync, copyFileSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dir, "..");
const target = join(root, "src-tauri/target/release");
const { version } = JSON.parse(readFileSync(join(root, "src-tauri/tauri.conf.json"), "utf8"));

function run(command: string[], env: Record<string, string> = {}) {
  const { success } = Bun.spawnSync(command, {
    cwd: root,
    env: { ...process.env, ...env },
    stdout: "inherit",
    stderr: "inherit",
  });
  if (!success) throw new Error(`${command.join(" ")} failed`);
}

run(["bun", "run", "notices"]);

// Later entries win.
const flags = [
  `--remap-path-prefix=${homedir()}=/home`,
  `--remap-path-prefix=${root}=/voicedrop`,
];
run(["bun", "run", "tauri", "build"], { CARGO_ENCODED_RUSTFLAGS: flags.join("\x1f") });

const exe = readFileSync(join(target, "voicedrop.exe"));
for (const path of [homedir(), homedir().replaceAll("\\", "/")]) {
  if (exe.includes(path) || exe.includes(Buffer.from(path, "utf16le"))) {
    throw new Error(`voicedrop.exe still contains ${path}`);
  }
}

const out = join(root, "src-tauri/target/publish");
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
const sums = [
  ["nsis", `VoiceDrop_${version}_x64-setup.exe`],
  ["msi", `VoiceDrop_${version}_x64_en-US.msi`],
].map(([kind, name]) => {
  copyFileSync(join(target, "bundle", kind, name), join(out, name));
  return `${createHash("sha256").update(readFileSync(join(out, name))).digest("hex")}  ${name}\n`;
});
writeFileSync(join(out, "SHA256SUMS.txt"), sums.join(""));
console.log(`\nReady in ${out}\n${sums.join("")}`);
