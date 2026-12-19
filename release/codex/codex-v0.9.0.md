# Voconly 0.9.0 · 智能润色

运行 **Voconly_0.9.0_x64-setup.exe** 直接更新。原来的模型、快捷键和词典会保留。

## 试用方法

打开 **AI 服务 → 智能润色**，使用内置的「轻度润色」快捷键。开关默认关闭。

- 说「那你继续推进吧。」这类简短、完整的中文句子。转写符合规则时，直接输入原文，省去一次润色请求。
- 说「先别把 GeoData 的作业发给学生啊，周二交 proposal，周五交 final，每组 3 个人。」这类话仍交给当前模型润色。软件会检查星期、数字、英文、部分否定词和已启用的词典条目。发现异常时保留原文。
- 不想等模型时，点击悬浮窗中的 **用原文**。即使智能开关关闭，内置轻度润色也可以使用这个按钮。已发送的请求可能仍在服务端运行，本地只处理一次输入。

自动判断适用于 Windows 标准版的简体中文听写，也支持中英混排内容的核对。判断规则可能误判，重要信息仍请核对。语音识别仍按原配置运行。自定义提示词、翻译和文件转录不变。

本版也修复了保存设置后录音提示音可能重置的问题。日志中搜索 `[SmartPolish]` 可区分短句直出、采用润色、手动使用原文和内容保护。新增判断日志不包含听写正文。

## English

Install **Voconly_0.9.0_x64-setup.exe** over your current version. Enable **AI Services → Smart polish** to try local short-phrase routing and checks on the model output for Chinese Light Polish dictation. It defaults to off. Choose **Use original** during a built-in light edit to stop waiting for that result. This cannot recall requests already sent. Custom prompts, translation and file jobs keep their existing behavior.
