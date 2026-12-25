# MCDev 开发说明

MCDev 是独立的 Rust + Tauri 2 桌面工具。旧版 DSH 插件 minecraft-dev-starter 在另一个仓库，迁移时保留行为和回归用例，不依赖其运行环境。

## 项目边界

- crates/core 管理工程识别、Wrapper 运行、日志、SQLite 与验收规则。crates/cli 和桌面端只适配输入输出。MCP 使用相同服务。
- crates/core/src/supervisor/platform.rs 隔离进程组差异。Windows 用 Job Object，Unix 用进程组。禁止全局终止 Java 或 Gradle。先请求正常退出，强停须由使用者明确选择。
- 项目身份由规范化路径决定。子模块保留独立身份，Gradle 从聚合根执行。不要给调用者透传自由 Shell 字符串。只读识别不能执行构建。
- 桌面接管禁止从 CLI 和 MCP 停止游戏。关闭小窗保留托管，等待超时只停止等待。
- 验收任务可预先建立。提交必须关联同一工程、同一源码版本的客户端轮次。已提交反馈不能覆盖。没有用例、跳过、日志不完整、客户端正常退出均不能被展示为完整测试通过。
- 便携包不携带用户工程、存档、原始日志、运行数据库或 WebView 资料。测试设置专用绝对路径 MCDEV_HOME。

## 常用检查

1. 在 apps/desktop 执行 npm ci、npm test、npm run build。
2. 回到仓库根执行 cargo fmt --all --check、cargo clippy --workspace --all-targets --locked -- -D warnings、cargo test --workspace --locked。
3. Windows 便携包通过 scripts/package.ps1 构建。制作前先退出使用目标二进制的测试实例。不要中断用户自己的游戏或服务。
4. 真实游戏实验使用隔离的测试工程。不能替玩家同意 EULA、变更其游戏存档或将 MCP 写入全局配置。

## 提交

提交源码、测试、文档、锁文件与应用图标。排除 work、target、artifacts、node_modules、运行记录与本机绝对路径。公开发布前核对 Git 索引。
