import { Loader2, Play, RotateCcw, Save, Square, Zap, Repeat } from "lucide-react";
import { useI18n } from "../i18n";
import type { TaskInspect } from "../types/yep";

interface TaskCardProps {
  task: TaskInspect;
  isDirty: boolean;
  isSaving: boolean;
  isRunning: boolean;
  anyTaskRunning: boolean;
  onUpdateField: (taskId: string, key: string, value: unknown) => void;
  onResetDefaults: (task: TaskInspect) => void;
  onSaveConfig: (task: TaskInspect) => void;
  onRunTask: (task: TaskInspect) => void;
  onStopTask: () => void;
}

export function TaskCard({
  task,
  isDirty,
  isSaving,
  isRunning,
  anyTaskRunning,
  onUpdateField,
  onResetDefaults,
  onSaveConfig,
  onRunTask,
  onStopTask,
}: TaskCardProps) {
  const { t } = useI18n();
  const schemaEntries = Object.entries(task.config_schema);

  return (
    <article className={`card task-card ${isRunning ? "task-running" : ""}`}>
      <div className="task-header">
        <div className="task-meta">
          <div className="task-title-row">
            <h3 className="task-name">{task.name}</h3>
            <span className={`badge ${task.kind === "trigger" ? "badge-purple" : "badge-sky"}`}>
              {task.kind === "trigger" ? <Repeat size={11} /> : <Zap size={11} />}
              {task.kind === "trigger" ? t("tasks.kindTrigger") : t("tasks.kindOneTime")}
            </span>
            <code className="task-id">{task.id}</code>
            {isDirty && (
              <span className="badge badge-warn">{t("tasks.unsavedChanges")}</span>
            )}
          </div>
          {task.description && <p className="task-desc">{task.description}</p>}
        </div>

        <div className="task-actions">
          {schemaEntries.length > 0 && (
            <>
              <button
                type="button"
                className="btn ghost"
                onClick={() => onResetDefaults(task)}
                title={t("tasks.resetDefaultsTooltip")}
                disabled={isSaving}
              >
                <RotateCcw size={13} />
                <span>{t("tasks.resetDefaults")}</span>
              </button>
              <button
                type="button"
                className={`btn ${isDirty ? "accent-outline" : "secondary"}`}
                onClick={() => onSaveConfig(task)}
                disabled={isSaving}
              >
                {isSaving ? <Loader2 size={13} className="spin" /> : <Save size={13} />}
                <span>{isSaving ? t("tasks.saving") : t("tasks.saveConfig")}</span>
              </button>
            </>
          )}

          {isRunning ? (
            <button type="button" className="btn danger" onClick={onStopTask}>
              <Square size={13} />
              <span>{t("tasks.stop")}</span>
            </button>
          ) : (
            <button
              type="button"
              className="btn primary"
              onClick={() => onRunTask(task)}
              disabled={anyTaskRunning}
            >
              <Play size={13} />
              <span>{t("tasks.run")}</span>
            </button>
          )}
        </div>
      </div>

      {schemaEntries.length > 0 ? (
        <div className="form-grid">
          {schemaEntries.map(([key, field]) => {
            if (field.type === "boolean") {
              const checked = Boolean(task.current_config[key] ?? field.default);
              return (
                <label key={key} className="field field-boolean">
                  <span className="field-label">{field.label}</span>
                  <span className="toggle-inline">
                    <input
                      type="checkbox"
                      className="toggle-checkbox"
                      checked={checked}
                      onChange={(e) => onUpdateField(task.id, key, e.target.checked)}
                    />
                    <span className="toggle-track" aria-hidden="true">
                      <span className="toggle-thumb" />
                    </span>
                  </span>
                </label>
              );
            }

            if (field.type === "select") {
              return (
                <label key={key} className="field">
                  <span className="field-label">{field.label}</span>
                  <select
                    className="select-input"
                    value={String(task.current_config[key] ?? field.default ?? "")}
                    onChange={(e) => onUpdateField(task.id, key, e.target.value)}
                  >
                    {(field.options ?? []).map((opt) => (
                      <option key={opt} value={opt}>
                        {opt}
                      </option>
                    ))}
                  </select>
                </label>
              );
            }

            return (
              <label key={key} className="field">
                <span className="field-label">
                  {field.label}
                  {field.type === "number" &&
                    (field.min !== undefined || field.max !== undefined) && (
                      <span className="field-range">
                        ({field.min ?? "−∞"}–{field.max ?? "∞"})
                      </span>
                    )}
                </span>
                <input
                  className="text-input"
                  type={field.type === "number" ? "number" : "text"}
                  min={field.min}
                  max={field.max}
                  value={String(task.current_config[key] ?? field.default ?? "")}
                  onChange={(e) => {
                    if (field.type === "number") {
                      const num = e.target.value === "" ? 0 : Number(e.target.value);
                      onUpdateField(task.id, key, Number.isNaN(num) ? 0 : num);
                    } else {
                      onUpdateField(task.id, key, e.target.value);
                    }
                  }}
                />
              </label>
            );
          })}
        </div>
      ) : (
        <div className="task-no-config">{t("tasks.noConfig")}</div>
      )}
    </article>
  );
}
