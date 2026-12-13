# Voconly Personal for Windows 0.6.0

Voconly 0.6.0 is a major personal-use simplification: cloud-first speech recognition, simpler shortcuts, a smaller Windows build, and a confirmed fix for the intermittent Silero VAD recording failure.

## Critical microphone fix

The previous recovery logic could recreate `AudioCapture`, which recreated `SileroVad`. Silero created a new ONNX Runtime Environment every time, but ONNX Runtime permits only one Environment per process. That produced:

```
Failed to create AudioCapture:
Failed to create SileroVad:
only one environment is allowed per process
```

0.6.0 now creates one process-global ONNX Runtime Environment and reuses it for every Silero session. A Windows CI regression test creates multiple Silero sessions in the same process to guard this exact failure.

Existing microphone callback-health checks, first-frame validation and stream recovery remain in place.

## Voconly Personal: cloud-only by default

The Windows Personal build no longer includes the local ASR product surface:

- no local ASR model selection;
- no GGUF/transcribe-cpp runtime in the default build;
- no Vulkan/SPIRV build toolchain;
- no GGML/transcribe runtime DLL staging;
- no model downloads, quantization selection, custom model folders, preload or idle unloading;
- no Ollama card in the Personal provider list.

Cloud ASR is the only transcription route in the Personal build. Existing API endpoint, model, key, scenes, shortcuts, dictionary and LLM settings are preserved during upgrade.

The lightweight Silero VAD remains local because it only performs real-time speech segmentation; it is not an ASR or LLM model.

## Simpler voice shortcuts

Double-tap “skip LLM” behavior has been removed.

Each Scene is now a direct toggle:

- press its shortcut once to start recording;
- press it again to stop;
- use separate shortcuts for **No Polish**, **Light Polish**, and **Deep Polish**.

No Polish continues to bypass the LLM completely.

## Personal dashboard

The home screen is simplified around daily use:

- Cloud ASR status;
- polishing provider status;
- enabled voice modes and their shortcuts;
- today / total entry / word / voice-time statistics.

The old local-model status/download/quantization UI is gone.

## Recording diagnostics

System Settings now includes **Copy recording diagnostic**. It records the latest recording lifecycle stage, including microphone/VAD startup, successful recording, stop failures, and recovery errors.

If another Windows audio edge case occurs, the diagnostic can be pasted directly into an issue/chat instead of inferring the failure from the floating pill.

## Build and release cleanup

- Canonical Windows CI no longer installs Vulkan SDK or SPIRV-Headers.
- Obsolete transcribe runtime staging is removed.
- Two unused legacy Silero model copies are removed; only the active 16 kHz VAD model remains.
- The obsolete signed multi-platform release workflow and `RELEASE_VERSION` trigger are removed. Personal releases use the verified Codex Windows release pipeline only.

## 中文说明

### 麦克风根因修复

此前为了自动恢复麦克风，Voconly 会重建 `AudioCapture`，同时重新创建 Silero VAD。旧实现每次都会重新创建 ONNX Runtime Environment，但同一个进程只允许一个 Environment，所以会出现：

```
Failed to create SileroVad:
only one environment is allowed per process
```

0.6.0 将 ONNX Runtime Environment 改为进程级单例，之后无论 AudioCapture 重建多少次，Silero 都复用同一个 Environment。CI 还增加了同一进程连续创建多个 Silero session 的回归测试。

### Personal / Cloud-only

Personal 版默认只保留：

```
麦克风 → Silero VAD → Cloud ASR → 可选 LLM → 自动输入
```

本地 ASR、GGUF、transcribe-cpp、Vulkan、模型下载、量化、模型驻留/卸载和本地 Ollama 入口均不再进入 Personal 的默认使用链路。

Silero VAD 保留，因为它只是用于实时判断说话/静音的小型切段模型。

### 快捷键

删除“双击跳过 LLM”的隐藏逻辑。每个 Scene 都是明确的单击 toggle：

- 按一次开始；
- 再按一次结束；
- 不润色 / 轻度润色 / 深度润色分别使用自己的快捷键。

### 诊断

系统设置新增“复制最近一次录音诊断”。以后如果麦克风还有异常，可以直接复制最后一次失败阶段和错误原因，不再只能靠截图猜测。

## Build

The Windows installer is built from the exact release commit by GitHub Actions and published with `SHA256SUMS.txt` and `BUILDINFO.json`.
