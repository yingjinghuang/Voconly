# Voconly Personal for Windows 0.6.10

运行 `Voconly_0.6.10_x64-setup.exe` 升级。保留现有转写、润色服务、模型、快捷键和自定义提示词。

## 中文轻度润色

- 中文内置指令从 826 字符精简到 262 字符。数量和年份可以转成数字，星期、惯用语和专名保留中文。保留否定、语气、条件和中英混排。
- 原文是「周二交 proposal，周五交 final，每组三个人」时，即使模型返回「周2、周5」，软件也能在本地恢复「周二、周五」，保留「每组3个人」。只有星期的数量、顺序、前缀和数值都一致才修正写法，日期错位或缺失时不猜测。不会为此多调用一次模型。
- 只有与旧版内置提示词完全匹配的已保存预设才会更新。自定义提示词保持原样。短句仍按所选场景处理。
- 延长 u:ai 空闲连接的复用时间，浮窗状态更新和润色请求可以同时进行。实际耗时仍取决于网络和服务。
- 修复 0.6.9 的历史记录问题。新录音分别保留识别原文和润色稿，供对照和词典学习。无法从旧记录中还原已被覆盖的原文。

## 对比测试 v2

在「AI 服务 → 对比 u:ai 和 Codex」使用原来的三条固定样例。需要先保存 u:ai 配置。

- 点击「只测 u:ai」发起 3 次请求，无需启动 Codex。
- 点击「加载 Codex 模型」并选 1 或 2 个模型，随后点击「开始对比」，共 6 或 9 次请求。各服务按实际请求消耗额度。
- 结果区显示返回次数、中位数、本地修正条数和待核对条数。可展开查看修正前的回复。核对标记只检查关键词、数字和先后顺序，无法评判全部语义。
- 「复制结果」包括固定样例的回复与计时。第四列只列出服务实际报告的模型名，缺失时显示 —。Codex 记录进程就绪、会话准备、首段文字和重试次数，u:ai 记录收到 HTTP 响应头的等待时间。各时间点从请求起算，不应相加。u:ai 的非流式响应头耗时可能包含生成时间。
- 不会向测试发送你的录音、历史记录、个人提示词或词典。测试不会切换常用模型。

## Windows x64

Run the installer to upgrade. Shorter built-in light prompts distinguish quantities from Chinese weekdays. A local spelling check restores matching weekday names without another model call. Custom prompts and provider settings stay intact. New history entries again keep the original transcription separate from the edited text.

Under AI Services, run the three fixed samples with u:ai alone, or load Codex models for six or nine requests. Each request counts toward service usage. Version 2 separates original replies, local corrections and review flags. Copied results include timing milestones and only show resolved model names when reported by a service.
