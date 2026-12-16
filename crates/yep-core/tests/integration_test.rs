use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio_util::sync::CancellationToken;
use yep_core::{ConfigStore, EventBus, GamePack, TaskExecutor, TriggerRunner, YepEvent};
use yep_device::{BoxRect, Frame, MockDevice, RecordedAction};
use yep_script::QuickJsEngine;
use yep_vision::{MockOcrEngine, OcrBox};

#[tokio::test]
async fn runs_demo_typescript_pack_end_to_end() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let pack_dir = manifest_dir
        .join("../..")
        .join("packs/demo-browser")
        .canonicalize()
        .expect("demo-browser pack should exist");

    let pack = GamePack::load(&pack_dir).expect("pack should load");
    assert_eq!(pack.manifest.pack.id, "demo-browser");

    let tmp_dir = std::env::temp_dir().join(format!("yep-test-{}", uuid::Uuid::new_v4()));
    let events = EventBus::default();
    let mut rx = events.subscribe();

    let executor = TaskExecutor::new(
        Arc::new(QuickJsEngine::new()),
        ConfigStore::new(tmp_dir.join("configs")),
        events,
        tmp_dir.join("logs"),
    );

    let device = Arc::new(MockDevice::new(1280, 720));
    let outcome = executor
        .run_one_time(&pack, "smoke", device.clone(), CancellationToken::new())
        .await
        .expect("task execution should succeed");

    assert_eq!(outcome.status, "succeeded");
    assert!(outcome.run_dir.join("run.log").is_file());
    assert!(outcome.run_dir.join("status.json").is_file());
    assert!(outcome
        .run_dir
        .join("screenshots/before_click.png")
        .is_file());

    // Verify recorded device actions (2 clicks at center 0.5, 0.5 + 1 Enter keyTap)
    let actions = device.recorded_actions();
    assert_eq!(actions.len(), 3);
    assert!(matches!(
        actions[0],
        RecordedAction::Click { x, y, .. } if (x - 0.5).abs() < 1e-4 && (y - 0.5).abs() < 1e-4
    ));
    assert!(matches!(
        actions[2],
        RecordedAction::KeyTap { ref key, .. } if key == "Enter"
    ));

    // Verify EventBus received DebugBox and Notification events
    let mut saw_debug_box = false;
    let mut saw_notify = false;
    while let Ok(ev) = rx.try_recv() {
        match ev {
            YepEvent::DebugBox { .. } => saw_debug_box = true,
            YepEvent::Notification { .. } => saw_notify = true,
            _ => {}
        }
    }
    assert!(saw_debug_box);
    assert!(saw_notify);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn cancels_infinite_loop_task() {
    let tmp_dir = std::env::temp_dir().join(format!("yep-cancel-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(tmp_dir.join("scripts/tasks")).unwrap();
    std::fs::write(
        tmp_dir.join("pack.toml"),
        r#"
[pack]
id = "cancel-test"
name = "Cancel Test"
version = "0.1.0"

[[tasks]]
id = "hang"
entry = "scripts/tasks/hang.ts"
"#,
    )
    .unwrap();
    std::fs::write(
        tmp_dir.join("scripts/tasks/hang.ts"),
        r#"
import { defineTask } from "yep";
export default defineTask({
  id: "hang",
  name: "Hang",
  async run(ctx) {
    while (true) {
      await ctx.sleep(50);
    }
  }
});
"#,
    )
    .unwrap();

    let pack = GamePack::load(&tmp_dir).unwrap();
    let executor = TaskExecutor::new(
        Arc::new(QuickJsEngine::new()),
        ConfigStore::new(tmp_dir.join("configs")),
        EventBus::default(),
        tmp_dir.join("logs"),
    );

    let cancel = CancellationToken::new();
    let cancel_trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(80)).await;
        cancel_trigger.cancel();
    });

    let device = Arc::new(MockDevice::new(640, 480));
    let outcome = executor
        .run_one_time(&pack, "hang", device, cancel)
        .await
        .unwrap();

    assert_eq!(outcome.status, "cancelled");
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn typescript_task_uses_coco_vision_and_ocr() {
    let tmp_dir = std::env::temp_dir().join(format!("yep-vision-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(tmp_dir.join("scripts/tasks")).unwrap();
    std::fs::create_dir_all(tmp_dir.join("assets/images")).unwrap();

    // Synthesize a 200x100 frame with a distinct patterned button at (120, 40, 30, 20).
    let mut rgba = vec![0u8; 200 * 100 * 4];
    for y in 0..100usize {
        for x in 0..200usize {
            let idx = (y * 200 + x) * 4;
            if (120..150).contains(&x) && (40..60).contains(&y) {
                rgba[idx] = ((x * 17 + y * 11) % 255) as u8;
                rgba[idx + 1] = ((x * 7 + y * 23) % 255) as u8;
                rgba[idx + 2] = 200;
                rgba[idx + 3] = 255;
            } else {
                rgba[idx] = 20;
                rgba[idx + 1] = 20;
                rgba[idx + 2] = 25;
                rgba[idx + 3] = 255;
            }
        }
    }
    let frame = Arc::new(Frame::new(200, 100, rgba));
    let ref_png = frame.to_png_bytes().unwrap();
    std::fs::write(tmp_dir.join("assets/images/screen.png"), ref_png).unwrap();

    std::fs::write(
        tmp_dir.join("assets/coco.json"),
        r#"{
  "images": [{ "id": 1, "file_name": "screen.png", "width": 200, "height": 100 }],
  "categories": [{ "id": 1, "name": "btn_confirm" }],
  "annotations": [{ "id": 1, "image_id": 1, "category_id": 1, "bbox": [120, 40, 30, 20] }]
}"#,
    )
    .unwrap();

    std::fs::write(
        tmp_dir.join("pack.toml"),
        r#"
[pack]
id = "vision-test"
name = "Vision Test"
version = "0.1.0"

[[tasks]]
id = "find_and_click"
entry = "scripts/tasks/find_and_click.ts"
"#,
    )
    .unwrap();

    std::fs::write(
        tmp_dir.join("scripts/tasks/find_and_click.ts"),
        r#"
import { defineTask, Box } from "yep";

export default defineTask({
  id: "find_and_click",
  name: "Find and Click",
  async run(ctx) {
    const hit = await ctx.vision.waitFeature("btn_confirm", {
      timeoutMs: 2000,
      threshold: 0.9,
    });
    ctx.log.info("Found btn_confirm", { score: hit.score, x: hit.x, y: hit.y });
    await ctx.input.clickBox(hit);

    const ratio = await ctx.vision.colorRatio(Box.normalized(0, 0, 0.2, 0.2), {
      r: [10, 30],
      g: [10, 30],
      b: [15, 35],
    });
    if (ratio < 0.99) {
      throw new Error(`unexpected color ratio: ${ratio}`);
    }

    const ocr = await ctx.ocr.read();
    if (ocr.length !== 1 || ocr[0].text !== "120/240") {
      throw new Error(`unexpected ocr: ${JSON.stringify(ocr)}`);
    }
  },
});
"#,
    )
    .unwrap();

    let pack = GamePack::load(&tmp_dir).unwrap();
    let mock_ocr = Arc::new(MockOcrEngine::new(vec![OcrBox {
        text: "120/240".to_string(),
        confidence: 0.98,
        rect: BoxRect::normalized(0.8, 0.05, 0.15, 0.05),
    }]));

    let executor = TaskExecutor::new(
        Arc::new(QuickJsEngine::new()),
        ConfigStore::new(tmp_dir.join("configs")),
        EventBus::default(),
        tmp_dir.join("logs"),
    )
    .with_ocr(mock_ocr);

    let device = Arc::new(MockDevice::new(200, 100));
    device.set_frame(frame);

    let outcome = executor
        .run_one_time(&pack, "find_and_click", device.clone(), CancellationToken::new())
        .await
        .unwrap();

    assert_eq!(outcome.status, "succeeded", "error: {:?}", outcome.error);
    let actions = device.recorded_actions();
    assert_eq!(actions.len(), 1);
    // Center of [120..150, 40..60] in 200x100 is (135/200 = 0.675, 50/100 = 0.50)
    assert!(matches!(
        actions[0],
        RecordedAction::Click { x, y, .. } if (x - 0.675).abs() < 0.01 && (y - 0.5).abs() < 0.01
    ));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn wuthering_waves_cloud_pack_diagnosis_login_and_trigger() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let pack_dir = manifest_dir
        .join("../..")
        .join("packs/wuthering-waves-cloud")
        .canonicalize()
        .expect("wuthering-waves-cloud pack should exist");

    let pack = GamePack::load(&pack_dir).expect("ww cloud pack should load");
    assert_eq!(pack.manifest.pack.id, "wuthering-waves-cloud");

    let ref_img = pack_dir.join("assets/images/cloud_ref_720p.png");
    let device = Arc::new(MockDevice::from_image(&ref_img).expect("ref image should load"));

    let tmp_dir = std::env::temp_dir().join(format!("yep-ww-test-{}", uuid::Uuid::new_v4()));
    let executor = TaskExecutor::new(
        Arc::new(QuickJsEngine::new()),
        ConfigStore::new(tmp_dir.join("configs")),
        EventBus::default(),
        tmp_dir.join("logs"),
    );

    // 1. diagnosis task
    let diag = executor
        .run_one_time(&pack, "diagnosis", device.clone(), CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(diag.status, "succeeded", "diag error: {:?}", diag.error);
    assert!(diag.run_dir.join("screenshots/ww_diagnosis.png").is_file());

    // 2. auto_login task should find cloud_enter_game at [540, 560, 200, 48] -> center (640/1280=0.5, 584/720=0.811)
    let login = executor
        .run_one_time(&pack, "auto_login", device.clone(), CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(login.status, "succeeded", "login error: {:?}", login.error);
    let actions = device.recorded_actions();
    assert!(actions.iter().any(|a| matches!(
        a,
        RecordedAction::Click { x, y, .. } if (*x - 0.5).abs() < 0.02 && (*y - 0.811).abs() < 0.02
    )));

    // 3. trigger task auto_pick_and_skip runs and stops cleanly on cancellation
    device.clear_actions();
    let cancel = CancellationToken::new();
    let cancel_bg = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(120)).await;
        cancel_bg.cancel();
    });
    let summary = TriggerRunner::new(&executor)
        .run_loop(&pack, "auto_pick_and_skip", device.clone(), cancel)
        .await
        .unwrap();
    assert!(summary.ticks >= 1);
    assert_eq!(summary.failures, 0);
    // Should have clicked dialog_skip at [48, 28, 96, 36] -> center (96/1280=0.075, 46/720=0.064)
    assert!(device.recorded_actions().iter().any(|a| matches!(
        a,
        RecordedAction::Click { x, y, .. } if (*x - 0.075).abs() < 0.02 && (*y - 0.064).abs() < 0.02
    )));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
