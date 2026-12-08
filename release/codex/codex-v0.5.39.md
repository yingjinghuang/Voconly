# Voconly Extended for Windows 0.5.39

This release focuses on the API-first voice typing workflow, especially Mandarin-English code-switching and reliable terminology recognition.

## Highlights

- Improved `gpt-transcribe` with explicit Chinese + English language hints, dictionary keywords, pronunciation aliases, and rolling finalized context across segments.
- User dictionary now supports pronunciation/alias hints such as `Jano (亚诺, 雅诺)`, while preserving the canonical spelling in final output.
- Short API speech segments are buffered across natural pauses to reduce fragmented 1-3 second transcription requests; longer API turns use 20s/30s soft/hard segmentation.
- Unexpected third-script output such as Hangul or Japanese kana triggers a stricter transcription retry.
- Light Polish now preserves Chinese-English code-switching, English names, acronyms, project names, code, and dictionary canonical spellings.
- Fixed stale ASR results leaking across recording sessions and corrected single-worker accounting across cancel/start boundaries.
- Fixed ASR model switching mutating LLM settings, online LLM token-cap handling, and duplicate bogus ASR performance samples.
- Reduced transcript, prompt, and history content written to logs.
- Fixed fork-specific updater/release URLs so future update metadata points to `yingjinghuang/Voconly`.

## 中文说明

- 针对中文 + English 混合输入强化 `gpt-transcribe`：加入固定语言范围、用户词典关键词、发音别名和跨分段 Final context。
- 用户词典支持 `Jano (亚诺, 雅诺)` 形式，人名/术语会同时参与 ASR 提示与最终兜底纠错。
- API 模式会合并过短语音片段，减少自然停顿导致的碎片化识别；长语音使用更宽松的 20/30 秒分段阈值。
- 韩文、日文假名等异常第三文字系统会触发严格重试。
- 轻度润色明确保护中英混合、英文专有名词、项目名、缩写和代码。
- 修复跨录音 session 的旧 ASR 结果串入、worker 计数、LLM 配置误改和性能统计污染等问题。
- 默认日志不再记录完整语音文本、提示词和历史内容。

## Build

This Windows installer is built from the exact release commit by GitHub Actions. The release includes `SHA256SUMS.txt` and `BUILDINFO.json` for verification.
