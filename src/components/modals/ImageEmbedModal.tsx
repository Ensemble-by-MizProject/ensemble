import { useEffect, useId, useState } from "react";
import { useI18n } from "../../i18n";
import { api, copyToClipboard } from "../../lib/tauri";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ModalDialog } from "../ui/ModalDialog";

export interface ImageEmbedModalProps {
  open: boolean;
  onClose: () => void;
  onInsertHtml?: (html: string) => void;
  canInsert?: boolean;
}

function validateImageFields(
  url: string,
  widthRaw: string,
  heightRaw: string,
): {
  errorKey:
    | ""
    | "image.errUrlEmpty"
    | "image.errUrlInvalid"
    | "image.errUrlHttp"
    | "image.errUrlHost"
    | "image.errWidth"
    | "image.errHeight";
  width?: number;
  height?: number;
} {
  const trimmed = url.trim();
  if (!trimmed) {
    return { errorKey: "image.errUrlEmpty" };
  }

  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return { errorKey: "image.errUrlInvalid" };
  }

  if (parsed.protocol !== "https:") {
    return { errorKey: "image.errUrlHttp" };
  }

  if (!parsed.hostname) {
    return { errorKey: "image.errUrlHost" };
  }

  let width: number | undefined;
  if (widthRaw.trim()) {
    const w = Number(widthRaw.trim());
    if (!Number.isInteger(w) || w <= 0) {
      return { errorKey: "image.errWidth" };
    }
    width = w;
  }

  let height: number | undefined;
  if (heightRaw.trim()) {
    const h = Number(heightRaw.trim());
    if (!Number.isInteger(h) || h <= 0) {
      return { errorKey: "image.errHeight" };
    }
    height = h;
  }

  return { errorKey: "", width, height };
}

