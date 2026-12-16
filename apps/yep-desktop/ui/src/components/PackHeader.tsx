import { useState } from "react";
import {
  Camera,
  ChevronDown,
  ChevronUp,
  Cpu,
  Layers,
  Loader2,
  Monitor,
  Square,
} from "lucide-react";
import { useI18n } from "../i18n";
import type { BackendKind, McpState, PackDetail } from "../types/yep";

interface PackHeaderProps {
  pack: PackDetail;
  backend: BackendKind;
  headless: boolean;
  mcpState: McpState;
  runningTaskId: string | null;
  capturing: boolean;
  stopping: boolean;
  onBackendChange: (backend: BackendKind) => void;
  onHeadlessChange: (headless: boolean) => void;
  onCapturePreview: () => void;
  onStopTask: () => void;
  onToggleMcp: () => void;
}

const MAX_VISIBLE_TEMPLATES = 8;

export function PackHeader({
  pack,
  backend,
  headless,
  mcpState,
  runningTaskId,
  capturing,
  stopping,
  onBackendChange,
  onHeadlessChange,
  onCapturePreview,
  onStopTask,
  onToggleMcp,
}: PackHeaderProps) {
  const { t } = useI18n();
  const [templatesExpanded, setTemplatesExpanded] = useState(false);

  const [refW, refH] = pack.summary.reference_resolution;
  const visibleTemplates = templatesExpanded
    ? pack.features
    : pack.features.slice(0, MAX_VISIBLE_TEMPLATES);
  const hasMoreTemplates = pack.features.length > MAX_VISIBLE_TEMPLATES;

  const mcpLabel =
    mcpState === "running"
      ? t("pack.mcpRunning")
      : mcpState === "starting"
        ? t("pack.mcpStarting")
        : t("pack.mcpStopped");

  return (
    <section className="card pack-header">
      <div className="pack-header-top">
        <div className="pack-title-block">
          <div className="pack-title-row">
            <h1 className="pack-title">{pack.summary.name}</h1>
            <span className="badge badge-neutral">v{pack.summary.version}</span>
            <span className="badge badge-info">
              <Monitor size={12} />
              {t("pack.resolution", { width: refW, height: refH })}
            </span>
          </div>
          {pack.summary.description && (
            <p className="pack-desc">{pack.summary.description}</p>
          )}
        </div>
      </div>

      <div className="toolbar pack-toolbar">
        <div className="control-group">
          <label className="control-label" htmlFor="backend-select">
            {t("pack.backend")}
          </label>
          <select
            id="backend-select"
            className="select-input"
            value={backend}
            onChange={(e) => onBackendChange(e.target.value as BackendKind)}
          >
            <option value="cdp">{t("pack.backends.cdp")}</option>
            <option value="windows">{t("pack.backends.windows")}</option>
            <option value="mock">{t("pack.backends.mock")}</option>
          </select>
        </div>

        {backend === "cdp" && (
          <label className="toggle-inline" title={t("pack.headlessTooltip")}>
            <input
              type="checkbox"
              className="toggle-checkbox"
              checked={headless}
              onChange={(e) => onHeadlessChange(e.target.checked)}
            />
            <span className="toggle-track" aria-hidden="true">
              <span className="toggle-thumb" />
            </span>
            <span className="toggle-text">{t("pack.headless")}</span>
          </label>
        )}

        <div className="toolbar-spacer" />

        <div className="toolbar-actions">
          <button
            type="button"
            className="btn secondary"
            onClick={onCapturePreview}
            disabled={capturing}
          >
            {capturing ? <Loader2 size={14} className="spin" /> : <Camera size={14} />}
            <span>{capturing ? t("pack.capturing") : t("pack.capturePreview")}</span>
          </button>

          <button
            type="button"
            className={`btn ${runningTaskId ? "danger" : "secondary"}`}
            onClick={onStopTask}
            disabled={stopping || !runningTaskId}
          >
            {stopping ? <Loader2 size={14} className="spin" /> : <Square size={13} />}
            <span>{stopping ? t("pack.stopping") : t("pack.stopTask")}</span>
          </button>

          <button
            type="button"
            className={`btn mcp-btn ${mcpState === "running" ? "mcp-active" : "secondary"}`}
            onClick={onToggleMcp}
            disabled={mcpState === "starting"}
            title={
              mcpState === "running"
                ? t("pack.mcpTooltipStop")
                : t("pack.mcpTooltipStart")
            }
          >
            <span className={`status-dot ${mcpState}`} />
            <Cpu size={14} />
            <span>
              {t("pack.mcp")}: {mcpLabel}
            </span>
          </button>
        </div>
      </div>

      <div className="templates-bar">
        <span className="templates-label">
          <Layers size={13} />
          {t("pack.templates")}
          {pack.features.length > 0 && (
            <span className="templates-count">({pack.features.length})</span>
          )}
        </span>
        {pack.features.length === 0 ? (
          <span className="templates-empty">{t("pack.noTemplates")}</span>
        ) : (
          <div className="templates-chips">
            {visibleTemplates.map((feat) => (
              <span key={feat} className="chip">
                {feat}
              </span>
            ))}
            {hasMoreTemplates && (
              <button
                type="button"
                className="chip chip-action"
                onClick={() => setTemplatesExpanded((v) => !v)}
              >
                {templatesExpanded ? (
                  <>
                    <ChevronUp size={12} />
                    {t("pack.collapseTemplates")}
                  </>
                ) : (
                  <>
                    <ChevronDown size={12} />
                    {t("pack.showAllTemplates")} (+
                    {pack.features.length - MAX_VISIBLE_TEMPLATES})
                  </>
                )}
              </button>
            )}
          </div>
        )}
      </div>
    </section>
  );
}
