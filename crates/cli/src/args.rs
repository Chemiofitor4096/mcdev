use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    version,
    about = "MCDev · Minecraft Mod 运行与真人验收",
    after_help = "Example: mcdev -p ./my-mod launch client --json\nUse --project from any directory. Only run Gradle wrappers you trust."
)]
pub struct Cli {
    /// Project directory (defaults to the current directory)
    #[arg(long, short = 'p', global = true)]
    pub project: Option<PathBuf>,
    /// Return a single JSON document, without console decoration
    #[arg(long, global = true)]
    pub json: bool,
    #[command(subcommand)]
    pub command: Action,
}
#[derive(Subcommand)]
pub enum Action {
    /// Run multi-project stdio MCP. Pass -p to restrict this connection to one trusted project.
    Mcp,
    /// Inspect a project without executing Gradle
    Inspect,
    /// Show project, Java installations and source revision
    Doctor,
    /// List registered projects or add a Gradle workspace
    Projects {
        #[command(subcommand)]
        action: Option<Projects>,
    },
    /// Persist the preferred JDK or offline mode for this project
    Config {
        #[arg(long, conflicts_with = "auto_java")]
        java_home: Option<PathBuf>,
        #[arg(long)]
        auto_java: bool,
        #[arg(long)]
        offline: Option<bool>,
    },
    /// Start a client, server, data or discovered Gradle task
    Launch {
        #[arg(default_value = "client")]
        target: String,
        #[arg(long)]
        offline: bool,
        /// Wait for readiness or completion. Timeout never stops the launch.
        #[arg(long)]
        wait: bool,
        #[arg(long, default_value_t = 300)]
        timeout: u64,
    },
    /// Run a build, returning immediately unless --wait was requested
    Build {
        #[arg(long)]
        offline: bool,
        #[arg(long)]
        wait: bool,
        #[arg(long, default_value_t = 600)]
        timeout: u64,
    },
    /// Run a GameTest target
    Test {
        #[arg(default_value = "gametest")]
        target: String,
        #[arg(long)]
        offline: bool,
        #[arg(long)]
        wait: bool,
        #[arg(long, default_value_t = 600)]
        timeout: u64,
    },
    /// Show the active, latest or selected launch
    Status {
        #[arg(long, alias = "run")]
        launch_id: Option<String>,
    },
    /// Fetch run evidence. --wait waits for exit, not readiness.
    Result {
        #[arg(long, alias = "run")]
        launch_id: Option<String>,
        #[arg(long)]
        wait: bool,
        #[arg(long, default_value_t = 600)]
        timeout: u64,
    },
    /// Wait for readiness or process exit
    Wait {
        #[arg(long, alias = "run")]
        launch_id: Option<String>,
        #[arg(long)]
        exit: bool,
        #[arg(long, default_value_t = 300)]
        timeout: u64,
    },
    /// Read a tail or incremental byte cursor from this run
    Logs {
        #[arg(long, alias = "run")]
        launch_id: Option<String>,
        #[arg(long, alias = "limit", default_value_t = 80)]
        tail: u64,
        #[arg(long)]
        errors: bool,
        #[arg(long, alias = "after")]
        cursor: Option<u64>,
    },
    /// Show previous runs and their verdicts
    History {
        #[arg(long, default_value_t = 20)]
        limit: u64,
    },
    /// Request normal exit, or force only this job after confirming save risks
    Stop {
        #[arg(long, alias = "run")]
        launch_id: Option<String>,
        #[arg(long)]
        force: bool,
    },
    /// Stop and re-launch one target after the previous job exits
    Restart {
        #[arg(long)]
        force: bool,
        #[arg(long)]
        launch_id: Option<String>,
        #[arg(long, default_value_t = 45)]
        timeout: u64,
    },
    /// Asynchronous human verification
    Verify {
        #[command(subcommand)]
        action: Verify,
    },
    /// Manage the local, per-user process supervisor
    Service {
        #[command(subcommand)]
        action: Service,
    },
    /// Replay a log without starting the supervisor
    Analyze {
        file: PathBuf,
        #[arg(long, default_value = "gametest")]
        kind: String,
        #[arg(long, allow_hyphen_values = true)]
        exit_code: Option<i32>,
    },
    /// Open the MCDev desktop application
    Gui,
    #[command(name = "__worker", hide = true)]
    Worker,
}
#[derive(Subcommand)]
pub enum Service {
    Start,
    Status,
    Stop,
    #[command(hide = true)]
    Run,
}
#[derive(Subcommand)]
pub enum Projects {
    List,
    Add {
        path: PathBuf,
    },
    Scan {
        path: Option<PathBuf>,
    },
    /// Remove from the list without touching project files
    Forget,
}
#[derive(Subcommand)]
pub enum Verify {
    /// Queue a checklist using {goal,items:[{id,how,expect}]}. A dash reads stdin.
    Create {
        #[arg(long)]
        file: PathBuf,
        #[arg(long, conflicts_with = "defer")]
        launch_id: Option<String>,
        #[arg(long)]
        defer: bool,
    },
    /// Pending and historical checklists in this project
    List {
        #[arg(long)]
        pending: bool,
        #[arg(long, default_value_t = 100)]
        limit: u64,
    },
    /// Reuse a compatible client or start one
    Start {
        id: String,
        #[arg(long)]
        batch: bool,
        #[arg(long)]
        offline: bool,
        #[arg(long)]
        target: Option<String>,
    },
    #[command(alias = "result")]
    Status { id: String },
    /// Wait for a submission, without stopping the game on timeout
    Wait {
        id: String,
        #[arg(long, default_value_t = 600)]
        timeout: u64,
    },
    /// Show human feedback and earlier rounds
    Feedback {
        #[arg(long, default_value_t = 50)]
        limit: u64,
    },
    /// Relay answers explicitly supplied by the human. Stored as relayed, never desktop.
    Submit {
        id: String,
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        version: u32,
    },
    /// Preserve prior attempts and explicitly rebase onto the current sources
    Requeue {
        id: String,
        #[arg(long)]
        version: u32,
    },
    Cancel {
        id: String,
        #[arg(long)]
        version: u32,
    },
}
