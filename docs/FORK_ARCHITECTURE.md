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
3. no local model stream router is created for the session;
4. for the official OpenAI endpoint with `gpt-transcribe`, one persistent Realtime transcription WebSocket is created per microphone recording;
5. speech PCM is appended to that WebSocket while the user is still talking; the local VAD only decides turn boundaries;
6. at each natural pause, hard 15-second split, or recording stop, the client enqueues an `input_audio_buffer.commit` immediately at the VAD boundary, so audio from the next turn cannot overtake the commit;
7. all committed turns stay in the same `gpt-transcribe` session, so later turns inherit earlier transcription context;
8. Realtime input is resampled incrementally from the app's 16 kHz mono float pipeline to 24 kHz mono PCM16 without per-frame padding;
9. the session receives Chinese/English language hints plus dictionary keywords and pronunciation context;
10. if Realtime setup, streaming, transcription, or script validation fails, that turn falls back to the existing multipart `/audio/transcriptions` path and the rest of that recording stays on HTTP;
11. custom OpenAI-compatible endpoints continue to use multipart HTTP;
12. returned text still goes through the normal dictionary/script post-processing path.

This deterministic routing rule prevents a previously loaded local streaming model from silently taking over an API session while keeping HTTP as a lossless compatibility/failure fallback.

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

Every recording also has a monotonically increasing recognition session ID. Results from an older recording are ignored even if a slow ASR worker finishes after cancel/stop and a new recording has already started. The in-flight worker count is not reset artificially across sessions, so stale work cannot bypass the single-recognition-worker resource limit.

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
