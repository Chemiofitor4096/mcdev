# MCDev 0.1.0 实现与验证

## 进程关系

~~~text
桌面小窗 ─┐
CLI ─────┼── 本地 IPC ── mcdev service run ── 每轮独立 runner ── Gradle Wrapper ── 游戏
MCP ─────┘                 │                      │
                         SQLite              console.log、exit.json
~~~

Windows 上运行服务与调用方通过命名管道交换带长度的 JSON，拒绝远程客户端。Unix 使用本机 Unix socket。一个数据目录同时只有一个运行服务，写操作串行化。桌面角色是应用内协同标记，不能防御同一用户下主动伪造请求的本机程序。只在受信任的个人开发机和可控的本地数据目录使用。

短命令发送请求后立即返回。Windows 启动子进程前处理继承的标准句柄，避免读取 stdout 的父进程等待长期运行的服务。runner 先等待启动消息，服务将其放进本轮命名 Job Object 后才发送任务。runner 也持有 Job 句柄，服务意外退出后可以按本轮 ID 恢复控制。停止默认请求对应进程组的 GLFW 或 LWJGL 窗口关闭。服务端尝试向任务 stdin 发送 stop。强停只操作这一轮的进程组。没有任何全局终止 Java 或 Gradle 的逻辑。

Gradle 从识别到的根目录运行，任务名由项目提供的目标列表校验，参数先于任务名。使用 --no-daemon 降低已有共享 Daemon 对进程归属的影响。Gradle 仍可创建一次性 JVM。外部宿主若自行管理并结束其完整进程树，建议独立启动桌面端再连接。多份便携目录、不同 MCDEV_HOME、原 Starter、IDE 各自独立，不能跨这些边界保证互斥。

## 数据与判定

- 项目 ID 来自规范化目录。源码指纹来自常见源码、资源、Wrapper 与构建文件的路径和字节。不会执行 git 或修改用户文件。非标准目录、软链接、构建时修改、外部依赖和全局缓存不在完整性保证范围。
- 任务首次创建可为 pending。一个兼容客户端启动后建立绑定，记录新的 attempt。重试保留旧轮次。提交检查清单版本、实例工程、源码版本和每项结果。skip 会得到 partial。人工意见独立于运行结论。CLI 代录来源为 relayed。
- 每轮日志独立，状态写入 SQLite。runner 以临时文件和重命名写入退出回执。控制台默认保留原始字节，读取使用 UTF-8 并回退 GBK。界面和查询对常见凭据形式作有限遮蔽，不能保证所有私密内容都被识别。
- 游戏目录优先使用识别到的静态配置，否则尝试 run 和 runs 下的常用目录。结束时按文件修改时间关联日志、崩溃报告与截图，单轮归档上限 32 个文件、48 MiB。路径规则无法识别所有自定义目录。手动上传的图片每张最多 16 MiB，每次提交最多四张。不会对外发送这些材料。
- 客户端状态 starting → ready → exited。ready 是日志推断，非图像识别。短任务 running → exited 后才产生结论。记录丢失时允许 unknown。服务和命令每次只对本地同一数据目录生效。
- 当前发布面向 Windows。Unix 的进程组回收和重启后只读恢复仍需真机验证。持久化使用本地路径，迁移机器可能要重新选择工程。没有自动删除历史记录的保留策略。

## 手工实测

独立的 NeoForge 21.1.268、Minecraft 1.21.1、ModDevGradle 2.0.151、JDK 21 样例放在有空格和中文的路径。真实运行采用 Gradle Wrapper 8.14.8。用例 3 项必测、1 项可选。每轮都通过 MCDev 启动，使用现有依赖缓存。

| 场景 | Gradle 退出码 | MCDev 等待命令退出码 | verdict |
|---|---:|---:|---|
| 全部成功 | 0 | 0 | passed |
| 可选项失败 | 0 | 5 | warning |
| 两项必测失败，内层游戏退出码为 2 | 1 | 2 | failed |
| 无匹配命名空间 | 0 | 4 | no_tests |

[脱敏日志片段](../crates/core/tests/fixtures/gametest.json)用于判定回归测试。没有包含用户工程、游戏资产、用户路径或账户信息。

真实客户端实验通过小窗把两份同版本验收清单绑定到同一局。客户端样例内部派发按钮点击并截图，UI 自动回归分别提交通过和失败，独立 CLI 读取反馈与失败日志。对测试服务做中断后，新服务恢复同一实例，随后由桌面请求正常退出。接管期间 CLI 停止被拒绝。样例中的自动点击属于测试 Mod，MCDev 本体没有自动操作任意 GUI 的能力。

## 开发检查

~~~powershell
Push-Location apps/desktop
npm ci
npm test
npm run build
Pop-Location
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
~~~

标准 Rust 集成测试使用临时目录、测试包装器和隔离数据目录，避免启动真实游戏。覆盖同工程互斥、跨工程隔离、客户端就绪、超时、日志分页、测试判定、清单延期和批量绑定、版本差异、修改冲突、反馈持久化及归档。桌面开发模式先运行 npm run dev，再用同目录已有 CLI 的 cargo run -p mcdev-desktop --no-default-features 启动。
