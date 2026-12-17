# Voconly Personal for Windows 0.6.6

## 维也纳大学 u:ai

下载并运行 `Voconly_0.6.6_x64-setup.exe`。升级后原来的服务选择保持不变。

1. 打开「AI 服务」，点击「u:ai」。
2. 在本机填写学校发放的 Client ID 和 Client Secret，点「连接并获取模型」。连接只读取可用模型列表。
3. 选择润色模型，点「保存并使用」。再次配置时，两项留空即可复用本机已保存的凭证。

凭证存放在当前用户的 Windows 凭据管理器中。无需填写网址或另装代理。启用后，实时润色和文件 AI 处理会把待处理文字、指令及已启用的词典发给学校的服务。请只处理适合发送给该服务的内容。语音识别配置保持不变。润色失败时保留口述原文，不会自动转给其他服务。日志中的 `[u:ai] polish` 记录耗时和结果，不包含凭证或口述文字。

## University of Vienna u:ai

Run `Voconly_0.6.6_x64-setup.exe`. Under **AI Services → u:ai**, enter the university API Client ID and Client Secret on your PC. Choose **Connect and load models**, select a model, then choose **Save and use**. Leave both fields blank to reuse the credentials stored in Windows Credential Manager.

Connecting only retrieves the available models. Once enabled, live editing and AI file processing send text, instructions and any enabled dictionary to the university service. Speech recognition settings stay unchanged. Failed edits retain the original dictation without automatic forwarding to another provider. Codex remains available.
