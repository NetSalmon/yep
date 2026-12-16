export type BackendKind = "cdp" | "windows" | "mock";

export type TaskKind = "one_time" | "trigger";

export type McpState = "stopped" | "starting" | "running";

export type ThemeMode = "dark" | "light";

export interface PackSummary {
  id: string;
  name: string;
  version: string;
  description?: string;
  root: string;
  preferred_targets: string[];
  reference_resolution: [number, number];
  task_count: number;
}

export interface ConfigField {
  type: "number" | "boolean" | "string" | "select";
  label: string;
  default: unknown;
  min?: number;
  max?: number;
  options?: string[];
}

export interface TaskInspect {
  id: string;
  kind: TaskKind;
  name: string;
  description?: string;
  entry: string;
  config_schema: Record<string, ConfigField>;
  current_config: Record<string, unknown>;
}

export interface PackDetail {
  summary: PackSummary;
  features: string[];
  tasks: TaskInspect[];
}

export interface PreviewFrame {
  width: number;
  height: number;
  png_base64: string;
}

export interface BoxRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface DebugBoxOverlay extends BoxRect {
  label?: string;
  color?: string;
}

export type YepEventPayload =
  | {
      type: "task_started";
      run_id: string;
      pack_id: string;
      task_id: string;
    }
  | {
      type: "task_log";
      run_id: string;
      level: string;
      message: string;
      data?: unknown;
    }
  | {
      type: "debug_box";
      run_id: string;
      rect: BoxRect;
      label?: string;
      color?: string;
    }
  | {
      type: "notification";
      run_id: string;
      message: string;
    }
  | {
      type: "task_finished";
      run_id: string;
      pack_id: string;
      task_id: string;
    }
  | {
      type: "task_failed";
      run_id: string;
      pack_id: string;
      task_id: string;
      error: string;
    };

export type LogLevel = "info" | "warn" | "error" | "debug";

export interface LogEntry {
  id: number;
  timestamp: string;
  level: LogLevel;
  message: string;
  detail?: string;
}

export type ToastTone = "info" | "success" | "warn" | "error";

export interface ToastItem {
  id: number;
  tone: ToastTone;
  message: string;
}
