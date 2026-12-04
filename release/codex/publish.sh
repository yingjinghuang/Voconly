#!/usr/bin/env bash
set -euo pipefail

if [[ ! "$RELEASE_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] ||
   [[ "$RELEASE_TAG" != "codex-v$RELEASE_VERSION" ]] ||
   [[ "$RELEASE_INSTALLER" != "Voconly_"$RELEASE_VERSION"_x64-setup.exe" ]]; then
  echo "Release version, tag and installer filename do not agree." >&2
  exit 1
fi
if [[ "$RELEASE_FROM_BRANCH" == "true" ]]; then
  if [[ "$GITHUB_REF" != "refs/heads/feature/codex-provider-mvp" ]]; then
    echo "Branch releases are only allowed from the reviewed Codex feature branch." >&2
    exit 1
  fi
elif [[ "$GITHUB_REF" != "refs/tags/$RELEASE_TAG" ]]; then
  echo "This run was not triggered by its version tag or an explicit release commit." >&2
  exit 1
fi
test -s "release/codex/$RELEASE_TAG.md"

ensure_remote_tag() {
  local matches
  matches="$(gh api "repos/$GITHUB_REPOSITORY/git/matching-refs/tags/$RELEASE_TAG")"
  if jq -e --arg ref "refs/tags/$RELEASE_TAG" 'any(.[]; .ref == $ref)' <<< "$matches" > /dev/null; then
    return
  fi
  if [[ "$RELEASE_FROM_BRANCH" != "true" ]]; then
    echo "The release tag is missing; a tag run must not recreate it." >&2
    exit 1
  fi
  # Creating a new ref fails if another writer wins the race. Never PATCH a
  # ref or use a force update: the tag must always identify this built commit.
  gh api --method POST "repos/$GITHUB_REPOSITORY/git/refs" \
    -f "ref=refs/tags/$RELEASE_TAG" -f "sha=$GITHUB_SHA" > /dev/null
}

verify_remote_tag() {
  local object type sha depth
  object="$(gh api "repos/$GITHUB_REPOSITORY/git/ref/tags/$RELEASE_TAG")"
  type="$(jq -r '.object.type' <<< "$object")"
  sha="$(jq -r '.object.sha' <<< "$object")"
  depth=0
  while [[ "$type" == "tag" && "$depth" -lt 8 ]]; do
    object="$(gh api "repos/$GITHUB_REPOSITORY/git/tags/$sha")"
    type="$(jq -r '.object.type' <<< "$object")"
    sha="$(jq -r '.object.sha' <<< "$object")"
    depth=$((depth + 1))
  done
  if [[ "$type" != "commit" || "$sha" != "$GITHUB_SHA" ]]; then
    echo "The remote release tag no longer points to the built commit; refusing to publish." >&2
    exit 1
  fi
}

# Never move a tag, replace assets, or reuse an existing release. A rerun of an
# already published version must stop instead of silently replacing its bytes.
if gh release view "$RELEASE_TAG" --repo "$GITHUB_REPOSITORY" --json tagName > /dev/null 2>&1; then
  echo "A release for $RELEASE_TAG already exists. Publish a new version instead of replacing its assets." >&2
  exit 1
fi
ensure_remote_tag
verify_remote_tag

notes_file="$(mktemp)"
trap 'rm -f "$notes_file"' EXIT
cat "release/codex/$RELEASE_TAG.md" > "$notes_file"
printf '\n## Build provenance\n\n- Source commit: [%s](https://github.com/%s/commit/%s)\n- Windows build: https://github.com/%s/actions/runs/%s\n- SHA256SUMS.txt verifies the installer; BUILDINFO.json records its exact source and build.\n' \
  "$GITHUB_SHA" "$GITHUB_REPOSITORY" "$GITHUB_SHA" "$GITHUB_REPOSITORY" "$GITHUB_RUN_ID" >> "$notes_file"

# Upload all files to a new draft first. It becomes public in the same job only
# after every upload succeeds and the tag-to-commit binding is checked again.
gh release create "$RELEASE_TAG" \
  "release-artifacts/$RELEASE_INSTALLER" \
  "release-artifacts/SHA256SUMS.txt" \
  "release-artifacts/BUILDINFO.json" \
  --repo "$GITHUB_REPOSITORY" \
  --verify-tag \
  --target "$GITHUB_SHA" \
  --title "Voconly Codex for Windows $RELEASE_VERSION" \
  --notes-file "$notes_file" \
  --draft

verify_remote_tag
gh release edit "$RELEASE_TAG" \
  --repo "$GITHUB_REPOSITORY" \
  --draft=false \
  --latest \
  --verify-tag

printf '## Codex Windows release published\n\nhttps://github.com/%s/releases/tag/%s\n' \
  "$GITHUB_REPOSITORY" "$RELEASE_TAG" >> "$GITHUB_STEP_SUMMARY"
