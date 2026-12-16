import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  BackendKind,
  PackDetail,
  PackSummary,
  PreviewFrame,
  YepEventPayload,
} from "../types/yep";

export interface RunTaskParams {
  packDir: string;
  taskId: string;
  backend: BackendKind;
  headless: boolean;
}

export const tauriApi = {
  listPacks(packsDir = "packs"): Promise<PackSummary[]> {
    return invoke<PackSummary[]>("list_packs", { packsDir });
  },

  inspectPack(packDir: string): Promise<PackDetail> {
    return invoke<PackDetail>("inspect_pack", { packDir });
  },

  saveTaskConfig(
    packId: string,
    taskId: string,
    config: Record<string, unknown>
  ): Promise<void> {
    return invoke<void>("save_task_config", { packId, taskId, config });
  },

  runTask(params: RunTaskParams): Promise<string> {
    return invoke<string>("run_task", {
      req: {
        pack_dir: params.packDir,
        task_id: params.taskId,
        backend: params.backend,
        headless: params.headless,
      },
    });
  },

  stopTask(): Promise<boolean> {
    return invoke<boolean>("stop_task");
  },

  capturePreview(
    packDir: string,
    backend: BackendKind,
    headless: boolean
  ): Promise<PreviewFrame> {
    return invoke<PreviewFrame>("capture_preview", {
      packDir,
      backend,
      headless,
    });
  },

  toggleMcp(packDir: string, enable: boolean, backend: BackendKind): Promise<string> {
    return invoke<string>("toggle_mcp", { packDir, enable, backend });
  },

  listenEvents(handler: (payload: YepEventPayload) => void): Promise<UnlistenFn> {
    return listen<YepEventPayload>("yep-event", (event) => {
      handler(event.payload);
    });
  },
};

export function inferPreferredBackend(preferredTargets: string[]): BackendKind {
  for (const target of preferredTargets) {
    if (target === "browser_cdp" || target === "cdp") return "cdp";
    if (target === "windows_window" || target === "windows") return "windows";
    if (target === "mock") return "mock";
  }
  return "cdp";
}
