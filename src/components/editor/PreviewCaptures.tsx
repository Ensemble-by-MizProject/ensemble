import { useCallback, useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { useI18n } from "../../i18n";
import { api, type PreviewCapture } from "../../lib/tauri";
import type { ChapterSummaryDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ModalDialog } from "../ui/ModalDialog";

export function PreviewCaptures({ chapters }: { chapters: ChapterSummaryDto[] }) {
  const { t } = useI18n();
  const [shots, setShots] = useState<PreviewCapture[]>([]);
  const [selected, select] = useState<PreviewCapture | null>(null);
  const [actualSize, setActualSize] = useState(false);
  const close = useCallback(() => {
    select(null);
    setActualSize(false);
  }, []);

  useEffect(() => {
    const listener = api.onPreviewCaptured((shot) => {
      setShots((prev) => [shot, ...prev].slice(0, 6));
    });
    return () => { void listener.then((stop) => stop()); };
  }, []);

  useEffect(() => {
    const belongs = (shot: PreviewCapture) => chapters.some((ch) => ch.id === shot.chapterId);
    setShots((prev) => prev.filter(belongs));
    if (selected && !belongs(selected)) close();
  }, [chapters, selected, close]);

  if (!shots.length) return null;
  const title = t("editor.preview.captures");
  return (
    <>
      <button type="button" className="editor-bar-chip" title={title} aria-label={title}
        onClick={() => select(shots[0])}>
        <Icon name="photo_library" size={16} />
        {shots.length}
      </button>
      {selected && createPortal(
        <ModalDialog open onClose={close} title={title} icon="photo_library" size="xl"
          subtitle={`${selected.title} · ${selected.width} × ${selected.height} · ${selected.theme}`}
          headerActions={
            <Button variant="tonal" size="sm" onClick={() => setActualSize((v) => !v)}>
              {actualSize ? t("editor.preview.fit") : "1:1"}
            </Button>
          }
          footer={shots.length > 1 && (
            <div className="capture-options">
              {shots.map((shot, i) => (
                <Button key={i} size="sm" variant={shot === selected ? "tonal" : "text"}
                  aria-pressed={shot === selected} title={shot.title} onClick={() => select(shot)}>
                  {shot.width} × {shot.height} · {shot.theme}
                </Button>
              ))}
            </div>
          )}
        >
          <div className="capture-viewport" tabIndex={0}>
            <img alt={selected.title || title} src={`data:image/png;base64,${selected.png}`}
              className={actualSize ? "is-full" : ""} />
          </div>
        </ModalDialog>, document.body,
      )}
    </>
  );
}
