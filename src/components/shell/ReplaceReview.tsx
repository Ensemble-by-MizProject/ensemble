import { useCallback, useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { useI18n } from "../../i18n";
import type { SearchOptions, SearchTarget } from "../../lib/projectSearch";
import { api } from "../../lib/tauri";
import type { WorkspaceStateDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";
import { ModalDialog } from "../ui/ModalDialog";

interface Props {
  workspace: WorkspaceStateDto;
  options: SearchOptions;
  replacement: string;
  target?: SearchTarget;
  onApply: (payload: Uint8Array) => Promise<void>;
  onDone: (count: number) => void;
  onCancel: () => void;
}

interface Plan {
  payload: Uint8Array;
  count: number;
  documents: number;
}

export function ReplaceReview(props: Props) {
  const { t } = useI18n();
  const [{ workspace, target, options, replacement }] = useState(props);
  const [plan, setPlan] = useState<Plan | null>(null);
  const [failed, setFailed] = useState(false);
  const [saving, setSaving] = useState(false);
  const [retry, setRetry] = useState(0);
  const { onCancel } = props;
  const close = useCallback(() => { if (!saving) onCancel(); }, [saving, onCancel]);

  useEffect(() => {
    let active = true;
    let worker: Worker;
    setFailed(false);
    setPlan(null);

    function send<T>(request: object, transfer: Transferable[] = []) {
      return new Promise<T>((resolve, reject) => {
        worker.onmessage = event => resolve(event.data);
        worker.onerror = reject;
        worker.onmessageerror = reject;
        worker.postMessage(request, transfer);
      });
    }

    async function prepare() {
      worker = new Worker(new URL("../../lib/projectSearch.worker.ts", import.meta.url), { type: "module" });
      const ids: (string | null)[] = target ? [target.chapterId]
        : options.scope === "css" ? [null] : workspace.chapters.map(ch => ch.id);
      if (!target && options.scope === "all") ids.push(null);
      for (const chapterId of ids) {
        const body = chapterId === null ? workspace.metadata?.workSkinCss ?? ""
          : chapterId === workspace.activeChapter?.id ? workspace.activeChapter.html
          : await api.readSearchChapter(chapterId);
        if (!active) return;
        const scope = target?.mode ?? (chapterId === null ? "css" : options.scope);
        const accepted = await send<boolean>({
          body, options: { ...options, scope }, chapterId, replacement, target: target?.hit,
        }, body instanceof ArrayBuffer ? [body] : []);
        if (!active) return;
        if (!accepted) throw new Error("Search result changed.");
      }
      const result = await send<Plan>({ activeId: workspace.activeChapter?.id });
      if (active) setPlan(result);
    }
    void prepare().catch(() => {
      if (active) setFailed(true);
    }).finally(() => worker?.terminate());
    return () => { active = false; worker?.terminate(); };
  }, [workspace, target, options, replacement, retry]);

  async function apply() {
    if (!plan?.count || saving) return;
    setSaving(true);
    try {
      await props.onApply(plan.payload);
      props.onDone(plan.count);
    } catch {
      setFailed(true);
      setSaving(false);
    }
  }

  const scope = target?.mode ?? options.scope;
  return createPortal(
    <ModalDialog open size="sm" icon="find_replace" className="search-review"
      title={t(target ? "editor.find.replaceBtn" : "editor.find.replaceAllBtn")}
      subtitle={t(scope === "all" ? "projectSearch.allFormats" : `editor.tab.${scope}`)}
      onClose={close} footer={<>
        <Button variant="text" disabled={saving} onClick={close}>{t("common.cancel")}</Button>
        {failed ? <Button variant="primary" onClick={() => setRetry(v => v + 1)}>{t("common.retry")}</Button>
          : <Button variant="primary" disabled={!plan?.count || saving} onClick={apply}>
              {t(target ? "editor.find.replaceBtn" : "editor.find.replaceAllBtn")}
            </Button>}
      </>}>
      <div className="replace-summary" role="status">
        {failed ? t("projectSearch.replaceError")
          : !plan || saving ? <M3LoadingIndicator size="md" label={t(saving ? "projectSearch.saving" : "projectSearch.preparing")} />
          : !plan.count ? t("projectSearch.unchanged")
          : <>
              <p>{t("projectSearch.changes", { count: plan.count, documents: plan.documents })}</p>
              <p><del>{target?.hit.match ?? options.query}</del> <ins>{replacement || t("projectSearch.delete")}</ins></p>
              <p>{t("projectSearch.backup")}</p>
            </>}
      </div>
    </ModalDialog>, document.body,
  );
}
