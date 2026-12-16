import { useMemo, useState } from "react";
import {
  Box,
  Globe,
  Moon,
  RefreshCw,
  Search,
  Sparkles,
  Sun,
} from "lucide-react";
import { SUPPORTED_LOCALES, useI18n } from "../i18n";
import type { PackSummary, ThemeMode } from "../types/yep";

interface SidebarProps {
  packs: PackSummary[];
  selectedPackId: string | null;
  loadingPacks: boolean;
  theme: ThemeMode;
  onSelectPack: (root: string) => void;
  onRefreshPacks: () => void;
  onToggleTheme: () => void;
}

export function Sidebar({
  packs,
  selectedPackId,
  loadingPacks,
  theme,
  onSelectPack,
  onRefreshPacks,
  onToggleTheme,
}: SidebarProps) {
  const { locale, setLocale, t } = useI18n();
  const [query, setQuery] = useState("");

  const filteredPacks = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return packs;
    return packs.filter(
      (p) =>
        p.name.toLowerCase().includes(q) ||
        p.id.toLowerCase().includes(q) ||
        (p.description?.toLowerCase().includes(q) ?? false)
    );
  }, [packs, query]);

  return (
    <aside className="sidebar">
      <div className="sidebar-brand">
        <div className="brand-mark">
          <Sparkles size={18} />
        </div>
        <div className="brand-text">
          <div className="brand-name">yep</div>
          <div className="brand-sub">{t("app.subtitle")}</div>
        </div>
        <span className="brand-version">{t("app.version")}</span>
      </div>

      <div className="sidebar-section-header">
        <span className="sidebar-section-title">{t("sidebar.gamePacks")}</span>
        <button
          type="button"
          className="icon-btn"
          onClick={onRefreshPacks}
          disabled={loadingPacks}
          title={t("sidebar.refreshPacks")}
          aria-label={t("sidebar.refreshPacks")}
        >
          <RefreshCw size={14} className={loadingPacks ? "spin" : ""} />
        </button>
      </div>

      <div className="search-box">
        <Search size={14} className="search-icon" />
        <input
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={t("sidebar.searchPlaceholder")}
          aria-label={t("sidebar.searchPlaceholder")}
        />
      </div>

      <div className="pack-list">
        {packs.length === 0 ? (
          <div className="sidebar-empty">
            <Box size={22} className="muted-icon" />
            <div className="sidebar-empty-title">{t("sidebar.noPacks")}</div>
            <div className="sidebar-empty-hint">{t("sidebar.noPacksHint")}</div>
          </div>
        ) : filteredPacks.length === 0 ? (
          <div className="sidebar-empty">
            <div className="sidebar-empty-hint">{t("sidebar.noMatchingPacks")}</div>
          </div>
        ) : (
          filteredPacks.map((pack) => {
            const active = selectedPackId === pack.id;
            const taskLabel =
              pack.task_count === 1
                ? t("sidebar.tasksCountOne")
                : t("sidebar.tasksCount", { count: pack.task_count });
            return (
              <button
                key={pack.id}
                type="button"
                className={`pack-item ${active ? "active" : ""}`}
                onClick={() => onSelectPack(pack.root)}
              >
                <div className="pack-item-top">
                  <span className="pack-item-name">{pack.name}</span>
                  <span className="pack-item-ver">v{pack.version}</span>
                </div>
                <div className="pack-item-meta">
                  <span className="pack-item-id">{pack.id}</span>
                  <span className="pack-item-count">{taskLabel}</span>
                </div>
              </button>
            );
          })
        )}
      </div>

      <div className="sidebar-footer">
        <div className="footer-control">
          <span className="footer-label">
            <Globe size={13} />
            {t("sidebar.language")}
          </span>
          <div className="segmented">
            {SUPPORTED_LOCALES.map((item) => (
              <button
                key={item.code}
                type="button"
                className={`segmented-btn ${locale === item.code ? "active" : ""}`}
                onClick={() => setLocale(item.code)}
                title={item.label}
              >
                {item.shortLabel}
              </button>
            ))}
          </div>
        </div>

        <div className="footer-control">
          <span className="footer-label">
            {theme === "dark" ? <Moon size={13} /> : <Sun size={13} />}
            {t("sidebar.theme")}
          </span>
          <button
            type="button"
            className="theme-toggle-btn"
            onClick={onToggleTheme}
          >
            {theme === "dark" ? t("sidebar.themeDark") : t("sidebar.themeLight")}
          </button>
        </div>
      </div>
    </aside>
  );
}
