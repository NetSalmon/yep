import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowDownToLine,
  Copy,
  Search,
  Terminal,
  Trash2,
} from "lucide-react";
import { useI18n } from "../i18n";
import type { LogEntry, LogLevel } from "../types/yep";

interface LogConsoleProps {
  logs: LogEntry[];
  onClear: () => void;
  onCopied: () => void;
}

type FilterLevel = "all" | LogLevel;

export function LogConsole({ logs, onClear, onCopied }: LogConsoleProps) {
  const { t } = useI18n();
  const [levelFilter, setLevelFilter] = useState<FilterLevel>("all");
  const [search, setSearch] = useState("");
  const [autoScroll, setAutoScroll] = useState(true);
  const scrollRef = useRef<HTMLDivElement | null>(null);

  const filteredLogs = useMemo(() => {
    const q = search.trim().toLowerCase();
    return logs.filter((entry) => {
      if (levelFilter !== "all" && entry.level !== levelFilter) return false;
      if (!q) return true;
      return (
        entry.message.toLowerCase().includes(q) ||
        (entry.detail?.toLowerCase().includes(q) ?? false)
      );
    });
  }, [logs, levelFilter, search]);

  useEffect(() => {
    if (autoScroll && scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [filteredLogs, autoScroll]);

  const handleCopy = async () => {
    const text = filteredLogs
      .map((l) =>
        `[${l.timestamp}] [${l.level.toUpperCase()}] ${l.message}${l.detail ? ` ${l.detail}` : ""}`
      )
      .join("\n");
    try {
      await navigator.clipboard.writeText(text);
      onCopied();
    } catch {
      // clipboard API may be unavailable in restricted contexts
    }
  };

  const levels: { value: FilterLevel; label: string }[] = [
    { value: "all", label: t("logs.levelAll") },
    { value: "info", label: t("logs.levelInfo") },
    { value: "warn", label: t("logs.levelWarn") },
    { value: "error", label: t("logs.levelError") },
    { value: "debug", label: t("logs.levelDebug") },
  ];

  return (
    <section className="card log-console">
      <div className="panel-header">
        <div className="panel-title-group">
          <Terminal size={15} />
          <h2 className="panel-title">{t("logs.title")}</h2>
          <span className="badge badge-neutral">{filteredLogs.length}</span>
        </div>

        <div className="panel-actions log-toolbar">
          <div className="segmented sm">
            {levels.map((lvl) => (
              <button
                key={lvl.value}
                type="button"
                className={`segmented-btn ${levelFilter === lvl.value ? "active" : ""}`}
                onClick={() => setLevelFilter(lvl.value)}
              >
                {lvl.label}
              </button>
            ))}
          </div>

          <div className="search-box compact">
            <Search size={13} className="search-icon" />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder={t("logs.searchPlaceholder")}
              aria-label={t("logs.searchPlaceholder")}
            />
          </div>

          <button
            type="button"
            className={`btn ghost sm ${autoScroll ? "active-toggle" : ""}`}
            onClick={() => setAutoScroll((v) => !v)}
            title={t("logs.autoScroll")}
          >
            <ArrowDownToLine size={13} />
            <span>{t("logs.autoScroll")}</span>
          </button>

          <button
            type="button"
            className="btn ghost sm"
            onClick={handleCopy}
            disabled={filteredLogs.length === 0}
            title={t("logs.copy")}
          >
            <Copy size={13} />
            <span>{t("logs.copy")}</span>
          </button>

          <button
            type="button"
            className="btn ghost sm"
            onClick={onClear}
            disabled={logs.length === 0}
            title={t("logs.clear")}
          >
            <Trash2 size={13} />
            <span>{t("logs.clear")}</span>
          </button>
        </div>
      </div>

      <div className="logs-viewport" ref={scrollRef}>
        {logs.length === 0 ? (
          <div className="logs-empty">{t("logs.empty")}</div>
        ) : filteredLogs.length === 0 ? (
          <div className="logs-empty">{t("logs.emptyFiltered")}</div>
        ) : (
          filteredLogs.map((entry) => (
            <div key={entry.id} className={`log-line log-${entry.level}`}>
              <span className="log-time">{entry.timestamp}</span>
              <span className={`log-level-tag level-${entry.level}`}>
                {entry.level.toUpperCase()}
              </span>
              <span className="log-msg">
                {entry.message}
                {entry.detail && <span className="log-detail">{entry.detail}</span>}
              </span>
            </div>
          ))
        )}
      </div>
    </section>
  );
}
