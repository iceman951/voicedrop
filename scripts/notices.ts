// Writes THIRD_PARTY_NOTICES.txt: the licenses of everything that ships inside the Windows app.
// Run `bun run notices` after changing dependencies. ONNX Runtime brings its own notices, which
// src-tauri/build.rs puts next to the DLL.

import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

interface Package {
  name: string;
  version: string;
  license: string;
  url: string;
  dir: string;
}

const root = join(import.meta.dir, "..");

function rustPackages(): Package[] {
  const run = Bun.spawnSync(
    [
      "cargo",
      "metadata",
      "--format-version=1",
      "--locked",
      "--filter-platform=x86_64-pc-windows-msvc",
      "--manifest-path",
      join(root, "src-tauri/Cargo.toml"),
    ],
    { stderr: "inherit" },
  );
  if (!run.success) throw new Error("cargo metadata failed");
  const metadata = JSON.parse(run.stdout.toString());

  // Follow normal dependencies only: build and test tools are not part of the app.
  const nodes = new Map<string, any>(metadata.resolve.nodes.map((n: any) => [n.id, n]));
  const shipped = new Set<string>();
  const queue: string[] = [metadata.resolve.root];
  while (queue.length > 0) {
    const id = queue.pop()!;
    if (shipped.has(id)) continue;
    shipped.add(id);
    for (const dep of nodes.get(id).deps) {
      if (dep.dep_kinds.some((k: any) => k.kind === null)) queue.push(dep.pkg);
    }
  }
  return metadata.packages
    .filter((p: any) => shipped.has(p.id) && p.id !== metadata.resolve.root)
    .map((p: any) => ({
      name: p.name,
      version: p.version,
      license: p.license ?? "see license text",
      url: p.repository ?? p.homepage ?? `https://crates.io/crates/${p.name}`,
      dir: join(p.manifest_path, ".."),
    }));
}

function npmPackages(): Package[] {
  // What Vite puts into the bundle: the runtime dependencies, and Tailwind's base styles.
  const queue = [...Object.keys(readJson(join(root, "package.json")).dependencies), "tailwindcss"];
  const found = new Map<string, Package>();
  while (queue.length > 0) {
    const name = queue.pop()!;
    const dir = join(root, "node_modules", name);
    if (found.has(name) || !existsSync(dir)) continue;
    const manifest = readJson(join(dir, "package.json"));
    const repository = manifest.repository?.url ?? manifest.repository ?? "";
    found.set(name, {
      name,
      version: manifest.version,
      license: manifest.license ?? "see license text",
      url: String(repository).replace(/^git\+/, "") || `https://www.npmjs.com/package/${name}`,
      dir,
    });
    queue.push(...Object.keys(manifest.dependencies ?? {}));
  }
  return [...found.values()];
}

function readJson(path: string): any {
  return JSON.parse(readFileSync(path, "utf8"));
}

function licenseTexts(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true })
    .filter((f) => f.isFile() && /^(licen[sc]e|copying|notice|copyright|unlicense)/i.test(f.name))
    .map((f) => readFileSync(join(dir, f.name), "utf8").replace(/\r\n/g, "\n").trim())
    .filter((text) => text !== "");
}

const packages = [...rustPackages(), ...npmPackages()].sort(
  (a, b) => a.name.localeCompare(b.name, "en") || a.version.localeCompare(b.version, "en"),
);

// Many packages share the same text, so print each one once.
const usersOfText = new Map<string, string[]>();
const withoutText: string[] = [];
for (const p of packages) {
  const texts = licenseTexts(p.dir);
  if (texts.length === 0) withoutText.push(p.name);
  for (const text of texts) {
    usersOfText.set(text, [...(usersOfText.get(text) ?? []), `${p.name} ${p.version}`]);
  }
}

const line = "=".repeat(80);
const parts = [
  "VoiceDrop includes the third-party software listed here. VoiceDrop itself is under the MIT",
  "License. ONNX Runtime has its own files: onnxruntime-LICENSE.txt and",
  "onnxruntime-ThirdPartyNotices.txt.",
  "",
  "The code that runs the Paxa PoopeyASR model follows Paxa's reference implementation",
  "(https://github.com/paxalabs/paxa-poopeyasr), and the code that runs VISAI OpenSpeech follows",
  "VISAI's (https://github.com/visai-ai/visai-openspeech-inference-server). Both are under the",
  "Apache License 2.0, which is printed below.",
  "",
  "Speech models are not part of VoiceDrop. The app shows the license of each one before download.",
  "",
  line,
  "Packages",
  line,
  "",
  ...packages.map((p) => `${p.name} ${p.version}\n    ${p.license}\n    ${p.url}`),
];
if (withoutText.length > 0) {
  parts.push(
    "",
    "These packages name their license but come without its text. The standard texts are below:",
    withoutText.join(", "),
  );
}
for (const [text, users] of usersOfText) {
  parts.push("", line, `Used by: ${users.join(", ")}`, line, "", text);
}

writeFileSync(join(root, "THIRD_PARTY_NOTICES.txt"), parts.join("\n") + "\n");
console.log(
  `${packages.length} packages, ${usersOfText.size} license texts, ${withoutText.length} without one`,
);
