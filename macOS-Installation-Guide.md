# Voconly Personal 0.9.3 · Mac 测试版

适用于 Apple 芯片（M 系列）且运行 macOS 15 或更高版本的 Mac。在苹果菜单的“关于本机”中可以看到芯片和系统版本。这个包未包含 Intel 版本。

## 安装和首次使用

1. 从 [Mac 发布页面](https://github.com/yingjinghuang/Voconly/releases/tag/macos-v0.9.3) 下载 `Voconly-Personal-0.9.3-macOS-arm64.zip` 或 DMG。双击打开，把 `Voconly Personal.app` 拖进“应用程序”。升级前请完全退出 Voconly。首次测试请退出其他正在监听相同快捷键的听写工具。
2. 这是临时签名的自用开发版，没有 Developer ID 和 Apple 公证。核对来源与下方校验结果后再打开。若系统提示无法验证开发者，请先查看 [Apple 的说明](https://support.apple.com/zh-cn/guide/mac-help/mh40616/mac)。如果报文件损坏、存在恶意软件或签名校验失败，请停止使用并保留错误提示。无需关闭系统安全保护。
3. 按需在“系统设置 → 隐私与安全性”里为 Voconly Personal 开启麦克风、输入监控和辅助功能。三项分别用于录音、全局快捷键和向原输入框粘贴。授权后若无响应，请完全退出应用再打开。
4. 在“语音识别”中填写你使用的转写 API 地址、模型和密钥。此版本会将录音发送给所选服务，可能产生费用。包内的本地模型只检测语音片段，不提供离线转写。不会从 Windows 自动导入密钥、历史或设置。
5. 润色可选择已登录的本机 Codex、u:ai 或其他已配置的 API。使用本机 Codex 仍需要网络和登录。u:ai 凭据存入 Mac 钥匙串。启用润色后，相应服务会收到文本、提示词及启用的词典内容。
6. 打开“文本编辑”，点进空白文档。轻按一次右侧 Option 开始，听到提示后说一句不含隐私的话，再按一次右侧 Option 停止。等待原输入框出现文字。

| 操作 | 默认按键 |
| --- | --- |
| 轻度润色 | 右侧 Option |
| 专业润色 | 先按住左侧 Shift，再轻按右侧 Option |
| 取消录音 | Esc |

快捷键为再次按下结束录音的模式。按键仍可传给前台应用，若有冲突可在场景里改键。切换窗口、切换输入框或无法确认焦点时，软件会尝试避免误贴，可从结果或历史记录中复制。自动粘贴会把结果保留在剪贴板，不再自动恢复旧内容。若自动输入没有完成，点击目标输入框后手动 ⌘V。测试前请另存重要的剪贴板内容。

## 升级后权限开着，录音仍无反应

临时签名版升级后，macOS 可能仍显示旧副本的授权。先完全退出 Voconly，确认“应用程序”中是要使用的版本。若重开后快捷键仍无反应，可按以下步骤刷新该 App 的授权。

1. 在“系统设置 → 隐私与安全性 → 输入监控”中选中 Voconly Personal，用减号移除旧条目，再用加号选取“应用程序”中的 `Voconly Personal.app` 并开启。仅再次添加同名条目可能保留旧授权。
2. 在“辅助功能”中对 Voconly Personal 做相同操作。不要移除其他 App。
3. 重新打开 Voconly，按右侧 Option 开始。若 macOS 询问是否允许 Voconly 访问麦克风，选择“允许”。可按 Esc 取消这次录音。
4. 若快捷键无反应，试用菜单栏的“场景快捷键”。如果能录音但没有自动填入文字，先点一下目标输入框再试。识别结果仍可用 ⌘V 手动粘贴。

诊断时以当前进程的权限检查和实际录音结果为准。0.9.3 的启动日志记录 `accessibility` 和 `input_monitoring`。仅出现 `Listener ready` 不能证明键盘事件完整可用。`Recording started` 表示录音已启动，`missing_recording_target` 表示录音开始时未取得原输入框。

## 校验和反馈

将发布页的 `SHA256SUMS.txt` 与 ZIP 放到“下载”文件夹，保留文件名。在终端依次核对下载文件和拖入“应用程序”的副本。第一条应显示 OK。第二条用于在 Mac 上检查签名与资源完整性，无法证明开发者身份或 Apple 公证状态。

```bash
cd ~/Downloads
grep 'Voconly-Personal-0.9.3-macOS-arm64.zip$' SHA256SUMS.txt | shasum -a 256 -c -
codesign --verify --deep --strict --verbose=2 "/Applications/Voconly Personal.app"
```

如需反馈，请记录 macOS 版本、芯片、使用的前台应用、操作顺序和报错。请遮住密钥、账号和听写原文。应用使用独立标识 `com.yingjinghuang.voconly`，主数据目录为 `~/Library/Application Support/Voconly Personal/User Data`。退出后只移走本应用即可停用，历史和钥匙串条目会保留。默认关闭自动检查更新和登录启动。

## 开发者在 Mac 上重建

使用干净的源码目录和原生 arm64 终端。需要 Xcode Command Line Tools、近期的 macOS SDK、Python 3.9+、Node.js 24 和 npm、Rust stable 及 aarch64-apple-darwin 工具链。首次构建需要联网拉取依赖。进入含有 package.json 的 Voconly 目录后运行以下命令。

```bash
bash build-release-mac.sh
```

脚本使用固定的 pnpm 9.15.9 和锁文件，运行前端、录音流程、输入与更新器测试、本机打包、临时签名、codesign 与 hdiutil 验证。成功后在 `src-tauri/target/mac-builds/` 的新子目录生成本机 DMG 和校验文件。本地脚本不安装、不上传。

仓库的 Mac 发布流程只在手动运行，或 main 分支提交信息明确包含 `[macos-release]` 时执行。它重复测试和原生构建，校验资源与签名后发布带校验文件的 DMG 和 ZIP 测试版。现有版本与附件不会被覆盖。ChatGPT 桌面版的实际自动粘贴需要安装后复测。

## 真机验收

- 验证下载包、首次启动、权限拒绝和重新授权，重启应用后检查权限及配置是否保留。
- 使用非敏感短句验证两套按键、Esc 取消、快速连续两次录音和原文切换。确认队列顺序且没有重复粘贴。
- 在文本编辑和浏览器中分别验证自动粘贴。停止录音后切换到另一个输入框，确认没有误贴，能找回结果。
- 分别检查转写 API、Codex、u:ai 钥匙串保存与重开，断网时应有错误提示。检查更新时不应收到 Windows 安装程序。
- 正式同步前再回归 Windows 录音和安装流程。Windows 自动学习手动修正的功能尚未迁移至 Mac。
