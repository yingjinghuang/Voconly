# Voconly Extended for Windows 0.5.44

This release adds a true **No Polish** voice-input mode so different shortcuts can select different post-processing levels.

## Three core voice-input modes

- **No Polish**: output the ASR recognition result directly. The LLM is not called at all.
- **Light Polish**: use the existing light correction/punctuation prompt.
- **Deep Polish**: use the existing professional polishing prompt for stronger rewriting and structure.

Each mode is configured as a separate Scene, so each one can have its own shortcut.

## Why No Polish is a real bypass

No Polish does not send a "please do not edit" prompt to the LLM. It bypasses the LLM pipeline entirely after ASR finishes. This makes short/simple utterances faster and prevents unnecessary model changes.

Existing scenes and shortcuts are not modified automatically. After upgrading, add a new Scene, choose **No Polish**, and bind any free shortcut.

## 中文说明

新增真正的 **不润色** 语音输入模式，可以用不同快捷键选择不同的后处理强度：

- **不润色**：ASR 识别完成后直接输出原文，完全不调用 LLM，适合简单短句，速度最快。
- **轻度润色**：使用现有轻度润色提示词，主要修正识别错误、标点和少量口语赘词。
- **深度润色**：原“专业润色”模式，仅调整显示名称，底层仍使用原有 professionalPolish 提示词，兼容已有配置。

每一种模式都是独立 Scene，因此可以分别绑定不同快捷键。

升级不会自动修改你已有的 Scene 或快捷键。安装后进入“场景配置”，新增一个场景并选择“不润色”，再绑定你想用的快捷键即可。

## Build

This Windows installer is built from the exact release commit by GitHub Actions. The release includes `SHA256SUMS.txt` and `BUILDINFO.json` for verification.
