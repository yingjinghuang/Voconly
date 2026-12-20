# Voconly — 本地 / API 语音识别 + 可选 Codex 或 API 润色

本仓库是 [xinkyle/Voconly](https://github.com/xinkyle/Voconly) 的长期维护 fork。
在保留 Voconly 本地优先语音输入能力的基础上，现在这一版已经形成了一套完整的正式链路：**本地 ASR 或 API ASR → 可选 Codex / 其他 LLM 润色 → 文字直接输入当前应用**。

> 当前主要支持平台：**Windows 10 / 11（x64）**
>
> **Mac 测试版 0.9.1** 适用于 Apple 芯片和 macOS 15 以上系统（含 15）。Personal 版仅使用 API 转写，可选本机 Codex 或 API 润色。见 [安装及本机打包说明](macOS-Installation-Guide.md)。

**[下载最新 Windows 安装包](https://github.com/yingjinghuang/Voconly/releases/latest)**

## 这一版增加了什么

当前主链路：

```text
麦克风 / 音频文件
        ↓
语音识别
  ├─ 本地 ASR
  │   Whisper / SenseVoice / Parakeet / Qwen-ASR
  └─ API ASR
      OpenAI-compatible /audio/transcriptions
      默认模型：gpt-transcribe
        ↓
可选文字处理
  ├─ Codex app-server（使用 ChatGPT 登录）
  ├─ Ollama / 本地 LLM
  └─ 其他已配置的 LLM Provider
        ↓
成品文字直接输入当前光标位置
```

本 fork 目前的主要扩展包括：

- **API 语音识别**：可配置 endpoint、模型、API Key 和超时时间。
- **确定性的 ASR 路由**：启用 API ASR 后，本地 streaming ASR 不会再悄悄接管。
- **首页持久 API 健康状态**：失败时记录错误类型、原始错误摘要、时间、模型和 endpoint。
- **Codex 文字润色**：通过常驻 `codex app-server` 使用 ChatGPT/Codex 登录态，不要求为“润色”这一步单独填写 API Key。
- **长语音可靠性**：Final segment 优先且不丢失，后台积压时允许牺牲 Partial 预览，但不牺牲最终文本。
- 独立、可追溯的 **Windows Release 流水线**：每个安装包都记录源 commit 并附带 SHA-256。

## 快速开始

1. 从 [Releases](https://github.com/yingjinghuang/Voconly/releases/latest) 下载最新的 **`Voconly_*_x64-setup.exe`**。
2. 选择语音识别方式：
   - **本地 ASR**：适合离线、本地优先场景。
   - **API ASR**：调用远程转写接口。默认 OpenAI-compatible 配置：
     - endpoint：`https://api.openai.com/v1`
     - 模型：`gpt-transcribe`
3. 可选配置文字润色：
   - **Codex**：登录 ChatGPT/Codex，使用 Codex app-server。
   - **u:ai API**（Windows）使用维也纳大学的 Client ID 和 Client Secret 连接并选择模型。其他 API 服务在折叠菜单内。
4. 为场景设置快捷键：按一次开始说话，再按一次结束。
5. 用「不润色」场景的快捷键结束录音即可直接输入原始转写。按 Esc 取消。

### Windows 安装与听写

0.9.0 的安装器会识别新装、升级和修复。运行新版安装包，确认版本和路径后点击「立即更新」。卸载时默认保留个人数据。Windows 高对比度模式下会沿用系统向导。

![Voconly 0.8.2 中文安装完成页](docs/setup-082-finish-zh.png)

Windows 标准包在转写完成后即可再次录音，无需等上一句润色或粘贴完成。Rust 按顺序处理最多 4 条任务，逐条核对录音开始时的输入窗口。转写有缺段时先等补转，润色失败时保留原文，无法确认输入时提供手动复制。请在退出前等任务结束，未完成的任务仅保存在内存中。

文件转录会先保存原文，再按设置进行 AI 处理。历史按页读取摘要，查看、复制、导出时读取全文。日志中的 `[Workflow]` 按阶段记录最近 100 次的 P50 和 P95，冷启动和热启动分别统计。

### 智能润色

在「AI 服务」中开启「智能润色」，使用默认的「轻度润色」快捷键即可。开关默认关闭。简体输出时，软件会在本地判断一部分清晰的中文短句，例如「那你继续推进吧。」。符合规则时直接使用转写原文，省去一次模型请求。语音识别仍使用你选择的服务。

包含数字、中英混排或停顿词的句子继续交给当前模型。软件会核对数值、星期、英文词、部分否定词和启用的词典条目。检测到异常时保留原文。规则可能误判，无法验证全部语义。繁体转换、翻译、自定义提示词和文件任务沿用原流程。

内置轻度润色还支持在悬浮窗点「用原文」。如果请求已经发出，这个操作只停止本机等待，服务端可能仍在处理。输入前仍会检查原窗口。日志里搜索 [SmartPolish] 可查看判断结果，local 表示短句直出，edited 表示采用模型结果，manual 表示手动使用原文，protected 表示触发内容保护。

### Windows 录音控制

从 0.7.0 开始，Windows 标准安装包由 Rust 处理快捷键和麦克风启停。等待麦克风启动时按下停止也会生效。语音识别、润色服务和快捷键配置沿用原有设置。若需临时切回旧版控制逻辑，从托盘完全退出，在启动 Voconly 的进程中设置环境变量 `VOCONLY_LEGACY_SHORTCUTS=1`。移除该变量后重新启动即可恢复。

## 本地 ASR 与 API ASR

| 能力 | 本地 ASR | API ASR |
|---|---|---|
| 音频是否离开设备 | 否 | 是，会发送到配置的 endpoint |
| 是否需要网络 | 否 | 是 |
| 是否产生独立 API 费用 | 否 | 取决于服务商 |
| 模型 | Whisper、SenseVoice、Parakeet、Qwen-ASR | OpenAI-compatible 转写模型 |
| 首页 API 健康诊断 | — | 有 |
| 适合 | 隐私 / 离线 | 远程模型速度或质量更合适的场景 |

启用 API ASR 后，它会明确优先于本地 ASR；此时不需要下载或加载本地语音模型。

## Codex 润色

Codex 是**语音识别之后的文字处理步骤**，和 ASR 是两层独立能力。

Voconly 会保持一个常驻的 `codex app-server`，复用用户现有的 ChatGPT/Codex 登录态。每次口述使用独立的临时 thread，避免不同语句共享上下文。

因此现在很推荐的一套组合就是：

```text
OpenAI API ASR（语音 → 原始文字）
        ↓
Codex / ChatGPT 登录态（原始文字 → 润色文字）
        ↓
当前应用
```

API ASR 使用的 OpenAI API Key，和 Codex 润色使用的 ChatGPT/Codex 登录，是两套独立凭据。

### 切换润色服务

在「AI 服务」中点击「本地 Codex」或「u:ai API」即可切换已配置的服务。点击铅笔修改模型。配置时检查登录并获取模型列表，保存时不发送测试文本。每次口述使用独立的临时会话。精简上下文只影响 Voconly 自己创建的 Codex 会话。

## Windows 更新

在「关于」中查看维护者、项目仓库、当前构建和下载地址。默认在启动后及每 6 小时检查一次本仓库的正式发布。新版本的完整安装包就绪后，主页显示「查看并下载」。打开发布页，下载并运行安装包即可升级。在「设置 → 系统」可关闭自动检查。

## API 异常诊断

API 语音识别失败后，首页会持续显示 **「API 语音识别异常」** 状态卡，记录：

- API Key / 认证错误；
- 额度不足 / 限流；
- 请求超时；
- 模型或 endpoint 不存在；
- 请求格式 / 接口不兼容；
- 网络 / TLS 错误；
- 后端原始错误摘要、发生时间、模型和 endpoint。

这个状态不会因为浮窗消失、按错快捷键或切换页面而丢失。下一次 API 转写成功后自动恢复正常，也可以手动清除。

## 隐私与计费边界

这一版同时支持本地和云端路径，因此隐私取决于你的配置：

- **本地 ASR**：音频留在本机。
- **API ASR**：音频会发送到你配置的转写 endpoint。
- **本地 LLM**：文字处理留在本机。
- **Codex / 云端 LLM**：识别后的文字会发送到对应服务。

ChatGPT/Codex 订阅与 OpenAI API 计费彼此独立。ChatGPT/Codex 登录正常，不代表 OpenAI API 自动拥有余额。

## 长语音处理

后台识别队列现在明确区分 Partial 和 Final：

- Final segment 不丢失，并优先处理；
- 系统积压时允许替换 / 丢弃旧 Partial；
- 停止录音后会等待剩余 Final，而不是沿用旧的短等待窗口。

设计原则是：**可以牺牲实时预览，但不能因为后台积压导致最终文字缺段。**

## 从源码构建

Windows：

```powershell
.\setup.ps1
.\start-dev.ps1
```

没有 Vulkan GPU 时：

```powershell
.\setup.ps1 -SkipVulkan
```

当前开发快照已归档原有自动化发布流程。Mac 在本机打包，具体步骤见上方指南。

发布说明见 [release/codex/README.md](release/codex/README.md)，整体架构见 [docs/FORK_ARCHITECTURE.md](docs/FORK_ARCHITECTURE.md)。

## 分支策略

- **`main`**：本 fork 的正式主分支，也是未来 Release 的唯一常规来源。
- 过去用于 API ASR / Codex 验证的实验与备份分支只保留历史用途，不再作为发布分支。

## 与上游的关系

本仓库仍然是 [xinkyle/Voconly](https://github.com/xinkyle/Voconly) 的 GitHub fork。上游提供原始 Voconly 与本地优先基础；本 fork 继续维护 API ASR、Codex 集成、错误诊断、长语音可靠性以及自己的 Windows Release 流程。

以后同步上游时，应当**审阅并选择性合并**，而不是直接覆盖本 fork 的 ASR 路由、诊断和发布逻辑。

## License 与署名

MIT License。

原始 Voconly 的版权与署名仍归上游项目及作者 Xing Yong。本仓库的 fork 扩展由 Yingjing Huang 与贡献者继续维护。

---

[English](README.md) · [最新 Release](https://github.com/yingjinghuang/Voconly/releases/latest) · [上游 Voconly](https://github.com/xinkyle/Voconly)
