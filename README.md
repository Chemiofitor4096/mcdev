# MCDev

Minecraft Java 版模组开发小窗。你可以让 AI 从命令行启动游戏，自己从桌面接管同一局，稍后再把验收意见交给另一个会话。

**0.1.3 预览版**　Windows x64 已实测 · Rust CLI · Tauri 2 · React · SQLite · 可选 MCP

<p>
  <img src="docs/images/run.png" width="345" alt="工程、启动与待验收清单" />
  <img src="docs/images/verify.png" width="345" alt="在原窗口展开验收详情" />
</p>

## 用一次启动完成两份验收

1. 打开 `mcdev-desktop.exe`，选择自己的 Gradle 模组工程。也可以直接把工程文件夹拖进窗口。
2. 在“工程设置”里复制当前工程的 Agent 命令。AI 可通过 `mcdev inspect --json` 查目标，调用 `mcdev test --wait --json` 运行已配置的 GameTest。
3. AI 用 `mcdev verify create --file plan.json --json` 提交检查清单后就可以退出。此时可以没有游戏实例。
4. 在启动区下方的“待验收”中点开一份清单。若同一工程有多份同版本清单，可以选“一并验收”。程序会启动或复用一个匹配的客户端。进入接管状态后，CLI 无法停止这一局。
5. 在游戏里体验改动，逐项选择通过、有问题或跳过。可附加备注和截图。提交后，下一次 Agent 会话可以运行 `mcdev verify feedback --json` 看反馈及失败时的日志。

[清单示例](examples/verification.json) · [完整 CLI 说明](docs/CLI.md) · [Agent Skill](skills/mcdev/SKILL.md) · [运行原理和验证记录](docs/Engineering.md)

工程名旁的调节图标用于配置当前工程的 JDK、Gradle 和 Agent 接入。标题栏齿轮管理全局偏好。点开清单、日志或历史时启动区会自动收起，按 Esc 可返回。

## 多工程 MCP

标题栏齿轮可复制全局 MCP 配置。用 mc_projects 查看已登记工程，通过 mc_project_select 选择，或用 mc_project_open 打开可信目录。每条连接独立选择工程，按调用传 projectId 也可以临时指定。仅限单个工程时请使用工程设置里的固定配置。[查看 11 个工具和配置示例](docs/CLI.md#可选-mcp)

## 从源码构建

Windows x64 构建环境需要 Rust stable MSVC、C++ Build Tools、Windows SDK、Node.js 24、npm 和 PowerShell 7。桌面运行需要 WebView2。先在仓库根执行下面的命令。

~~~powershell
./scripts/package.ps1
~~~

脚本依次安装锁定的前端依赖、运行测试、编译前端及 Rust，并在 `artifacts/` 写入便携版 ZIP 与 SHA-256 校验文件。将整个 ZIP 解压到可写目录，双击 `mcdev-desktop.exe`。两个 exe 和 portable.flag 需要放在一起。ZIP 不含 Java、游戏资产、依赖缓存、模组工程与存档。

如果只用 CLI，可以执行 `cargo build --locked -p mcdev`。在 PowerShell 中试运行以下命令。

~~~powershell
$mcdev = (Resolve-Path .\target\debug\mcdev.exe).Path
$project = 'D:\Mods\MyMod'
& $mcdev -p $project inspect --json
& $mcdev -p $project launch client --json
& $mcdev -p $project status --json
& $mcdev -p $project logs --tail 40 --json
~~~

工程须有自己的 Gradle Wrapper 和兼容 JDK。仅在可信工程中运行构建。MCDev 不代替玩家同意服务端 EULA，不安装游戏资源或辅助 Mod。

## 运行与证据

- **同一工程同时只运行一个实例。** CLI、桌面与 MCP 共用本地服务。关闭窗口会收进托盘。若宿主在结束会话时强制清理所有后代进程，先从桌面独立打开 MCDev。
- **就绪和测试通过分开表示。** 客户端按渲染或音频日志推测就绪，保留证据并观察两秒。是否成功进世界、界面是否符合预期仍需实际检查。
- **记录每一轮。** 运行 ID、源码指纹、控制台、测试结果、关联截图与反馈可在新会话中读取。检测到源码变化时会阻止绑定错误版本。点击重新安排会保留原轮次。
- **便携数据保存在程序旁。** 有 portable.flag 时数据放在 data，未使用便携标记时使用系统本地数据目录。可用 MCDEV_HOME 覆盖。不要公开分享包含真实工程记录、日志或截图的 data 目录。
- **自动化和人类判断分别保留。** 无测试、缺少证据和跳过项目都不会被显示为全通过。未提交的验收不能由程序自动补成通过。

## 当前边界

在 Windows 11 x64、NeoForge 1.21.1、Gradle 8.14.8、JDK 21 的隔离样例中验证了启动、停止、日志、异常重连、GameTest 和桌面验收。Forge、Fabric、Architectury 的工程识别使用夹具验证，尚未逐一真机启动。静态识别不能覆盖任意 Gradle 脚本。其他平台的进程适配尚未完成同等级验证。

当前支持已有工程。新工程生成、辅助 Mod、自动进世界、跨平台发布包和 DSH 连接模式留待后续版本。原 [Minecraft Dev Starter](https://github.com/Chemiofitor4096/minecraft-dev-starter) 仍独立维护。请避免同时用两个启动器运行同一工程。

MCDev 是独立开发工具，与 Mojang、Microsoft 没有关联，未获得官方认可。
