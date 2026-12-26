# Voconly — local or API speech recognition, with optional Codex or API polishing

This repository is a maintained fork of [xinkyle/Voconly](https://github.com/xinkyle/Voconly).
It keeps Voconly's local-first voice typing workflow and extends it with a production path that supports both **local ASR** and **API ASR**, plus **Codex/ChatGPT-based text polishing**.

> Current primary platform: **Windows 10 / 11 (x64)**
>
> **[Mac preview 0.9.3](https://github.com/yingjinghuang/Voconly/releases/tag/macos-v0.9.3)** for Apple Silicon, macOS 15+. This Personal build uses a transcription API and optional Codex or API polishing. See the [installation and local build guide](macOS-Installation-Guide.md).

**[Download the latest Windows installer](https://github.com/yingjinghuang/Voconly/releases/latest)**

## What this fork adds

The current pipeline is:

```text
Microphone / audio file
        ↓
Speech recognition
  ├─ Local ASR
  │   Whisper / SenseVoice / Parakeet / Qwen-ASR
  └─ API ASR
      OpenAI-compatible /audio/transcriptions
      default model: gpt-transcribe
        ↓
Optional text processing
  ├─ Codex app-server using ChatGPT login
  ├─ Ollama / local LLM
  └─ other configured LLM providers
        ↓
Finished text is inserted at the current cursor
```

Major fork-specific improvements:

- **API speech recognition** with configurable endpoint, model, key, and timeout.
- **Deterministic ASR routing**: when API ASR is enabled, local streaming ASR cannot silently take over.
- **Persistent API health diagnostics** on the home page, including error class, raw error summary, time, model, and endpoint.
- **Codex text polishing** through a persistent `codex app-server`, reusing the user's ChatGPT/Codex login instead of requiring an API key for the polishing step.
- **Long-recording reliability**: final ASR segments are prioritized and are not dropped when the recognition queue is under pressure.
- A dedicated, reproducible **Windows release pipeline** with source-commit provenance and SHA-256 checksums.

## Quick start

1. Download the latest **`Voconly_*_x64-setup.exe`** from [Releases](https://github.com/yingjinghuang/Voconly/releases/latest).
2. Choose a speech-recognition path:
   - **Local ASR** for an offline/local-first workflow.
   - **API ASR** for remote transcription. The default OpenAI-compatible configuration is:
     - endpoint: `https://api.openai.com/v1`
     - model: `gpt-transcribe`
3. Optionally configure text polishing:
   - **Codex**: sign in with ChatGPT/Codex and use the Codex app-server integration.
   - **u:ai API** on Windows: connect with University of Vienna credentials and choose a model. Other API providers are available in the expandable list.
4. Configure a scene shortcut, press once to start dictation, and press again to finish.
5. Stop with the No Polish scene shortcut for a raw transcript. Press Esc to cancel.

### Windows setup and dictation

Run the 0.9.0 installer over an existing installation. It offers an in-place update for older NSIS versions and a repair for the same version. Removal keeps personal data by default.

Enable **Smart polish** under **AI Services** for the built-in Light Polish dictation preset. It is off by default. With Simplified Chinese output, straightforward Chinese phrases can skip the editing request. For more complex Chinese dictation, checks on numbers, weekdays, English words, negation and dictionary terms can keep the original instead of a questionable edit. These rules can miss changes or reject legitimate edits.

Choose **Use original** in the floating window to stop waiting for the current built-in light edit. This does not recall a request already sent. Transcription, translation, custom prompts and file processing keep their existing behavior.

![Voconly setup on Windows](docs/setup-081-en.png)

The signed-in Windows user gets an English or Simplified Chinese setup window. NSIS still handles installation and the registry. The window uses a statically linked Unicode x86 NSIS plug-in, independent of the x64 app. For a local Windows build, run `./src-tauri/nsis/build-ui.ps1` from PowerShell with the Visual Studio C++ x86 tools installed, then run `pnpm tauri build` in the same shell. High-contrast mode and builds without the plug-in use the standard wizard. Run `node src-tauri/nsis/artwork.mjs` to regenerate its bitmaps and setup icon.

Once transcription finishes, a new recording can start while previous edits are pending. Rust keeps up to four deliveries in order, checks each original input target and offers manual recovery if focus changes. Pending tasks live in memory. Wait for them to finish before quitting. The UI can reattach without issuing a second paste.

File transcription saves the original before optional AI processing. History loads a page of previews on demand. Opening, copying or exporting a result fetches the full record. Stage latency logs include sample count, P50 and P95 for up to 100 recent observations per stage in the current process.

### Windows recording control

Since 0.7.0, the standard Windows installer uses Rust to match shortcuts and control recording, including a stop requested while the microphone opens. Existing shortcut, ASR and polishing settings carry over. To temporarily restore the old controller, quit from the tray and launch Voconly with `VOCONLY_LEGACY_SHORTCUTS=1` in its environment. Remove the variable and restart to switch back.

Run `node tests/record-shortcuts.mjs` to check the retained TypeScript matcher against the synthetic 0.6.11 fixtures. On Windows, run `cargo test --locked --manifest-path src-tauri/Cargo.toml --bin voconly-tauri voice::` to replay the same fixtures in Rust and exercise session transitions. Neither check uses a live keyboard, mic or model.

## Local ASR vs API ASR

| Capability | Local ASR | API ASR |
|---|---|---|
| Audio leaves the device | No | Yes, to the configured endpoint |
| Network required | No | Yes |
| Separate API billing | No | Depends on provider |
| Models | Whisper, SenseVoice, Parakeet, Qwen-ASR | OpenAI-compatible transcription models |
| Home-page API health diagnostics | — | Yes |
| Best fit | Privacy/offline use | Faster or higher-quality remote ASR where available |

When API ASR is enabled, it takes priority over local ASR. You do not need to download or load a local speech model for that session.

## Codex polishing

Codex is a **text-processing step**, separate from speech recognition.

Voconly keeps a persistent `codex app-server` process and uses the user's ChatGPT/Codex authentication. Each dictation is processed in an isolated ephemeral thread so utterances do not share conversational context.

This means a common setup is:

```text
OpenAI API ASR (audio → transcript)
        ↓
Codex via ChatGPT login (transcript → polished text)
        ↓
current application
```

The OpenAI API key used for API ASR and the ChatGPT/Codex login used for polishing are independent credentials.

### Pick a service

In **AI Services**, click **Local Codex** or **u:ai API**. Once configured, select a card to switch. Use the pencil to edit the model. Connecting checks the account and lists models. Saving sends no sample dictation. Other API providers remain in the expandable list.

Voconly requests a text-only Codex context with a stable vocabulary order. This applies only to its temporary threads. Existing login and CLI settings stay unchanged.

### Windows updates

Use **About** to see the maintainer, repository, build and downloads. By default, the app checks this fork’s GitHub Releases at startup and every six hours. A newer stable version with a complete Windows installer appears on Home. Open the release page and run the installer to upgrade. Automatic checks can be disabled in **Settings → System**.

## API diagnostics

If API speech recognition fails, the home page keeps a persistent **API speech recognition issue** card. It records:

- authentication / API-key errors;
- quota or rate-limit errors;
- timeouts;
- missing model or endpoint errors;
- incompatible request errors;
- network/TLS errors;
- the backend error summary, occurrence time, model, and endpoint.

The warning survives float-panel dismissal and page switching. It clears automatically after a later successful API transcription, or can be cleared manually.

## Privacy and billing

This fork supports both local and cloud paths, so privacy depends on your configuration:

- **Local ASR:** audio remains on the device.
- **API ASR:** audio is sent to the configured transcription endpoint.
- **Local LLM:** transcript processing remains local.
- **Codex / cloud LLM:** transcript text is sent to the configured service.

ChatGPT/Codex subscriptions and OpenAI API billing are separate. A working ChatGPT/Codex login does not automatically provide OpenAI API credit.

## Long recordings

The recognition queue distinguishes partial preview work from final transcription work:

- final segments are lossless and prioritized;
- old partial work may be dropped/replaced when necessary;
- stopping a recording waits for pending final work instead of using the old short drain window.

The design favors correctness of the final text over perfect real-time preview when the recognizer falls behind.

## Build from source

Windows development:

```powershell
.\setup.ps1
.\start-dev.ps1
```

Without a Vulkan-capable GPU:

```powershell
.\setup.ps1 -SkipVulkan
```

The previous Windows release workflows are archived in this development snapshot. Run Mac builds locally with the script in the guide above.

See [release/codex/README.md](release/codex/README.md) for the release procedure and [docs/FORK_ARCHITECTURE.md](docs/FORK_ARCHITECTURE.md) for the fork architecture.

## Repository branches

- **`main`** — canonical branch for this fork and the source of future releases.
- historical backup/experiment branches may exist for earlier API-ASR development, but they are not release branches.

## Relationship to upstream

This repository remains a GitHub fork of [xinkyle/Voconly](https://github.com/xinkyle/Voconly). Upstream provides the original Voconly project and local-first foundation; this fork maintains additional API-ASR, Codex integration, diagnostics, long-recording reliability, and its own Windows release path.

Upstream updates should be reviewed and selectively integrated rather than blindly replacing fork-specific routing, diagnostics, and release behavior.

## License and attribution

MIT License.

Original Voconly copyright and attribution remain with the upstream project and its author, Xing Yong. Fork-specific modifications in this repository are maintained by Yingjing Huang and contributors.

---

[中文说明](README_CN.md) · [Latest release](https://github.com/yingjinghuang/Voconly/releases/latest) · [Upstream Voconly](https://github.com/xinkyle/Voconly)
