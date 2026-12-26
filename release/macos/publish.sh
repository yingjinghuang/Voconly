#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
version="$(python3 -c 'import json; print(json.load(open("release-artifacts/BUILDINFO.json"))["version"])')"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
tag="macos-v$version"
test "$GITHUB_REPOSITORY" = yingjinghuang/Voconly
test "$GITHUB_REF" = refs/heads/main
export VOCONLY_BUILD_SHA="${VOCONLY_BUILD_SHA:-$GITHUB_SHA}"
export VOCONLY_BUILD_RUN="${VOCONLY_BUILD_RUN:-$GITHUB_RUN_ID}"
[[ "$VOCONLY_BUILD_SHA" =~ ^[a-f0-9]{40}$ ]]
[[ "$VOCONLY_BUILD_RUN" =~ ^[0-9]+$ ]]
# A publish-only recovery may reuse a completed build, never unverified bytes.
if [[ "$VOCONLY_BUILD_RUN" != "$GITHUB_RUN_ID" || "$VOCONLY_BUILD_SHA" != "$GITHUB_SHA" ]]; then
  test "$(gh api "repos/$GITHUB_REPOSITORY/actions/runs/$VOCONLY_BUILD_RUN" --jq '.head_sha')" = "$VOCONLY_BUILD_SHA"
  test "$(gh api "repos/$GITHUB_REPOSITORY/actions/runs/$VOCONLY_BUILD_RUN/jobs?filter=latest" --jq '[.jobs[] | select(.name == "build" and .conclusion == "success")] | length')" = 1
fi
python3 - <<'PY'
import json, os, pathlib, re
root = pathlib.Path('.')
info = json.loads((root/'release-artifacts/BUILDINFO.json').read_text())
version = re.search(r'(?m)^version = "([0-9.]+)"', (root/'src-tauri/Cargo.toml').read_text())[1]
assert info['version'] == version
assert info['source_commit'] == os.environ['VOCONLY_BUILD_SHA']
assert info['workflow_run'] == os.environ['VOCONLY_BUILD_RUN']
assert info['target'] == 'aarch64-apple-darwin'
expected = {'BUILDINFO.json', 'SHA256SUMS.txt', f'Voconly_{version}_aarch64.dmg', f'Voconly-Personal-{version}-macOS-arm64.zip'}
assert {p.name for p in (root/'release-artifacts').iterdir()} == expected
assert (root/f'release/macos/macos-v{version}.md').is_file()
PY
(cd release-artifacts && sha256sum --strict -c SHA256SUMS.txt)
# Existing releases (including drafts) are never reused or overwritten.
if gh release view "$tag" --repo "$GITHUB_REPOSITORY" --json tagName >/dev/null 2>&1; then
  echo "Release already exists: $tag. Choose a new version." >&2
  exit 1
fi
if existing="$(gh api "repos/$GITHUB_REPOSITORY/git/ref/tags/$tag" --jq '.object.sha' 2>/dev/null)"; then
  test "$existing" = "$VOCONLY_BUILD_SHA"
else
  gh api --method POST "repos/$GITHUB_REPOSITORY/git/refs" -f ref="refs/tags/$tag" -f sha="$VOCONLY_BUILD_SHA" >/dev/null
fi
verify_tag() {
  test "$(gh api "repos/$GITHUB_REPOSITORY/git/ref/tags/$tag" --jq '.object.sha')" = "$VOCONLY_BUILD_SHA"
}
verify_tag
notes_file="$(mktemp)"
trap 'rm -f "$notes_file"' EXIT
cat "release/macos/$tag.md" > "$notes_file"
printf '\nSource commit: https://github.com/%s/commit/%s\nBuild: https://github.com/%s/actions/runs/%s\n' \
  "$GITHUB_REPOSITORY" "$VOCONLY_BUILD_SHA" "$GITHUB_REPOSITORY" "$VOCONLY_BUILD_RUN" >> "$notes_file"
gh release create "$tag" --repo "$GITHUB_REPOSITORY" --verify-tag --draft --prerelease --latest=false \
  --title "Voconly Personal $version for macOS (Apple Silicon)" --notes-file "$notes_file" \
  "release-artifacts/Voconly_${version}_aarch64.dmg" \
  "release-artifacts/Voconly-Personal-${version}-macOS-arm64.zip" \
  release-artifacts/SHA256SUMS.txt release-artifacts/BUILDINFO.json
verify_tag
gh release edit "$tag" --repo "$GITHUB_REPOSITORY" --draft=false --prerelease --latest=false
printf 'Published https://github.com/%s/releases/tag/%s\n' "$GITHUB_REPOSITORY" "$tag"
