use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillSummary {
    pub name: &'static str,
    pub description: &'static str,
}

pub fn list_skills() -> Vec<SkillSummary> {
    vec![
        SkillSummary {
            name: "write-ts-task",
            description: "How to write type-safe TypeScript automation tasks using yep SDK",
        },
        SkillSummary {
            name: "template-matching",
            description: "How to manage COCO templates and verify matches via test_match",
        },
        SkillSummary {
            name: "debug-and-reload",
            description: "Iterative Vibe Coding loop: screenshot, run_task, inspect logs, reload_pack",
        },
        SkillSummary {
            name: "create-pack",
            description: "Structure and manifest specification of a yep Game Pack",
        },
    ]
}

pub fn get_skill(name: &str) -> Option<&'static str> {
    match name {
        "write-ts-task" => Some(SKILL_WRITE_TS_TASK),
        "template-matching" => Some(SKILL_TEMPLATE_MATCHING),
        "debug-and-reload" => Some(SKILL_DEBUG_AND_RELOAD),
        "create-pack" => Some(SKILL_CREATE_PACK),
        _ => None,
    }
}

const SKILL_WRITE_TS_TASK: &str = r#"# Writing TypeScript Tasks in yep

1. Always call `get_api_types` first to inspect exact `yep.d.ts` signatures.
2. Each task file exports a default `defineTask({ id, name, description, config, run })`.
3. `yep` strips TypeScript types natively via OXC and runs on embedded QuickJS — no Node.js or build step required.
4. Relative imports (e.g. `import { helper } from "../shared/helpers"`) are resolved inside the Game Pack root.
5. Coordinates in `Box` and `ctx.input` are normalized `0.0..1.0` so scripts work across resolutions automatically.
6. Use `ctx.vision.waitFeature("name", { timeoutMs: 10000, threshold: 0.85 })` and `ctx.input.clickBox(hit)` for robust UI automation.
"#;

const SKILL_TEMPLATE_MATCHING: &str = r#"# Template Matching & COCO Assets

1. Store reference screenshots under `assets/images/` and annotations in `assets/coco.json`.
2. Each COCO category name is the feature name passed to `ctx.vision.findFeature(name)` and MCP `test_match`.
3. `yep-vision` automatically scales templates when the live viewport/window resolution differs from the reference resolution.
4. Use MCP `screenshot` to capture a reference frame, update `assets/coco.json`, call `reload_pack`, and verify confidence with `test_match`.
"#;

const SKILL_DEBUG_AND_RELOAD: &str = r#"# Vibe Coding Loop (Debug & Hot-Reload)

1. Observe: call `screenshot` to inspect the live target state.
2. Locate: call `list_tasks` to get exact absolute paths of `.ts` task files.
3. Edit: modify the `.ts` script or `assets/coco.json` on disk.
4. Reload: call `reload_pack` (reloads `pack.toml`, COCO templates, and TS metadata without restarting `yep`).
5. Run: call `run_task` to execute asynchronously and receive a `run_id`.
6. Verify: poll `get_run_status` until completed, then inspect `run.log` and `screenshots/` inside `run_dir`.
7. Cancel: call `stop_task` with `run_id` at any time (even interrupts infinite loops).
"#;

const SKILL_CREATE_PACK: &str = r#"# Creating a yep Game Pack

A Game Pack is a self-contained directory:
- `pack.toml`: metadata, target config (`browser_cdp` / `windows_window`), permissions, and `[[tasks]]`.
- `assets/coco.json` + `assets/images/`: resolution-adaptive template assets.
- `scripts/tasks/*.ts`: OneTime or Trigger tasks.
- `scripts/shared/*.ts`: reusable modules shared across tasks.
"#;
