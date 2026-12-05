# Voconly Codex for Windows 0.5.36

这是 0.5.35 的错误反馈修复版。重点解决：API 语音识别配置无效时，录音结束后没有文字、也没有任何提示，看起来像“直接消失”。

## 修复：API ASR 失败不再静默

此前后端已经会产生 `streaming-error`，但浮窗只读取了可能存在的残留文字，并没有把错误状态显示出来；主窗口也只处理了本地模型的内存不足错误。

0.5.36 现在会：

- API / ASR 请求失败时，浮窗明确显示 **“语音识别失败”**。
- 错误浮窗至少保留约 5 秒，不会被正常的录音结束清理流程立刻隐藏。
- 主窗口打开时，同时显示后端返回的错误摘要，便于排查具体原因。
- 对连续分段产生的重复失败提示做限频，避免长录音刷出大量 Toast。
- 内部 ASR service 不可用时也会明确报错，不再返回空文字后静默结束。

## 错误原因分类

浮窗会根据后端错误自动区分：

- API Key 无效 / 401 / 403
- 额度不足、限流 / 429
- 网络连接失败、DNS、TLS / certificate
- 请求超时
- Endpoint、模型不存在 / 404
- 请求格式不兼容 / 400
- 返回 JSON 不符合 `/audio/transcriptions` 预期
- 其他 API / ASR 错误

主窗口 Toast 仍保留具体错误摘要，例如 HTTP 状态码与 API 返回的信息。

## 保留 0.5.35 功能

- API 语音识别入口
- Local / API ASR 确定性路由
- `gpt-transcribe` 默认配置
- 长录音 Final segment 不丢失
- Codex / ChatGPT 登录态文本润色
- Windows Codex protocol/process tests

## 下载与安装

下载 Assets 中的 **Voconly_0.5.36_x64-setup.exe**。

退出正在运行的 Voconly 后安装；安装后在“关于”页面确认版本为 **0.5.36**。

## 验证建议

可以故意填一个错误 API Key 测试：录一小句并停止后，应明确看到“语音识别失败（API Key 无效或未授权）”，而不是浮窗直接消失。
