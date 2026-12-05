# Voconly Codex for Windows 0.5.33

这是 yingjinghuang/Voconly 的 Windows Codex 分支安装包，基于上游 Voconly。

## 本版重点：降低本地 ASR 结束等待

针对 Qwen3-ASR 等非流式 batch 模型，旧逻辑会在录音过程中约每 250ms 提交一次越来越长的 Partial 识别任务。由于实际只有一个 ASR worker，这些旧任务会占用同一个 Session，导致停止录音后 Final 识别排队，体感可能接近代码中的 10 秒等待上限。

0.5.33 调整为：

- 非流式 batch 模型不再每 250ms 重跑整段 Partial ASR。
- 保留 VAD 停顿后的 Final 识别。
- 保留停止录音时的 Final 识别。
- Codex 润色流程保持 0.5.32 的后台进程、超时恢复和错误提示逻辑。

这会减少边说边逐字预览，但目标是显著缩短“说完 -> 识别文字出现 -> Codex 润色”的等待时间。

## 下载与安装

下载 Assets 中的 **Voconly_0.5.33_x64-setup.exe**，退出正在运行的 Voconly 后安装。

安装完成后，在“关于”页面核对版本为 **0.5.33**。

## 测试建议

请使用与 0.5.32 相同的 Qwen3-ASR 模型，说同样长度的一句中文或中英混合语句，对比停止录音后“语音识别中”的持续时间。

如果仍接近 10 秒，则主要瓶颈就是 Qwen3-ASR 1.7B 本身的推理速度；下一步应比较 Q5_K_M、SenseVoice Small 或真正流式的 ASR 模型。

## 版本与更新说明

这是独立 fork 的 Windows 发行版，不是上游作者的正式发行版。继续使用 Codex 功能时，请从本仓库 Releases 下载新版安装包。
