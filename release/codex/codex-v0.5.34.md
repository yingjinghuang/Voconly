# Voconly Codex for Windows 0.5.34

这是 yingjinghuang/Voconly 的 Windows Codex 分支安装包，基于 0.5.33 的 ChatGPT/Codex 润色版本继续迭代。

## 本版重点：API 语音识别 + 长语音完整性

### 1. 新增 API 语音识别入口

“语音模型配置”中新增 **API 语音识别**：

- 本地 ASR 仍然保留，默认行为不变。
- 可单独开启 API ASR；开启后无需下载或加载本地语音识别模型。
- 默认 API 地址为 `https://api.openai.com/v1`，默认转写模型为 `gpt-transcribe`。
- 支持修改 API URL、转写模型和 API Key。
- 支持兼容 `/audio/transcriptions` 的自定义服务。
- 麦克风语音输入和音频文件转写使用同一套 API / Local ASR 选择。
- 首页会显示当前使用的 `API · <model>` 状态。

API ASR 与 Codex 文本润色是两条独立链路：可以使用 API 做语音识别，同时继续使用已登录的 ChatGPT/Codex 账号做文本润色。

### 2. 修复长录音后半段缺失

旧的分段识别队列在识别速度落后于录音速度时可能积压：

- 队列压力下可能淘汰尚未提交的任务；
- 停止录音后最多只等待 10 秒；
- 长录音因此可能出现尾部缺失、后半段没有进入最终文本等问题。

0.5.34 调整为：

- **Final 分段不可被队列淘汰**；只有实时预览用的 Partial 可以丢弃或合并。
- Final 结果优先于 Partial 处理。
- 同一分段的 Final 会取代旧的 Partial。
- 停止录音后的 Final drain safety ceiling 从 10 秒提高到 300 秒，避免慢 ASR 时静默丢掉尾部。
- 保留 0.5.33 对非流式 batch ASR 的优化，不再反复提交越来越长的 Partial 任务。

目标是：实时预览可以为了性能退让，但最终送入 Codex / 输入框 / 历史记录的文本不能因为后台识别积压而缺段。

### 3. Codex 润色保持不变

- 继续通过本机 Codex app-server 使用 ChatGPT 登录状态。
- ChatGPT-plan 用户的 Codex 润色不需要额外填写 OpenAI API Key。
- 本版继续运行 Codex protocol/process tests，确保新增 ASR 能力不会破坏已有润色链路。

## 关于“直接用 Codex 订阅做语音识别”

Codex app-server 已出现实验性的 realtime voice/transcript 协议，因此技术上已经存在直接复用 ChatGPT/Codex 登录态做语音转写的路径。

但该接口目前仍属于 experimental 能力。本版先把稳定的 API ASR 作为可用入口，没有把实验性 Codex realtime transcription 设为正式 ASR provider。后续可以单独增加 “Codex ASR (Experimental)” 模式。

## 验证

发布流程会执行：

- Windows Rust release build（locked dependencies）
- Codex protocol / process handling tests
- Tauri Windows installer build
- installer checksum 与 source commit 校验

API ASR 的真实远程请求仍需要用户自己的 API Key 或兼容 endpoint 才能进行端到端测试。

## 下载与安装

下载 Assets 中的 **Voconly_0.5.34_x64-setup.exe**，退出正在运行的 Voconly 后安装。

安装完成后，请在“关于”页面核对版本为 **0.5.34**。
