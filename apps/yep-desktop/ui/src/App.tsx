import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Box, ListChecks, Loader2 } from "lucide-react";
import { LogConsole } from "./components/LogConsole";
import { PackHeader } from "./components/PackHeader";
import { PreviewPanel } from "./components/PreviewPanel";
import { Sidebar } from "./components/Sidebar";
import { TaskCard } from "./components/TaskCard";
import { ToastContainer } from "./components/ToastContainer";
import { useI18n } from "./i18n";
import { inferPreferredBackend, tauriApi } from "./services/tauri";
import type {
  BackendKind,
  DebugBoxOverlay,
  LogEntry,
  LogLevel,
  McpState,
  PackDetail,
  PackSummary,
  PreviewFrame,
  TaskInspect,
  TaskKind,
  ThemeMode,
  ToastItem,
  ToastTone,
} from "./types/yep";

const THEME_STORAGE_KEY = "yep.ui.theme";
const MAX_LOGS = 400;

function detectInitialTheme(): ThemeMode {
  try {
    const saved = localStorage.getItem(THEME_STORAGE_KEY);
    if (saved === "dark" || saved === "light") return saved;
  } catch {
    // ignore
  }
  return "dark";
}

function normalizeLogLevel(level: string): LogLevel {
  const lower = level.toLowerCase();
  if (lower === "warn" || lower === "warning") return "warn";
  if (lower === "error" || lower === "err") return "error";
  if (lower === "debug" || lower === "trace") return "debug";
  return "info";
}

