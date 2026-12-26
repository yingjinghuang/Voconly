# Voconly Personal 0.9.3 · Mac 录音快捷键修复测试版

适用于 Apple 芯片（M 系列）和 macOS 15 或更高版本。选择 DMG 或 ZIP 其中一个即可。[安装与校验指南](https://github.com/yingjinghuang/Voconly/blob/macos-v0.9.3/macOS-Installation-Guide.md)

## 本次修复

- macOS 因超时暂停快捷键监听时，Voconly 会尝试恢复，30 秒内最多重试三次。恢复时清除可能残留的按键状态，避免下次按右侧 Option 没有反应。
- 快捷键监听停止后，可点击“重试快捷键”。应用会等到监听启动后再确认成功，并在启动日志中分别记录输入监控和辅助功能的授权状态。
- 保留 0.9.2 的自动粘贴保护。请先点击目标输入框再录音。若无法确认原输入框，识别结果会保留在剪贴板，可点回输入框按 ⌘V。

## 升级后权限已开，快捷键仍无反应

完全退出并重开 Voconly。若问题持续，退出应用，在“系统设置 → 隐私与安全性”下分别打开“输入监控”和“辅助功能”。只移除 Voconly Personal 的旧条目，再用加号选取“应用程序”中的 `Voconly Personal.app` 并开启。重新打开应用，按右侧 Option 测试，系统询问麦克风权限时选择允许。按 Esc 可取消录音。

此版本使用临时签名，未经 Apple 公证。即使版本号相同，替换为另一次构建的应用也可能需要重新授权。正在正常使用 0.9.3 候选版的用户无需重装。请保持系统安全保护开启。录音和可选的润色文本会发送至你配置的服务。

## 验证范围

在 Apple 芯片 Mac 上，使用本地候选版通过模拟右侧 Option 按键和菜单栏场景分别启动并取消了录音。后续两次录音均正常开始、停止并发出粘贴指令。日志只能确认指令已发送，无法确认 ChatGPT 桌面版最终显示了文字。

## English

This Apple Silicon preview for macOS 15+ recovers from shortcut listener timeouts, clears stale key states and adds a manual retry button. If shortcuts still fail after upgrading, quit the app and re-add only Voconly Personal under Input Monitoring and Accessibility. The build is ad hoc signed and has no Apple notarization.

The local candidate passed recording checks via a simulated Right Option press and the menu bar. Paste commands were submitted, but insertion into the ChatGPT desktop app remains unverified. If needed, focus the intended field and press ⌘V. Audio and optional polishing text go to your configured services.
