# Codex Windows releases

This fork publishes Windows x64 NSIS installers from reviewed release commits
on feature/codex-provider-mvp, or from dedicated codex-v* tags. Normal branch
pushes build the temporary Voconly-Codex-Windows Actions artifact for debugging.

## Publish a version

1. Set the same three-part version in the root package of src-tauri/Cargo.toml
   and src-tauri/Cargo.lock. Add release/codex/codex-vVERSION.md.
2. Commit the reviewed changes with **[codex-release]** in the commit message,
   then push that commit to feature/codex-provider-mvp.
3. This single run performs the full Windows build and Codex process/protocol
   tests, creates codex-vVERSION at that exact commit, and publishes the release
   automatically after they succeed. No second build or separate tag push is
   required.
4. Confirm the public release has the versioned installer, SHA256SUMS.txt and
   BUILDINFO.json. The latter records the full source commit and workflow run.

Alternatively, push codex-vVERSION directly to run the same build and publish
path. Existing tags must point at the built commit. The workflow never promotes
a build from a different commit. Use workflow_dispatch for a manual debugging
build without publishing.

## Safety and reproducibility

- The tag name must match the Cargo package version.
- A branch release creates a missing tag at the exact built commit using the
  workflow token. It never moves an existing tag. Tags created by the workflow
  token do not require a second workflow build.
- The release job downloads only the artifact produced by its own workflow run.
- Artifact metadata and SHA256 are verified before publishing.
- The remote tag is resolved and checked against the exact built commit before
  creating the release and again immediately before publishing it.
- Existing releases and assets are never overwritten. Use a new version instead
  of moving a published tag or retrying publication over existing assets.
- If upload or final tag verification fails, the new release remains a draft.
  Inspect it before deliberately deleting that failed draft or issuing a new
  version; the workflow will not silently overwrite it on a rerun.
- Fork builds disable signed updater-artifact generation and publish only a
  manual NSIS installer. They do not modify or weaken upstream signature checks.

The Windows job retains the existing Cargo registry, git and target cache.
Release-profile tests reuse the release build's dependencies. Cache access is
scoped by GitHub refs, so a first tag build is not guaranteed to reuse a cache
  created on the feature branch. The release-commit path uses the feature
  branch's existing cache and avoids a second tag build.
