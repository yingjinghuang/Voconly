# Voconly Personal for Windows 0.6.11

下载并运行 **Voconly_0.6.11_x64-setup.exe** 即可升级。原有场景、模型、提示词和凭据继续使用。

## 润色服务

- 在「AI 服务」点击「本地 Codex」或「u:ai API」切换已配置的服务。点击铅笔可修改模型。其他 API 服务收在下方的折叠菜单里。
- 移除首页试跑、固定样例、模型测速和对照测试。配置时仍会检查登录、获取可用模型。保存时不发送样例，不消耗额外的润色请求。
- 长短文本共用精简的 Codex 编辑指令。减少与口述无关的工作区、技能和工具信息，固定词典与别名顺序，便于服务端复用相同的请求前缀。每次口述仍使用独立的临时会话。不会修改个人 Codex 配置。
- 保留原文回退及实际请求的耗时和用量日志。缓存是否命中、响应速度取决于本机 Codex 版本和服务端。

## 版本更新

- 两个「关于」入口现在显示同一页，提供维护者、项目仓库和本分支的下载链接，保留原作者与 MIT 许可署名。
- 启动后及每 6 小时检查一次 GitHub 发布信息。发现更高且已有完整 Windows 安装包的正式版时，主页旁显示「有更新」，主页显示版本号和「查看并下载」按钮。由你决定何时下载安装。
- 在「设置 → 系统」可关闭自动检查。在「关于」可随时手动检查。网络不可用时不会误报已是最新版。

## English

Choose Local Codex or u:ai API in AI Services. Click a configured card to switch, or use the pencil to change models. Other API services remain accessible. Saving no longer runs a sample. Dictation uses a smaller, consistent Codex context and a separate temporary thread each time.

Home now shows new stable Windows versions published by this fork. Review the release and install it manually. Manage automatic checks in Settings → System, or check manually in About.
