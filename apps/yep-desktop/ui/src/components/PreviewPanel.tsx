import { useState } from "react";
import {
  Camera,
  Eye,
  EyeOff,
  Image as ImageIcon,
  Loader2,
  Trash2,
  X,
} from "lucide-react";
import { useI18n } from "../i18n";
import type { DebugBoxOverlay, PreviewFrame } from "../types/yep";

interface PreviewPanelProps {
  preview: PreviewFrame | null;
  boxes: DebugBoxOverlay[];
  capturing: boolean;
  onRecapture: () => void;
  onClearBoxes: () => void;
  onClose?: () => void;
}

export function PreviewPanel({
  preview,
  boxes,
  capturing,
  onRecapture,
  onClearBoxes,
  onClose,
}: PreviewPanelProps) {
  const { t } = useI18n();
  const [showOverlays, setShowOverlays] = useState(true);

  return (
    <section className="card preview-panel">
      <div className="panel-header">
        <div className="panel-title-group">
          <ImageIcon size={15} />
          <h2 className="panel-title">{t("preview.title")}</h2>
          {preview && (
            <span className="badge badge-neutral">
              {t("preview.dimensions", {
                width: preview.width,
                height: preview.height,
              })}
            </span>
          )}
          {boxes.length > 0 && (
            <span className="badge badge-info">
              {t("preview.overlays", { count: boxes.length })}
            </span>
          )}
        </div>

        <div className="panel-actions">
          {boxes.length > 0 && (
            <>
              <button
                type="button"
                className="btn ghost sm"
                onClick={() => setShowOverlays((v) => !v)}
                title={showOverlays ? t("preview.hideOverlays") : t("preview.showOverlays")}
              >
                {showOverlays ? <EyeOff size={13} /> : <Eye size={13} />}
                <span>
                  {showOverlays ? t("preview.hideOverlays") : t("preview.showOverlays")}
                </span>
              </button>
              <button
                type="button"
                className="btn ghost sm"
                onClick={onClearBoxes}
                title={t("preview.clearBoxes")}
              >
                <Trash2 size={13} />
                <span>{t("preview.clearBoxes")}</span>
              </button>
            </>
          )}
          <button
            type="button"
            className="btn secondary sm"
            onClick={onRecapture}
            disabled={capturing}
          >
            {capturing ? <Loader2 size={13} className="spin" /> : <Camera size={13} />}
            <span>{t("preview.recapture")}</span>
          </button>
          {preview && onClose && (
            <button
              type="button"
              className="icon-btn"
              onClick={onClose}
              title={t("preview.close")}
              aria-label={t("preview.close")}
            >
              <X size={15} />
            </button>
          )}
        </div>
      </div>

      {preview ? (
        <div className="preview-stage">
          <div className="preview-wrap">
            <img
              className="preview-img"
              src={`data:image/png;base64,${preview.png_base64}`}
              alt={t("preview.altText")}
            />
            {showOverlays &&
              boxes.map((box, idx) => {
                const color = box.color ?? "#22c55e";
                return (
                  <div
                    key={`${idx}-${box.x}-${box.y}`}
                    className="debug-box"
                    style={{
                      left: `${box.x * 100}%`,
                      top: `${box.y * 100}%`,
                      width: `${box.width * 100}%`,
                      height: `${box.height * 100}%`,
                      borderColor: color,
                    }}
                  >
                    {box.label && (
                      <span
                        className="debug-box-label"
                        style={{ backgroundColor: color }}
                      >
                        {box.label}
                      </span>
                    )}
                  </div>
                );
              })}
          </div>
        </div>
      ) : (
        <div className="empty-state compact">
          <ImageIcon size={28} className="muted-icon" />
          <div className="empty-title">{t("preview.emptyTitle")}</div>
          <div className="empty-desc">{t("preview.emptyDesc")}</div>
        </div>
      )}
    </section>
  );
}