function formatTime(): string {
  return new Date().toLocaleTimeString([], {
    hour12: false,
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

export default function App() {
  const { t } = useI18n();
  const tRef = useRef(t);
  tRef.current = t;

  const [theme, setTheme] = useState<ThemeMode>(detectInitialTheme);
  const [packs, setPacks] = useState<PackSummary[]>([]);
  const [loadingPacks, setLoadingPacks] = useState(false);
  const [selectedPack, setSelectedPack] = useState<PackDetail | null>(null);
  const [loadingPackDetail, setLoadingPackDetail] = useState(false);

  const [backend, setBackend] = useState<BackendKind>("cdp");
  const [headless, setHeadless] = useState(false);
  const [mcpState, setMcpState] = useState<McpState>("stopped");

  const [taskFilter, setTaskFilter] = useState<"all" | TaskKind>("all");
  const [dirtyTasks, setDirtyTasks] = useState<Set<string>>(new Set());
  const [savingTaskId, setSavingTaskId] = useState<string | null>(null);
  const [runningTaskId, setRunningTaskId] = useState<string | null>(null);
  const [stopping, setStopping] = useState(false);

  const [preview, setPreview] = useState<PreviewFrame | null>(null);
  const [capturing, setCapturing] = useState(false);
  const [boxes, setBoxes] = useState<DebugBoxOverlay[]>([]);

  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [toasts, setToasts] = useState<ToastItem[]>([]);

  const logIdRef = useRef(1);
  const toastIdRef = useRef(1);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    try {
      localStorage.setItem(THEME_STORAGE_KEY, theme);
    } catch {
      // ignore
    }
  }, [theme]);

  const appendLog = useCallback(
    (level: LogLevel, message: string, detail?: string) => {
      const id = logIdRef.current++;
      setLogs((prev) => [
        ...prev.slice(-(MAX_LOGS - 1)),
        { id, timestamp: formatTime(), level, message, detail },
      ]);
    },
    []
  );

  const pushToast = useCallback((tone: ToastTone, message: string) => {
    const id = toastIdRef.current++;
    setToasts((prev) => [...prev.slice(-3), { id, tone, message }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((item) => item.id !== id));
    }, 3600);
  }, []);

  const dismissToast = useCallback((id: number) => {
    setToasts((prev) => prev.filter((item) => item.id !== id));
  }, []);

  const selectPack = useCallback(
    async (root: string) => {
      setLoadingPackDetail(true);
      try {
        const detail = await tauriApi.inspectPack(root);
        setSelectedPack(detail);
        setDirtyTasks(new Set());
        setTaskFilter("all");
        setBoxes([]);
        setBackend(inferPreferredBackend(detail.summary.preferred_targets));
        appendLog(
          "info",
          tRef.current("events.packLoaded", {
            id: detail.summary.id,
            count: detail.tasks.length,
          })
        );
      } catch (err) {
        const errorStr = String(err);
        appendLog("error", tRef.current("events.packInspectError", { error: errorStr }));
        pushToast("error", tRef.current("toast.errorPrefix", { message: errorStr }));
      } finally {
        setLoadingPackDetail(false);
      }
    },
    [appendLog, pushToast]
  );

  const loadPacks = useCallback(
    async (notify = false) => {
      setLoadingPacks(true);
      try {
        const list = await tauriApi.listPacks("packs");
        setPacks(list);
        appendLog("info", tRef.current("events.packsLoaded", { count: list.length }));
        if (notify) {
          pushToast("info", tRef.current("toast.packsRefreshed", { count: list.length }));
        }
        if (list.length > 0) {
          setSelectedPack((current) => {
            if (!current || !list.some((p) => p.id === current.summary.id)) {
              void selectPack(list[0].root);
            }
            return current;
          });
        }
      } catch (err) {
        const errorStr = String(err);
        appendLog("error", tRef.current("events.packsLoadError", { error: errorStr }));
        pushToast("error", tRef.current("toast.errorPrefix", { message: errorStr }));
      } finally {
        setLoadingPacks(false);
      }
    },
    [appendLog, pushToast, selectPack]
  );

  useEffect(() => {
    void loadPacks(false);

    const unlistenPromise = tauriApi.listenEvents((payload) => {
      switch (payload.type) {
        case "debug_box":
          if (payload.rect) {
            setBoxes((prev) => [
              ...prev.slice(-23),
              {
                ...payload.rect,
                label: payload.label,
                color: payload.color ?? "#22c55e",
              },
            ]);
          }
          break;
        case "task_log": {
          const detail =
            payload.data !== undefined && payload.data !== null
              ? JSON.stringify(payload.data)
              : undefined;
          appendLog(normalizeLogLevel(payload.level), payload.message, detail);
          break;
        }
        case "task_started":
          setRunningTaskId(payload.task_id);
          appendLog(
            "info",
            tRef.current("events.taskStarted", {
              packId: payload.pack_id,
              taskId: payload.task_id,
              runId: payload.run_id,
            })
          );
          break;
        case "task_finished":
          setRunningTaskId((curr) => (curr === payload.task_id ? null : curr));
          appendLog(
            "info",
            tRef.current("events.taskFinished", {
              taskId: payload.task_id,
              status: "ok",
            })
          );
          break;
        case "task_failed":
          setRunningTaskId((curr) => (curr === payload.task_id ? null : curr));
          appendLog(
            "error",
            tRef.current("events.taskFailed", {
              taskId: payload.task_id,
              error: payload.error,
            })
          );
          break;
        case "notification":
          appendLog(
            "info",
            tRef.current("events.notification", { message: payload.message })
          );
          pushToast("info", payload.message);
          break;
      }
    });

    return () => {
      unlistenPromise.then((fn) => fn()).catch(() => {});
    };
  }, [appendLog, loadPacks, pushToast]);

  const updateConfigField = (taskId: string, key: string, value: unknown) => {
    setSelectedPack((prev) => {
      if (!prev) return prev;
      return {
        ...prev,
        tasks: prev.tasks.map((task) =>
          task.id === taskId
            ? { ...task, current_config: { ...task.current_config, [key]: value } }
            : task
        ),
      };
    });
    setDirtyTasks((prev) => {
      const next = new Set(prev);
      next.add(taskId);
      return next;
    });
  };

  const handleResetDefaults = (task: TaskInspect) => {
    const defaults: Record<string, unknown> = {};
    for (const [key, field] of Object.entries(task.config_schema)) {
      defaults[key] = field.default;
    }
    setSelectedPack((prev) => {
      if (!prev) return prev;
      return {
        ...prev,
        tasks: prev.tasks.map((item) =>
          item.id === task.id ? { ...item, current_config: defaults } : item
        ),
      };
    });
    setDirtyTasks((prev) => {
      const next = new Set(prev);
      next.add(task.id);
      return next;
    });
    pushToast("info", t("toast.configReset", { name: task.name }));
  };

  const handleSaveConfig = async (task: TaskInspect) => {
    if (!selectedPack) return;
    setSavingTaskId(task.id);
    try {
      await tauriApi.saveTaskConfig(
        selectedPack.summary.id,
        task.id,
        task.current_config
      );
      setDirtyTasks((prev) => {
        const next = new Set(prev);
        next.delete(task.id);
        return next;
      });
      appendLog("info", t("events.configSaved", { taskId: task.id }));
      pushToast("success", t("toast.configSaved", { name: task.name }));
    } catch (err) {
      const errorStr = String(err);
      appendLog(
        "error",
        t("events.configSaveError", { taskId: task.id, error: errorStr })
      );
      pushToast("error", t("toast.errorPrefix", { message: errorStr }));
    } finally {
      setSavingTaskId(null);
    }
  };

  const handleRunTask = async (task: TaskInspect) => {
    if (!selectedPack) return;
    setBoxes([]);
    setRunningTaskId(task.id);
    appendLog("info", t("events.runningTask", { taskId: task.id, backend }));
    pushToast("info", t("toast.taskStarted", { name: task.name }));
    try {
      const status = await tauriApi.runTask({
        packDir: selectedPack.summary.root,
        taskId: task.id,
        backend,
        headless,
      });
      appendLog("info", t("events.taskFinished", { taskId: task.id, status }));
      pushToast("success", t("toast.taskFinished", { name: task.name, status }));
    } catch (err) {
      const errorStr = String(err);
      appendLog("error", t("events.taskFailed", { taskId: task.id, error: errorStr }));
      pushToast("error", t("toast.taskFailed", { name: task.name, error: errorStr }));
    } finally {
      setRunningTaskId(null);
    }
  };

  const handleStopTask = async () => {
    setStopping(true);
    try {
      const stopped = await tauriApi.stopTask();
      if (stopped) {
        appendLog("warn", t("events.taskCancelSent"));
        pushToast("warn", t("toast.taskCancelled"));
      } else {
        appendLog("info", t("events.noRunningTask"));
        pushToast("info", t("toast.noRunningTask"));
      }
    } catch (err) {
      const errorStr = String(err);
      appendLog("error", errorStr);
      pushToast("error", t("toast.errorPrefix", { message: errorStr }));
    } finally {
      setStopping(false);
    }
  };

  const handleCapturePreview = async () => {
    if (!selectedPack) return;
    setCapturing(true);
    try {
      const frame = await tauriApi.capturePreview(
        selectedPack.summary.root,
        backend,
        headless
      );
      setPreview(frame);
      appendLog(
        "info",
        t("events.previewCaptured", { width: frame.width, height: frame.height })
      );
      pushToast(
        "success",
        t("toast.previewCaptured", { width: frame.width, height: frame.height })
      );
    } catch (err) {
      const errorStr = String(err);
      appendLog("error", t("events.previewError", { error: errorStr }));
      pushToast("error", t("toast.errorPrefix", { message: errorStr }));
    } finally {
      setCapturing(false);
    }
  };

  const handleToggleMcp = async () => {
    if (!selectedPack) return;
    const enable = mcpState === "stopped";
    setMcpState("starting");
    try {
      const res = await tauriApi.toggleMcp(selectedPack.summary.root, enable, backend);
      const isRunning = enable && res !== "stopped";
      setMcpState(isRunning ? "running" : "stopped");
      appendLog("info", t("events.mcpStatus", { status: res }));
      pushToast(
        isRunning ? "success" : "info",
        isRunning ? t("toast.mcpStarted") : t("toast.mcpStopped")
      );
    } catch (err) {
      const errorStr = String(err);
      setMcpState("stopped");
      appendLog("error", t("events.mcpError", { error: errorStr }));
      pushToast("error", t("toast.errorPrefix", { message: errorStr }));
    }
  };

  const filteredTasks = useMemo(() => {
    if (!selectedPack) return [];
    if (taskFilter === "all") return selectedPack.tasks;
    return selectedPack.tasks.filter((item) => item.kind === taskFilter);
  }, [selectedPack, taskFilter]);

  const taskCounts = useMemo(() => {
    if (!selectedPack) return { all: 0, one_time: 0, trigger: 0 };
    let oneTime = 0;
    let trigger = 0;
    for (const item of selectedPack.tasks) {
      if (item.kind === "trigger") trigger++;
      else oneTime++;
    }
    return { all: selectedPack.tasks.length, one_time: oneTime, trigger };
  }, [selectedPack]);

  return (
    <div className="layout">
      <Sidebar
        packs={packs}
        selectedPackId={selectedPack?.summary.id ?? null}
        loadingPacks={loadingPacks}
        theme={theme}
        onSelectPack={selectPack}
        onRefreshPacks={() => void loadPacks(true)}
        onToggleTheme={() => setTheme((prev) => (prev === "dark" ? "light" : "dark"))}
      />

      <main className="main">
        {loadingPackDetail && !selectedPack ? (
          <div className="card empty-state">
            <Loader2 size={28} className="spin accent-icon" />
            <div className="empty-title">{t("pack.loading")}</div>
          </div>
        ) : selectedPack ? (
          <>
            <PackHeader
              pack={selectedPack}
              backend={backend}
              headless={headless}
              mcpState={mcpState}
              runningTaskId={runningTaskId}
              capturing={capturing}
              stopping={stopping}
              onBackendChange={setBackend}
              onHeadlessChange={setHeadless}
              onCapturePreview={() => void handleCapturePreview()}
              onStopTask={() => void handleStopTask()}
              onToggleMcp={() => void handleToggleMcp()}
            />

            <section className="tasks-section">
              <div className="section-bar">
                <div className="panel-title-group">
                  <ListChecks size={16} />
                  <h2 className="section-heading">{t("tasks.sectionTitle")}</h2>
                  <span className="badge badge-neutral">{taskCounts.all}</span>
                </div>

                {taskCounts.one_time > 0 && taskCounts.trigger > 0 && (
                  <div className="segmented sm">
                    <button
                      type="button"
                      className={`segmented-btn ${taskFilter === "all" ? "active" : ""}`}
                      onClick={() => setTaskFilter("all")}
                    >
                      {t("tasks.filterAll")} ({taskCounts.all})
                    </button>
                    <button
                      type="button"
                      className={`segmented-btn ${taskFilter === "one_time" ? "active" : ""}`}
                      onClick={() => setTaskFilter("one_time")}
                    >
                      {t("tasks.filterOneTime")} ({taskCounts.one_time})
                    </button>
                    <button
                      type="button"
                      className={`segmented-btn ${taskFilter === "trigger" ? "active" : ""}`}
                      onClick={() => setTaskFilter("trigger")}
                    >
                      {t("tasks.filterTrigger")} ({taskCounts.trigger})
                    </button>
                  </div>
                )}
              </div>

              {filteredTasks.length === 0 ? (
                <div className="card empty-state compact">
                  <div className="empty-desc">{t("tasks.noTasks")}</div>
                </div>
              ) : (
                <div className="tasks-list">
                  {filteredTasks.map((task) => (
                    <TaskCard
                      key={task.id}
                      task={task}
                      isDirty={dirtyTasks.has(task.id)}
                      isSaving={savingTaskId === task.id}
                      isRunning={runningTaskId === task.id}
                      anyTaskRunning={runningTaskId !== null}
                      onUpdateField={updateConfigField}
                      onResetDefaults={handleResetDefaults}
                      onSaveConfig={(item) => void handleSaveConfig(item)}
                      onRunTask={(item) => void handleRunTask(item)}
                      onStopTask={() => void handleStopTask()}
                    />
                  ))}
                </div>
              )}
            </section>

            {preview && (
              <PreviewPanel
                preview={preview}
                boxes={boxes}
                capturing={capturing}
                onRecapture={() => void handleCapturePreview()}
                onClearBoxes={() => setBoxes([])}
                onClose={() => setPreview(null)}
              />
            )}

            <LogConsole
              logs={logs}
              onClear={() => setLogs([])}
              onCopied={() => pushToast("success", t("logs.copied"))}
            />
          </>
        ) : (
          <div className="card empty-state">
            <Box size={34} className="muted-icon" />
            <div className="empty-title">{t("pack.selectPromptTitle")}</div>
            <div className="empty-desc">{t("pack.selectPromptDesc")}</div>
          </div>
        )}
      </main>

      <ToastContainer toasts={toasts} onDismiss={dismissToast} />
    </div>
  );
}
