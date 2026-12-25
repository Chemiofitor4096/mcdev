---
name: mcdev
description: Run or inspect a trusted Minecraft Gradle mod project, check MCDev launch logs and GameTest evidence, or request human playtesting. Use the local mcdev executable from the same installation as the desktop app.
---

# MCDev

Use the user's local CLI path if given. Run commands in the intended module directory or pass `-p <absolute-project-path>`. The desktop, CLI and MCP server must share a data directory. If an AI host kills its entire process tree, start the desktop independently first.

For global MCP, call mc_projects and match the exact workspace root. Use mc_project_open with an absolute trusted project directory if missing. Pick the correct module with mc_project_select. Pass projectId explicitly on subsequent calls when sharing a connection. A pinned server omits the discovery tools and does not accept projectId. Never switch based on a display name alone.

1. Call `mcdev inspect --json` and `mcdev status --json`. Honor the task list, module path, and guessed flags. A missing wrapper is a blocker for launching. Only run trusted builds. Do not modify a build just to expose a guessed task.
2. Use `mcdev build --wait --json` or `mcdev test gametest --wait --json` when available. For a long task use `mcdev launch <target> --json` and keep its returned id. Do not wait on a client to exit to decide whether it is ready.
3. Read `mcdev logs --launch-id <id> --tail 60 --json`. Continue with the returned byte offset via `--cursor`. Use `mcdev result --launch-id <id> --json` for the conclusion and associated files. Do not paste secrets or private paths into public reports.
4. Use only the run's own evidence. No tests, unknown, a timeout, partial feedback, a clean client exit, or a successful Gradle build alone do not establish a GameTest pass. If a run is under human control, do not stop or restart it. Never force-stop a game without explicit approval.
5. For subjective checks, prepare UTF-8 JSON with a goal and 1–8 items. Each item needs unique `id`, concrete `expect`, and optional `how` in the user's language. Send it with `mcdev verify create --file <plan> --json`. Omit the launch ID for delayed work. Pass `--launch-id` for a known compatible active client or `--defer` to queue without binding. Keep the verification ID. Never judge the user's experience on their behalf.
6. Read `mcdev verify feedback --json` or `mcdev verify status <id> --json` in the next session. Check the attempt revision and per-item answers. Only relay explicit human statements, preserving their meaning. The desktop records direct submissions. Requeue an existing checklist for an updated revision only after reviewing the changes. Avoid repeated duplicate requests.

Use `mcdev --help` and subcommand help for flags. CLI JSON errors are printed to stdout for service errors. A nonzero exit can be an expected domain result. Codes 2, 3, 4 and 5 indicate failed/aborted, wait timeout, inconclusive and warning/partial for result-bearing commands. The CLI parser also returns 2 for invalid command syntax.
