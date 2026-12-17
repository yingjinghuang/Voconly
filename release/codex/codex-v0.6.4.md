# Voconly Personal for Windows 0.6.4

## Codex polishing and diagnostics

- Test the selected Codex model from Home or AI Services. Saving the Codex configuration checks a fixed sample using the local Codex runtime and the signed-in ChatGPT account. The test uses a small amount of your allowance. Starting dictation takes priority over a test.
- Live light polishing of up to 300 characters now has a 12-second limit. If it times out, Voconly keeps the original transcript and discards the incomplete reply. Longer text, custom scene prompts, translations, meeting notes and files retain the previous Codex timeout.
- Home shows the median time for successful short edits and the number of failures among the last 20 short requests per model in the current session. Sample tests are excluded. Your selected model stays the same.
- New diagnostic lines record elapsed times for local startup, account check, thread creation, request acceptance and first text. They include retry categories and token counts when supplied by Codex. The new timing lines omit dictated text and account identifiers.

## 中文说明

- 首页可直接「测试润色」。在「AI 服务」保存 Codex 配置时，会用所选模型处理一句固定样例。测试消耗少量 Codex 额度，日常听写不会额外发起测试。
- 300 字以内的实时轻度润色最多等待 12 秒。超时保留识别原文，丢弃未完成的回复。长文、场景自定义提示词、翻译、会议和文件处理沿用之前的 Codex 时限。
- 首页按模型统计本次启动以来最近 20 次短句润色的成功耗时中位数和失败次数，样例测试不计入统计。升级不会切换所选模型。
- 新增分阶段耗时、重试原因和可用的 Token 计数。新增计时行不记录口述内容或账号标识。

## Testing on Windows

Install the x64 setup file, use **Test polishing** once, then dictate several short sentences. To inspect a slow run, open **Settings → System → Log directory**. Look for `[Codex] polish` and `[Codex] probe` in `voconly.log`. Review the rest of the log for private information before sharing it.

安装后，先点一次「测试润色」，再正常听写几条短句。若有卡顿，可在「设置 → 系统 → 日志目录 → 打开目录」找到 `voconly.log`。排查时可只分享相关时段的 `[Codex] polish` 和 `[Codex] probe` 行，分享完整日志前请检查其他行中的隐私信息。
