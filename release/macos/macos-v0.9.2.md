# Voconly Personal 0.9.2 · Mac 自动粘贴修复测试版

适用于 Apple Silicon（M 系列）和 macOS 15+。下载 DMG 或 ZIP，退出 Voconly 后替换“应用程序”中的同名 App。配置、历史与钥匙串条目继续沿用。

- 录音开始时先从前台应用读取焦点，系统级焦点查询作为后备，兼容由辅助进程承载的输入控件；无法获取时尝试唤起目标应用的辅助功能树并有限重试。
- 粘贴前再次核对原输入控件。切换窗口、应用或输入框后不会改投其他目标，也不会自动重复粘贴。
- 即使权限不足或输入目标不可用，结果也会复制到剪贴板，便于手动 ⌘V；不再在 300 毫秒后恢复旧内容，避免慢应用读取到旧剪贴板。
- 等待停止快捷键的修饰键释放后再发送 ⌘V。日志保留目标捕获失败的阶段与 macOS AX 错误码，不记录输入框内容。

已通过前端构建、快捷键回归、14 项新增输入测试、Rust 录音流程与更新器测试。原生 Apple Silicon 构建经过代码签名、资源与归档校验。**ChatGPT 桌面版的实际自动粘贴仍需安装后复测**；测试请先点击空白输入框再录音，并核对文字只出现一次。

此预览版使用临时签名，没有 Developer ID 和 Apple 公证。若 macOS 因新版签名要求重新授权，请在系统设置的“隐私与安全性 → 辅助功能”中检查 Voconly Personal，完全退出后再打开。不要关闭系统安全保护。识别录音和可选润色文本仍会发送到你配置的服务。

## English

This Mac preview improves foreground application focus discovery, preserves AX error diagnostics, and keeps the transcript available for manual paste. It retains the original-element checks and never retries a submitted paste automatically. The 300 ms clipboard restoration timer has been removed. Automated tests and native package verification pass; live paste into the ChatGPT desktop app remains unverified.

Use `SHA256SUMS.txt` to verify the downloaded archives. `BUILDINFO.json` records the source revision, target and signing status. Windows users should continue using the existing Windows release.
