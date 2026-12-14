# Voconly Personal for Windows 0.6.1

Voconly 0.6.1 focuses on safer text delivery and a Personal Vocabulary that can gradually adapt to names, brands, acronyms, and technical terms.

## Safer text delivery

Voconly now captures the focused Windows editor target when recording begins and reuses that target when the transcript is ready.

If focus has moved to another app or editor during transcription, Voconly fails closed instead of pasting the old dictation into an unrelated window. It does not force focus back or steal focus from an app the user intentionally switched to.

## Personal Vocabulary

The User Dictionary is upgraded into a more adaptive Personal Vocabulary:

- plain terms such as `Hofer` now participate directly in GPT Transcribe vocabulary hints even without aliases;
- terms can record whether they were added manually or learned automatically;
- learned entries retain confidence, correction count, seen count, and last-seen metadata;
- uncertain corrections can appear as Suggested Terms and be added or ignored;
- deleting an auto-learned term is treated as an explicit rejection so it is not immediately relearned;
- candidate and ignored-term caches are bounded to avoid unbounded config growth.

## Conservative automatic learning

Voconly can learn small, stable corrections between raw ASR text and finalized text.

Examples that are useful signals:

- `Geo AI -> GeoAI`
- `Dino V3 -> DINOv3`
- repeated `Hoffer -> Hofer`

The learner deliberately rejects broad sentence rewrites, ordinary inflections, punctuation-only edits, and sentence-capitalization changes. Strong technical casing or spacing fixes can be promoted immediately; ordinary spelling fixes require repeated evidence.

This release does **not** globally monitor keyboard input. Learning from edits made after text has already been inserted into arbitrary external editors remains a separate future feature.

## Dictionary reliability

- Backend dictionary state is authoritative, preventing stale frontend saves from overwriting newly learned or ignored terms.
- Words learned in the background are preserved while the dictionary page is being edited.
- The fuzzy matcher now handles four-token ASR splits such as `Chat G P T -> ChatGPT`.
- Chinese matching remains character-based and does not apply English Soundex rules.

## Validation

Windows CI now runs the intended tests rather than allowing filtered zero-test commands to appear successful:

- Silero multi-session regression test;
- GPT Transcribe/API ASR prompt and context tests;
- full dictionary matcher, adaptive-learning, and legacy-config compatibility tests;
- TypeScript/Vite build;
- Rust compile check.

## 中文说明

### 更安全的自动输入

开始录音时，Voconly 会记录当前正在输入的 Windows 编辑器。识别和润色完成后，只会向这个原始目标提交文本。

如果期间焦点已经切换到另一个程序或输入框，Voconly 会选择不乱贴，而不是把旧的一段语音输入到错误窗口。它也不会强行把焦点抢回来。

### Personal Vocabulary / 个人词汇

用户词典现在支持更完整的个人词汇学习：

- 只添加 `Hofer`、不写 alias，也会真正作为 ASR vocabulary hint；
- 区分手动添加和自动学习；
- 保存置信度、纠正次数、出现次数和最后出现时间；
- 证据不足的词进入“建议添加”，可以手动添加或忽略；
- 手动删除自动学习词后，系统会尊重这个决定，不会很快重新学回来；
- 对候选词和忽略历史设置上限，避免长期使用后配置无限增长。

### 自动学习

Voconly 会从“小范围、稳定”的 ASR 到最终文本变化中学习，例如：

- `Geo AI -> GeoAI`
- `Dino V3 -> DINOv3`
- 多次出现的 `Hoffer -> Hofer`

整句润色、普通语法变化、单纯标点变化和普通句首大小写不会进入个人词典。

这一版仍然**不会全局监控键盘**。如果未来要实现类似 Typeless 的“文本已经输入后，用户在外部编辑器里手动改词，Voconly 再学习”的能力，会使用受限的 Windows UI Automation correction window，而不是全局键盘记录。

## Build

The Windows installer is built from the exact release commit by GitHub Actions and published with `SHA256SUMS.txt` and `BUILDINFO.json`.
