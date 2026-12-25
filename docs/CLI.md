# MCDev 命令与验收约定

命令示例假设 mcdev 已在 PATH 中，当前目录是模组工程。便携版用户可将 mcdev 换成可执行文件的完整路径，并传入 `-p <工程目录>`。PowerShell 中使用 `& 'D:\MCDev\mcdev.exe' -p 'D:\Mods\MyMod' status --json`。工程目录可以是聚合工程下的子模块。文件参数相对于调用命令时的工作目录。

## 基本流程

~~~powershell
mcdev projects scan .
mcdev projects add .
mcdev inspect --json
mcdev doctor --json
mcdev config --java-home 'D:\Java\jdk-21'
mcdev config --auto-java
mcdev config --offline true
mcdev config --offline false
mcdev build --wait --json
mcdev test gametest --wait --timeout 300 --json
mcdev launch client --json
mcdev status --json
mcdev logs --errors --tail 80 --json
mcdev history --limit 20 --json
~~~

- `projects scan` 只读探测目录和显式声明的子模块。`projects add` 登记扫描结果。`inspect` 会登记当前项目并更新画像，不执行 Gradle。`projects forget` 只移除当前项目的目录条目，保留历史数据。活动或待验收项目不能被移除。
- `doctor` 列出扫描到的 JDK 与源码指纹。项目配置可以指定 JDK，同时设置 JAVA_HOME 和 Gradle JVM 属性。恢复自动模式后由环境和工程自身决定实际版本。服务继承启动时的环境，环境变量变更后可以在空闲时重启服务。
- `launch` 接受识别出的任务全名或 client、server、gametest、data、build 短名。多条同类任务必须选择完整路径。默认快速返回。自定义任务以工程画像为准。未识别的任务不能自由透传。
- `launch --wait` 等客户端或服务端就绪，短任务等结束。`wait --exit` 和 `result --wait` 等退出。等待超时只结束等待。进程提前退出时检查 state、readyAt 和 conclusion，正常退出也无法证明已到主菜单。
- `stop` 请求客户端窗口关闭或向开发服务端发送 stop。服务端能否收到命令取决于 Gradle 任务是否转发 stdin。`restart` 等旧实例结束后再启动。`stop --force` 强制终止本轮进程组，可能导致存档损坏。先让人明确确认。真人接管期间 CLI 不能停止或重启。
- `logs` 默认读取最近的行。带 `--cursor 0` 从头读取。后续使用同一实例、同一筛选条件和上次返回的 nextCursor。游标是字节偏移。每页最多 500 行，默认尾读最多扫描 2 MiB。长行可能截断。人和 AI 看到同一轮的脱敏控制台记录，原始日志只保存在本机。
- `gui` 打开同目录的桌面程序。`service start|status|stop` 管理本地服务。服务有任务时拒绝退出。关闭命令、结束 MCP 连接、关闭小窗都不会主动停止游戏。

~~~powershell
$launch = mcdev launch client --json | ConvertFrom-Json
mcdev wait --launch-id $launch.id --timeout 90 --json
$page = mcdev logs --launch-id $launch.id --cursor 0 --tail 50 --json | ConvertFrom-Json
mcdev logs --launch-id $launch.id --cursor $page.nextCursor --json
mcdev result --launch-id $launch.id --json
~~~

## 异步验收

提交前准备一个 UTF-8 JSON 文件。goal 最多 200 字，一份清单容纳 1 到 8 项。id 必须唯一，最多 64 字。how 是实际操作，expect 是可观察到的判据，两者各最多 500 字。

~~~json
{
  "goal": "检查能量槽的显示",
  "items": [
    {"id":"bar","how":"将电池放入机器，等待 5 秒","expect":"能量条向右增长，悬停显示当前值和上限"}
  ]
}
~~~

~~~powershell
$task = mcdev verify create --file plan.json --json | ConvertFrom-Json
mcdev verify list --pending --json
mcdev verify status $task.id --json
mcdev verify start $task.id --batch --json
mcdev verify wait $task.id --timeout 60 --json
mcdev verify feedback --json
~~~

1. `verify create` 立即返回。没有启动游戏时清单为 pending。若同工程的同版本客户端正在运行，清单自动绑定该实例。使用 `--defer` 强制延期。传入 `--launch-id` 时严格匹配，不会自动改绑其他实例。文件参数 `-` 从标准输入读取。
2. 真人可以从桌面开始验收。也可以用 `verify start`。可选 `--batch` 将同一工程、同一指纹下的其他 pending 清单一起绑定。批量只共享游戏，结论逐份提交。当前实际源码必须匹配。若代码已改动，请核对后重新安排。
3. bound 表示已有对应客户端轮次。游戏退出后仍可回看并提交，未作判断的项目不会自动通过。全部填写才能提交。任一 fail 得到 failed，有 skip 且没有 fail 得到 partial，全部 pass 才是 passed。
4. `verify feedback` 返回含有已提交轮次的记录，查看 attempts 中的来源、版本、备注、截图路径和失败时截取的日志。CLI 代录只允许记录真人已经明确给出的结果。桌面直接提交标为 desktop，代录标为 relayed。不要把自动测试当成人类意见。
5. `verify requeue` 明确切换到当前源码，保留以前的轮次。`verify cancel` 结束清单且不影响进程。上述操作与 submit 必须带最近读到的 version，陈旧版本被拒绝。源码指纹覆盖常见源码、资源、Gradle 脚本与 Wrapper，不保证第三方缓存、外部依赖和自定义生成逻辑相同。

~~~powershell
$v = mcdev verify status $task.id --json | ConvertFrom-Json
mcdev verify submit $v.id --version $v.version --file answers.json
$v = mcdev verify status $task.id --json | ConvertFrom-Json
mcdev verify requeue $v.id --version $v.version
~~~

答案文件为数组，例如 `[{"id":"bar","status":"fail","note":"充满后数字超出右边框"}]`。

## 返回值

| 命令退出码 | 含义 |
|---:|---|
| 0 | 请求成功，或有明确通过证据，或常驻程序已正常退出 |
| 1 | 本地服务、项目、输入或绑定错误 |
| 2 | 失败、启动异常、被停止，或 Clap 命令语法错误 |
| 3 | 等待超时，后台任务不受影响 |
| 4 | 缺少记录、尚未形成结论、无用例或证据不足 |
| 5 | 有可选项失败或部分人工检查跳过 |

领域退出码适用于 analyze、result、wait 和带等待的执行命令。普通 status、history、verify status 等查询返回 0 仅表示查询成功。服务业务错误在 JSON 模式为 `{"ok":false,"error":"…"}`。语法错误由命令行解析器写入 stderr。Gradle 退出码保存在 gradleExit，GameTest 内层退出码只在有证据时保存在 conclusion.gameExit。复核一份既有日志可用 `mcdev analyze console.log --kind gametest --exit-code 0 --json`。

## 可选 MCP

使用 stdio 将服务器固定到一个受信任工程。配置由宿主读取，下面是一种常见 JSON 格式。MCDev 不自动编辑 Agent 的配置。

~~~json
{
  "mcpServers": {
    "mcdev": {
      "command": "D:\\MCDev\\mcdev.exe",
      "args": ["-p", "D:\\Mods\\MyMod", "mcp"]
    }
  }
}
~~~

提供 mc_inspect、mc_launch、mc_status、mc_logs、mc_stop、mc_verify_create、mc_verify。工具不接受任意工程路径、Shell、强停或真人反馈提交。mc_status 包含运行结论。支持 [MCP stdio](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports) 的基本初始化、ping、工具发现与调用，当前采用串行处理。
