# Fork architecture

This document describes the architecture maintained by `yingjinghuang/Voconly`.

## 1. End-to-end pipeline

```text
audio capture / audio file
        ↓
ASR routing
  ├─ local model path
  └─ remote API path
        ↓
transcript post-processing
        ↓
optional LLM/Codex polishing
        ↓
text delivery to the active application
```

Speech recognition and text polishing are intentionally independent layers.

## 2. ASR routing

Primary implementation points:

- `src-tauri/src/commands/transcribe.rs`
- `src-tauri/src/config.rs`
- `src/components/ModelConfigPanel.tsx`
- `src/services/config.ts`
- `src/types/index.ts`

When `asr_api.enabled` is true:

1. local model loading is bypassed;
2. local native-streaming capability probes are bypassed;
3. no local stream router is created for the session;
4. samples are encoded to mono 16 kHz WAV;
5. the app sends a multipart request to an OpenAI-compatible `/audio/transcriptions` endpoint;
6. returned text still goes through the normal dictionary/script post-processing path.

This deterministic routing rule prevents a previously loaded streaming model from silently taking over an API session.

## 3. Long-recording correctness

Primary implementation:

- `src-tauri/src/audio/capture.rs`

Recognition work is classified as Partial or Final.

Rules:

- Final work is lossless.
- Final work is preferred over Partial work.
- When the queue is under pressure, old/redundant Partial work is the first work that may be replaced or dropped.
- A recording stop drains pending Final work with a substantially longer safety window than the original implementation.

The invariant is that preview quality may degrade under load, but the final delivered transcript must not lose completed segments.

## 4. API error observability

Primary implementation:

- `src/App.tsx`
- `src/components/HomePanelV2.tsx`
- `src/components/FloatPanelApp.tsx`

Backend streaming errors are surfaced in two places:

1. the floating panel for immediate feedback;
2. a persistent home-page API health card for diagnosis.

The home-page issue is persisted locally and contains:

- normalized error class;
- sanitized backend error text;
- occurrence time;
- model;
- endpoint.

It clears after a later successful API transcription or explicit user action.

## 5. Codex provider

Primary implementation:

- `src-tauri/src/llm/providers/codex.rs`
- `src/components/ProviderConfigModal.tsx`
- `src/services/llm.ts`

The provider:

- starts and reuses a persistent `codex app-server` process;
- checks that the account is ChatGPT-authenticated before inference;
- uses the model catalog reported by Codex rather than a hard-coded list;
- starts an ephemeral thread per dictation;
- falls back to the original transcript if polishing fails.

Codex authentication is independent of the API key used by API ASR.

## 6. Release model

Canonical branch: `main`.

Release workflow:

- `.github/workflows/codex-windows-app.yml`
- `release/codex/artifacts.mjs`
- `release/codex/publish.sh`

A reviewed main-branch commit containing `[codex-release]`:

1. validates the Cargo version and release notes;
2. builds Windows x64;
3. runs Codex protocol/process tests;
4. builds the NSIS installer;
5. creates checksum/build provenance;
6. creates the matching `codex-vX.Y.Z` tag if missing;
7. publishes a new immutable GitHub Release without replacing existing assets.

Published release tags are never moved.

## 7. Upstream synchronization policy

Upstream is `xinkyle/Voconly`.

Do not blindly reset `main` to upstream. Upstream changes should be reviewed against fork-specific invariants:

- API ASR must remain deterministic when enabled.
- Final recording segments must remain lossless.
- Codex must not silently fall back to API-key billing.
- Fork release links must continue to point to `yingjinghuang/Voconly`.
- Upstream updater/signing configuration must not overwrite the fork's manual release channel.

Prefer a review branch for upstream synchronization, resolve conflicts explicitly, test, then merge into `main`.


## API-first voice transcription policy

This fork is optimized primarily for remote `gpt-transcribe` voice typing. Local ASR remains available as a fallback, but new accuracy and workflow work should prioritize the API path unless a local regression affects API routing.

For microphone input, the API path uses bounded VAD turns rather than native local streaming:

1. VAD collects speech and keeps very short (<4s) utterances buffered across natural pauses.
2. API turns may grow to 20-30s before sensitivity/hard segmentation forces a boundary.
3. Finalized transcript text only (never partial hypotheses) is carried forward as a short rolling context.
4. `gpt-transcribe` receives Chinese + English language hints, dictionary keywords, pronunciation aliases, and rolling context.
5. Unexpected third-script output triggers one stricter retry.
6. Exact context echoes at the next segment boundary are removed conservatively.
7. User-dictionary canonicalization and optional LLM polishing run after ASR.

Uploaded/long audio stays on file transcription with `gpt-transcribe`; 30-second chunks also receive the user dictionary and rolling context.

Realtime `gpt-live-transcribe` is intentionally not the default for this fork: the primary goal is transcription accuracy rather than caption-level latency, and `gpt-transcribe` is the high-accuracy model for bounded turns. Realtime can be added later as an optional low-latency mode if needed.
