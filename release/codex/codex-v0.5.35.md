# Voconly Codex for Windows 0.5.35

这是本轮 Voconly 迭代的最终 Windows Codex 版本。它包含 0.5.34 的 API 语音识别与长录音修复，并补上 API provider 路由优先级修正。

## 新增：API 语音识别

“语音模型配置”中新增 **API 语音识别**入口：

- 本地 ASR 完整保留。
- 开启 API ASR 后，无需下载或加载本地语音识别模型。
- 默认 API 地址：`https://api.openai.com/v1`
- 默认模型：`gpt-transcribe`
- 可配置 API URL、转写模型和 API Key。
- 支持兼容 `/audio/transcriptions` 的自定义服务。
- 麦克风语音输入和音频文件转写共用同一个 API / Local ASR 选择。
- 首页会显示 `API · <model>` 状态。

API ASR 与 Codex 文本润色互相独立，因此可以：

**API 做语音识别 → 已登录的 ChatGPT/Codex 账号做文本润色**

Codex 润色仍然不要求额外的 OpenAI API Key。

## 修复：API 模式一定优先于本地 ASR

如果电脑里已经有一个支持 native streaming 的本地 ASR，旧的录音启动逻辑会做本地模型能力探测。

0.5.35 明确规定：

- API ASR 开启时跳过所有本地 streaming capability 探测。
- 不创建本地 StreamRouter。
- 即使本地已有 streaming ASR，录音也不会偷偷回落到本地模型。

因此设置中的 API / Local 选择现在是确定性的。

## 修复：长语音后半段缺失

长录音中，识别速度可能落后于录音速度。旧逻辑存在两个风险：

- recognition queue 拥塞时可能淘汰尚未完成的任务；
- 停止录音后最多等待 10 秒，尾部 Final 可能还没处理完。

现在：

- **Final 分段不可淘汰**；只有 Partial 实时预览可以被合并或丢弃。
- Final 优先于 Partial 处理。
- 同一分段的 Final 会取代旧 Partial。
- 停止录音后的 Final drain safety ceiling 从 10 秒提高到 300 秒。
- 保留 0.5.33 已有的 batch ASR 优化，不再反复提交越来越长的 Partial 任务。

目标是：预览可以为了性能退让，**最终文本不能因为后台积压而少掉后半段**。

## Codex 订阅能否直接做 ASR？

Codex app-server 目前已经出现 experimental realtime voice / transcript 协议，因此技术上可以探索直接复用 ChatGPT/Codex 登录态做语音转写。

但它仍属于实验接口。本版没有把它作为稳定 ASR provider，而是先提供可靠、明确的 API ASR 入口。后续可以增加独立的 **Codex ASR (Experimental)** 模式，不影响现有稳定路径。

## 验证流程

本版本发布前会执行：

- locked Windows Rust release build
- Codex protocol / process handling tests
- Windows Tauri installer build
- installer checksum 校验
- exact source commit 校验

API ASR 的真实远程请求需要用户自己的 API Key 或兼容 endpoint。

## 下载与安装

下载 Assets 中的 **Voconly_0.5.35_x64-setup.exe**。

退出正在运行的 Voconly 后再安装；安装完成后请在“关于”页面确认版本为 **0.5.35**。
