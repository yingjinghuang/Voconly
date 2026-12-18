# Voconly Personal for Windows 0.7.1

下载并运行 **Voconly_0.7.1_x64-setup.exe**。从 0.7.0 或 0.6.11 升级时，确认新旧版本和安装位置后点击「立即更新」。无需先卸载。

## 听写

- 录音结束后，Rust 直接检查转写完整性、读取当前场景、按需润色、输入文字和写入历史。界面重载不会重复发起润色或输入。
- 用「不润色」快捷键结束时，原文直接进入输入流程。转写有缺段时先等补转。润色超时、失败或返回空白时保留原文。
- 无法确认原输入窗口时，不往其他窗口发送文字。输入结果不确定时可手动复制，不自动重试粘贴。
- 保留本地 Codex、u:ai API、自定义提示词、词典和快速录音设置。模型响应时间仍受服务和网络影响。

## 安装和维护

- 新装、升级和修复分别显示对应操作。首次安装可更改位置，普通升级在原目录替换程序文件，保留设置、词典和历史记录。
- 安装器提供简体中文和英文页面。完成页可选择启动 Voconly 和创建桌面快捷方式。
- 卸载默认保留个人数据。只有在交互卸载时主动勾选删除选项，才会清理本地数据目录。

需要临时切回旧版控制逻辑时，从托盘退出，在 PowerShell 设置 `$env:VOCONLY_LEGACY_SHORTCUTS="1"`，然后从同一窗口启动 Voconly。完全退出后，从开始菜单重新启动即可恢复。

## English

Install **Voconly_0.7.1_x64-setup.exe** over your current version. The redesigned setup distinguishes a new install, in-place update and repair. Personal data is kept by default during removal.

Rust now coordinates transcription checks, optional polishing, one insertion attempt and history storage. Incomplete transcripts go to recovery, failed or empty edits keep the original, and an uncertain insertion is never retried automatically. Existing providers, prompts and shortcuts carry over.
