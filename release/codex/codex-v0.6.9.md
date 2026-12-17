# Voconly Personal for Windows 0.6.9

运行 `Voconly_0.6.9_x64-setup.exe` 升级。原有转写、润色、词典和快捷键设置保留。实时模式默认关闭。

## 用同一句话对比两种转写

1. 如果想减少按键后等待麦克风的时间，在首页打开「快速录音（本次运行）」。等到「麦克风已就绪」再录。这个开关会占用麦克风，待机音频会被丢弃，空闲 15 分钟后自动释放。
2. 先保持普通转写，按原来的快捷键说一句话，停止后看文字何时出现。
3. 在左侧「语音识别」勾选「边说边转写（实验性）」并保存。用同一快捷键再说一次。回到这一页点「刷新结果」，可以看到本次运行中最近一次实时尝试的结果和分段结束后的等待时间。长录音显示最近一段。
4. 比较纯识别时，两轮都用「不润色」快捷键。再用平时的轻度润色测一次。「设置 → 系统 → 最近一次录音诊断」可复制计时。日志会分别记录收到首批录音数据、语音识别、润色和输入的耗时。

## 实时模式的范围与费用

- 需 OpenAI 官方地址和有权限的 API Key。检测到说话后，按段将音频及启用的词典提示发给 OpenAI 的 `gpt-live-transcribe`。取消无法撤回已发送的数据。实时服务按 API 计费，速度和识别质量可能变化。
- 仅最终确认的文字参与润色和输入，实时中间稿不会直接粘贴。文件转写和手动补转仍使用原转写模型。u:ai 和 Codex 润色设置不变，短句仍由当前快捷键决定是否润色。
- 一段语音提交前连接失败或准备超时，会用原接口转写完整片段，可能额外计费。已提交却未收到匹配结果时会保留缺失片段供手动补转，避免自动重复提交。待补音频仅暂存在内存中，退出前请完成补转。

## 普通模式也生效的改进

- 复用语音识别的 HTTP 连接，停录后收到识别结果立即处理。文字输入和浮窗退出动画同时进行。
- 提交最后一段前先收齐已排队的麦克风数据和重采样尾音。停录异常时不再读取上一份文本。
- 新增的计时记录不含听写正文、音频或 API Key。

## Windows x64

Run the installer to upgrade. **Transcribe while speaking (experimental)** is off by default. In Speech Recognition, enable it and save, dictate a sentence, then refresh the result. Compare with the same shortcut and editing mode. Quick recording is a separate, session-only microphone standby option.

Live dictation requires an eligible OpenAI API key and the official endpoint. Speech and enabled vocabulary hints go to gpt-live-transcribe during recording. Cancellation cannot recall sent data. API charges apply. A failure before commit may add the cost of regular transcription. After commit, missing results require manual recovery. Retry before quitting. Only final text is delivered. Your regular file transcription, editing provider and shortcuts are unchanged.

Both modes now include pending audio at Stop and overlap delivery with the overlay animation. Regular transcription reuses HTTP connections.
