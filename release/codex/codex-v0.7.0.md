# Voconly Personal for Windows 0.7.0

下载并运行 **Voconly_0.7.0_x64-setup.exe** 即可升级。原有快捷键、模型、词典和凭据继续使用。

## 录音控制迁移到 Rust

- 按下快捷键后，Rust 直接安排麦克风启动，界面同步显示录音状态。普通按键无需逐个传给界面。
- 麦克风还在打开时再次按停止，设备就绪后会执行这一次停止。用「不润色」快捷键结束即可直接输入原始转写。
- 按 Esc 可以取消正在启动、录音或收尾的会话。已取消的内容不会进入润色和输入流程。窗口重载时会核对会话，防止重复输入。
- 日志分别记录快捷键匹配、后台排队、输入目标准备和按键到录音就绪的耗时。实际速度取决于设备。录音提示音、快速录音选项、本地 Codex 和 u:ai API 的设置保持不变。

如需临时切回旧版控制方式，先从托盘退出 Voconly，在 PowerShell 设置 `$env:VOCONLY_LEGACY_SHORTCUTS="1"`，然后从同一窗口启动 Voconly。正常退出后从开始菜单重新启动，即可恢复 Rust 控制。

## English

The standard Windows installer now handles shortcut matching and recording control in Rust. Stop requests during microphone startup are queued. Stop with the No Polish shortcut to keep the raw text or press Esc to cancel before processing begins. Session IDs protect against duplicate delivery after a reload.

Existing settings and providers carry over. Startup logs separate matching, worker scheduling, target preparation and total key-to-ready time. To use the previous controller temporarily, quit from the tray and start Voconly with `VOCONLY_LEGACY_SHORTCUTS=1` in the launching process.
