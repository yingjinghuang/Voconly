# Voconly Personal for Windows 0.6.5

## 在软件里对比润色速度

1. 下载并运行 `Voconly_0.6.5_x64-setup.exe`。打开「AI 服务」，点击 Codex 右侧的「编辑」铅笔，等模型列表加载完成。
2. 展开「对比模型和上下文」。中文界面默认用固定的 72 字中文段落，点击「开始对比（2 次请求）」即可比较当前模型在精简上下文和 0.6.4 原始上下文下的耗时。
3. 想比较模型时，在对比区再勾选一个可用模型，保留原始上下文选项并勾选「交替测试 3 轮」。点「开始对比（12 次请求）」，等待表格显示各组合的成功次数和中位耗时。测试使用 Codex 额度，可在当前请求完成后停止。
4. 点「复制测试结果」即可分享每次请求的模型、上下文、耗时或错误类别。关闭窗口前复制即可，无需保存配置。测试不会切换日常模型，也不会发送个人口述内容。

首页的「测试润色」仍用于快速检查。默认日志级别会自动写入诊断行。可从「设置 → 系统 → 日志目录 → 打开目录」找到 `voconly.log`，搜索 `[Codex] probe` 查看测试，搜索 `[Codex] polish` 查看实际润色。分享其他日志前请检查隐私信息。

## 其他改进

- 对不超过 300 字的实时轻度润色精简 Codex 上下文，保留原有模型和 12 秒时限。耗时改善取决于模型、网络和服务状态。
- 实时语音识别遇到 HTTP 502、503、504 时，在服务允许短暂重试的情况下，仅自动重试失败片段一次。若仍有缺段，暂停自动润色和粘贴，标记缺失位置。点「重试缺失片段」可用当前识别服务补转，核对后可复制或保存到历史记录。失败音频只暂存在内存中，丢弃或退出后无法恢复。
- 修正日志级别对应关系，扩大日志保留容量。Codex 诊断行增加模型、上下文、结果和文字长度。

## Windows x64

Run `Voconly_0.6.5_x64-setup.exe`. Under AI Services, click the edit pencil next to Codex and expand **Compare models and context**. The first comparison uses two requests for the selected model. Choose a second model, both contexts and three rounds for a 12-request comparison. The English UI defaults to the short English sample. Select the Chinese paragraph for the longer punctuation test. Each request uses Codex allowance. **Copy test results** shares timings and error categories without changing your model or sending your dictation.

Short live edits use a smaller Codex context. The default log level retains model and timing diagnostics. Transient cloud speech recognition errors can trigger one short retry. Incomplete transcripts are held for review before polishing or pasting. Retry any gaps before quitting, as failed audio is kept only in memory.