export function ImageEmbedModal({
  open,
  onClose,
  onInsertHtml,
  canInsert = true,
}: ImageEmbedModalProps) {
  const { t } = useI18n();
  const baseId = useId();
  const urlInputId = `${baseId}-url`;
  const altInputId = `${baseId}-alt`;
  const widthInputId = `${baseId}-width`;
  const heightInputId = `${baseId}-height`;

  const [url, setUrl] = useState("");
  const [alt, setAlt] = useState("");
  const [widthRaw, setWidthRaw] = useState("");
  const [heightRaw, setHeightRaw] = useState("");
  const [touched, setTouched] = useState(false);

  const [generatedHtml, setGeneratedHtml] = useState("");
  const [backendError, setBackendError] = useState("");
  const [previewLoadError, setPreviewLoadError] = useState(false);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!open) return;
    setUrl("");
    setAlt("");
    setWidthRaw("");
    setHeightRaw("");
    setTouched(false);
    setGeneratedHtml("");
    setBackendError("");
    setPreviewLoadError(false);
    setCopied(false);
  }, [open]);

  const validation = validateImageFields(url, widthRaw, heightRaw);
  const validationError = validation.errorKey ? t(validation.errorKey) : "";
  const visibleError =
    (touched || url.trim().length > 0 ? validationError : "") || backendError;

  useEffect(() => {
    if (!open) return;
    if (validation.errorKey) {
      setGeneratedHtml("");
      setBackendError("");
      return;
    }

    let cancelled = false;
    setPreviewLoadError(false);
    api
      .generateImageEmbedHtml(url.trim(), alt.trim(), validation.width, validation.height)
      .then((html) => {
        if (!cancelled) {
          setGeneratedHtml(html);
          setBackendError("");
        }
      })
      .catch((err) => {
        if (!cancelled) {
          setGeneratedHtml("");
          setBackendError(
            err instanceof Error ? err.message : String(err || t("image.errGenerate")),
          );
        }
      });

    return () => {
      cancelled = true;
    };
  }, [open, url, alt, validation.errorKey, validation.width, validation.height, t]);

  const handleCopyHtml = async () => {
    if (!generatedHtml || validation.errorKey) return;
    try {
      await copyToClipboard(generatedHtml);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      setBackendError(t("image.errCopy"));
    }
  };

  const handleInsert = () => {
    setTouched(true);
    if (!generatedHtml || validation.errorKey || !onInsertHtml || !canInsert) return;
    onInsertHtml(generatedHtml);
    onClose();
  };

  const canUseOutput = Boolean(generatedHtml) && !validation.errorKey && !backendError;

  return (
    <ModalDialog
      open={open}
      onClose={onClose}
      title={t("image.modalTitle")}
      subtitle={t("image.modalSubtitle")}
      icon="image"
      size="md"
      footer={
        <>
          <Button variant="text" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button
            variant="outlined"
            icon={copied ? "check" : "content_copy"}
            disabled={!canUseOutput}
            onClick={() => void handleCopyHtml()}
          >
            {copied ? t("image.copiedHtml") : t("image.copyHtml")}
          </Button>
          <Button
            variant="primary"
            icon="add_photo_alternate"
            disabled={!canUseOutput || !onInsertHtml || !canInsert}
            onClick={handleInsert}
          >
            {t("image.insertBtn")}
          </Button>
        </>
      }
    >
      <div className="modal-form">
        <div className={`form-field${visibleError ? " has-error" : ""}`}>
          <label htmlFor={urlInputId} className="form-field__label">
            {t("image.urlLabel")}
          </label>
          <input
            id={urlInputId}
            type="url"
            className="form-input"
            value={url}
            onChange={(e) => {
              setUrl(e.target.value);
              setTouched(true);
            }}
            onBlur={() => setTouched(true)}
            placeholder="https://example.org/artwork/chapter-1-header.png"
            aria-invalid={Boolean(visibleError) || undefined}
            aria-describedby={visibleError ? `${urlInputId}-error` : `${urlInputId}-help`}
          />
          {visibleError ? (
            <div id={`${urlInputId}-error`} className="form-field__error" role="alert">
              <Icon name="error" size={14} />
              <span>{visibleError}</span>
            </div>
          ) : (
            <span id={`${urlInputId}-help`} className="form-field__helper">
              {t("image.urlHelper")}
            </span>
          )}
        </div>

        <div className="form-field">
          <label htmlFor={altInputId} className="form-field__label">
            {t("image.altLabel")}
          </label>
          <input
            id={altInputId}
            type="text"
            className="form-input"
            value={alt}
            onChange={(e) => setAlt(e.target.value)}
            placeholder={t("image.altPlaceholder")}
          />
        </div>

        <div className="modal-grid-2">
          <div className="form-field">
            <label htmlFor={widthInputId} className="form-field__label">
              {t("image.widthLabel")}
            </label>
            <input
              id={widthInputId}
              type="number"
              min={1}
              step={1}
              className="form-input"
              value={widthRaw}
              onChange={(e) => {
                setWidthRaw(e.target.value);
                setTouched(true);
              }}
              placeholder={t("image.autoPlaceholder")}
            />
          </div>

          <div className="form-field">
            <label htmlFor={heightInputId} className="form-field__label">
              {t("image.heightLabel")}
            </label>
            <input
              id={heightInputId}
              type="number"
              min={1}
              step={1}
              className="form-input"
              value={heightRaw}
              onChange={(e) => {
                setHeightRaw(e.target.value);
                setTouched(true);
              }}
              placeholder={t("image.autoPlaceholder")}
            />
          </div>
        </div>

        <div className="embed-preview-block">
          <div className="embed-preview-block__header">
            <span className="embed-preview-block__label">{t("image.previewLabel")}</span>
          </div>
          <pre className="embed-code-preview">
            <code>
              {canUseOutput
                ? generatedHtml
                : '<img src="https://..." alt="..." />'}
            </code>
          </pre>

          {canUseOutput && (
            <div className="embed-visual-preview">
              {previewLoadError ? (
                <div className="embed-visual-preview__fallback">
                  <Icon name="broken_image" size={20} />
                  <span>
                    {t("image.previewFallback")}
                  </span>
                </div>
              ) : (
                <img
                  src={url.trim()}
                  alt={alt.trim() || t("image.previewAlt")}
                  width={validation.width}
                  height={validation.height}
                  className="embed-visual-preview__img"
                  onError={() => setPreviewLoadError(true)}
                />
              )}
            </div>
          )}
        </div>
      </div>
    </ModalDialog>
  );
}
