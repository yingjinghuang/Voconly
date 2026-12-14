# Voconly Personal for Windows 0.6.2

Voconly 0.6.2 focuses on faster feedback, safer Windows input, and more useful Personal Vocabulary learning during real daily use.

## Recording sound cues

Voconly now provides subtle audio feedback for recording state:

- a short rising cue before recording starts;
- a short falling cue after the microphone has stopped;
- a light error cue when recording fails to start;
- a Settings toggle to disable recording cues.

The start cue is played before the microphone opens, with a small safety gap so it is not captured as the first audio frame. Rapid shortcut presses are deduplicated so they do not produce duplicate recording transitions or cues.

## Typeless-style correction learning

Personal Vocabulary can now learn from a small manual correction made immediately after Voconly inserts text into a Windows editor.

Examples include:

- `Hoffer -> Hofer`
- `Dino V3 -> DINOv3`
- `Geo AI -> GeoAI`
- `Mapilary -> Mapillary`

This is deliberately scoped rather than global. Voconly observes only the editor target and text range it just inserted, for a short bounded window. The watch stops on timeout, target change, a new recording, or editing outside the inserted range.

Voconly does **not** add a global keyboard logger.

When Personal Vocabulary or Auto Learn is disabled, the scoped correction watch is not started at all.

## Safer delivery recovery

The v0.6.1 fail-closed input-target behavior remains: if the original editor target changes, Voconly will not paste an old dictation into a different app or field.

When delivery cannot be confirmed, the finalized transcript is now retained in a recovery banner with a safe Copy action. A main-window Retry button is intentionally omitted because clicking the main window itself changes focus and could make a retry target ambiguous.

## Shortcut robustness

Windows shortcut interception now keeps blocked key-down and key-up events symmetric. This prevents standalone modifier shortcuts such as RightAlt from leaking an unmatched key-up into the active application and reduces unexpected menu/focus behavior.

Regression tests cover blocked press/release pairs and combo-key release ordering.

## Personal Vocabulary UI

The vocabulary page now surfaces whether entries were added manually or learned automatically, along with useful learning metadata such as confidence and correction count.

User decisions remain authoritative: ignored or deleted auto-learned terms are not immediately reintroduced.

## Build identity and update awareness

To avoid confusing different builds that share the same semantic version:

- About now shows semantic version, build channel, and short source commit;
- CI/dogfood installer filenames include a dev/commit identity;
- public release installers retain the clean release filename.

Voconly Extended also checks this fork's GitHub Release metadata for newer versions. Installation remains manual until signed updater artifacts are available; it does not silently route users to upstream installers.

## Privacy and data flow

About/Settings copy now reflects the Personal build's actual cloud-first path:

1. microphone audio is sent to the configured cloud ASR provider;
2. recognized text may be sent to the configured LLM/polish provider;
3. the finalized text is delivered to the original Windows editor target.

## Diagnostics

Workflow diagnostics now retain per-stage timings including:

- shortcut -> recording ready;
- stop -> ASR result;
- ASR -> LLM result;
- final text -> insertion.

These timings are diagnostic-only and are intended to make latency regressions easier to localize.

## Validation

Windows pull-request validation covers:

- TypeScript/Vite build;
- Rust compile check;
- Silero multi-session regression;
- GPT Transcribe/API ASR tests;
- scoped correction-window tests;
- full dictionary matcher/adaptive-learning tests;
- Windows keyhook press/release regression tests.

The release installer is built from the exact release commit by GitHub Actions and published with `SHA256SUMS.txt` and `BUILDINFO.json`.

## 中文说明

### 录音提示音

0.6.2 增加了轻量的开始、结束和失败提示音，并可在设置中关闭。开始提示音会先播放完，再打开麦克风，避免把提示音录进语音。

### 外部手动改词学习

Voconly 现在可以在自己刚刚输入文字后，短时间观察**仅这一次插入的文本区域**。例如输入 `Hoffer` 后你马上改成 `Hofer`，系统可以把这种局部、稳定的纠正加入 Personal Vocabulary 或候选词。

它不会全局记录键盘；切换窗口、修改别处、超过时间窗口或开始下一次录音都会停止观察。关闭 Personal Vocabulary 或 Auto Learn 后也不会启动这项观察。

### 更安全的失败恢复

原始输入目标变化时仍然坚持 fail-closed，不会把旧语音贴到错误窗口。若输入没有成功确认，最终文字会保留并提供 Copy，避免丢失。

### 其他改进

- 修复 RightAlt 等快捷键的 key-down/key-up 不对称问题；
- Personal Vocabulary 显示手动/自动学习来源和学习信息；
- About 显示版本、构建渠道和 source commit；
- 测试版安装包不再和正式版重名；
- 检查本 fork 的 GitHub 新版本，但仍保持手动安全安装；
- 更新隐私说明，使其与 Cloud ASR -> 可选 LLM 的真实数据流一致；
- 增加录音、ASR、LLM 和自动输入阶段的延迟诊断。
