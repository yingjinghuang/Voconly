import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";

const root = process.cwd();
const output = path.join(root, "release-artifacts");
const mode = process.argv[2];
const manifest = fs.readFileSync(path.join(root, "src-tauri/Cargo.toml"), "utf8");
const packageSection = manifest.split(/^\[package\][ \t]*\r?$/m)[1]?.split(/^\[/m)[0];
const version = packageSection?.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
assert.match(version ?? "", /^\d+\.\d+\.\d+$/, "A three-part Cargo package version is required");

const builtInstaller = "Voconly_" + version + "_x64-setup.exe";
const commit = process.env.GITHUB_SHA ?? "";
const repository = process.env.GITHUB_REPOSITORY ?? "";
const ref = process.env.GITHUB_REF ?? "";
const runId = process.env.GITHUB_RUN_ID ?? "";
assert.match(commit, /^[a-f0-9]{40}$/, "GITHUB_SHA must be the exact source commit");
assert.match(repository, /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/, "GITHUB_REPOSITORY is required");
assert.match(runId, /^\d+$/, "GITHUB_RUN_ID is required");
assert.ok(ref.startsWith("refs/"), "GITHUB_REF is required");

const isReleaseBuild = ref.startsWith("refs/tags/") || process.env.CODEX_RELEASE_BUILD === "true" || process.env.RELEASE_FROM_BRANCH === "true";
const installer = isReleaseBuild
  ? builtInstaller
  : "Voconly_" + version + "-dev-" + commit.slice(0, 7) + "_x64-setup.exe";

if (ref.startsWith("refs/tags/")) {
  assert.equal(ref, "refs/tags/codex-v" + version, "Release tag must match the Cargo version");
}
if (isReleaseBuild) {
  assert.ok(
    fs.existsSync(path.join(root, "release/codex", "codex-v" + version + ".md")),
    "Version-specific release notes are required before publishing",
  );
}

function digest(file) {
  return createHash("sha256").update(fs.readFileSync(file)).digest("hex");
}

function verify() {
  const expectedFiles = ["BUILDINFO.json", "SHA256SUMS.txt", installer].sort();
  assert.deepEqual(fs.readdirSync(output).sort(), expectedFiles, "Unexpected or missing release files");
  const info = JSON.parse(fs.readFileSync(path.join(output, "BUILDINFO.json"), "utf8"));
  assert.equal(info.repository, repository, "Artifact came from a different repository");
  assert.equal(info.source_commit, commit, "Artifact does not match the source commit");
  assert.equal(info.source_ref, ref, "Artifact does not match the branch or release tag");
  assert.equal(info.workflow_run_id, runId, "Artifact came from a different workflow run");
  assert.equal(info.version, version, "Artifact does not match the Cargo version");
  assert.equal(info.installer, installer, "Unexpected installer filename");
  assert.equal(info.target, "windows-x86_64", "Only the Windows x64 build can be published");
  const file = path.join(output, installer);
  assert.ok(fs.statSync(file).size > 0, "Installer must not be empty");
  const actualHash = digest(file);
  assert.equal(info.installer_sha256, actualHash, "Installer checksum does not match BUILDINFO");
  assert.equal(
    fs.readFileSync(path.join(output, "SHA256SUMS.txt"), "utf8"),
    actualHash + "  " + installer + "\n",
    "SHA256SUMS.txt does not match the installer",
  );
  console.log(JSON.stringify({ version, installer, source_commit: commit, sha256: actualHash }));
}

if (mode === "metadata") {
  if (process.env.GITHUB_OUTPUT) {
    fs.appendFileSync(process.env.GITHUB_OUTPUT, "version=" + version + "\ninstaller=" + installer + "\n");
  }
  console.log(JSON.stringify({ version, installer, source_commit: commit }));
} else if (mode === "prepare") {
  const source = path.join(root, "src-tauri/target/release/bundle/nsis", builtInstaller);
  assert.ok(fs.statSync(source).size > 0, "The expected NSIS installer was not produced");
  fs.mkdirSync(output, { recursive: true });
  fs.copyFileSync(source, path.join(output, installer));
  const sha256 = digest(path.join(output, installer));
  fs.writeFileSync(path.join(output, "SHA256SUMS.txt"), sha256 + "  " + installer + "\n");
  fs.writeFileSync(
    path.join(output, "BUILDINFO.json"),
    JSON.stringify({
      product: "Voconly Codex for Windows",
      version,
      repository,
      source_commit: commit,
      source_ref: ref,
      workflow_run_id: runId,
      target: "windows-x86_64",
      channel: isReleaseBuild ? "release" : "ci",
      installer,
      installer_sha256: sha256,
    }, null, 2) + "\n",
  );
  verify();
} else if (mode === "verify") {
  verify();
} else {
  throw new Error("Usage: node release/codex/artifacts.mjs metadata|prepare|verify");
}
