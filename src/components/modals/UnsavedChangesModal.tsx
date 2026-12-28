import { useI18n } from "../../i18n";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ModalDialog } from "../ui/ModalDialog";

export type UnsavedActionKind =
  | "close-window"
  | "return-welcome"
  | "new-project"
  | "open-project"
  | "open-recent"
  | "import-ao3";

export interface UnsavedChangesModalProps {
  open: boolean;
  projectTitle: string;
  isNeverSaved: boolean;
  actionKind: UnsavedActionKind | null;
  saving?: boolean;
  onSaveAndContinue: () => void;
  onDiscardAndContinue: () => void;
  onCancel: () => void;
}

function actionVerb(kind: UnsavedActionKind | null) {
  switch (kind) {
    case "close-window":
      return {
        title: "unsaved.closeTitle",
        discardLabel: "unsaved.closeDiscard",
        saveLabel: "unsaved.closeSave",
      } as const;
    case "return-welcome":
      return {
        title: "unsaved.welcomeTitle",
        discardLabel: "unsaved.welcomeDiscard",
        saveLabel: "unsaved.welcomeSave",
      } as const;
    case "new-project":
      return {
        title: "unsaved.newTitle",
        discardLabel: "unsaved.newDiscard",
        saveLabel: "unsaved.newSave",
      } as const;
    case "open-project":
    case "open-recent":
      return {
        title: "unsaved.openTitle",
        discardLabel: "unsaved.openDiscard",
        saveLabel: "unsaved.openSave",
      } as const;
    case "import-ao3":
      return {
        title: "unsaved.importTitle",
        discardLabel: "unsaved.importDiscard",
        saveLabel: "unsaved.importSave",
      } as const;
    default:
      return {
        title: "unsaved.defaultTitle",
        discardLabel: "unsaved.defaultDiscard",
        saveLabel: "unsaved.defaultSave",
      } as const;
  }
}

export function UnsavedChangesModal({
  open,
  projectTitle,
  isNeverSaved,
  actionKind,
  saving = false,
  onSaveAndContinue,
  onDiscardAndContinue,
  onCancel,
}: UnsavedChangesModalProps) {
  const { t } = useI18n();
  const copy = actionVerb(actionKind);
  const safeTitle = projectTitle.trim() || t("unsaved.untitled");

  return (
    <ModalDialog
      open={open}
      onClose={() => {
        if (!saving) onCancel();
      }}
      size="sm"
      icon="warning"
      title={t(copy.title)}
      subtitle={t("unsaved.subtitle", { title: safeTitle })}
      closeOnBackdrop={false}
      className="unsaved-modal"
      footer={
        <div className="unsaved-modal__footer">
          <Button
            variant="outlined"
            className="m3-btn--elevated-outline"
            disabled={saving}
            onClick={onCancel}
          >
            {t("common.cancel")}
          </Button>
          <div className="unsaved-modal__actions">
            <Button
              variant="outlined"
              className="m3-btn--danger-outline"
              disabled={saving}
              onClick={onDiscardAndContinue}
            >
              {t(copy.discardLabel)}
            </Button>
            <Button
              variant="primary"
              icon="save"
              disabled={saving}
              onClick={onSaveAndContinue}
            >
              {saving ? t("unsaved.saving") : t(copy.saveLabel)}
            </Button>
          </div>
        </div>
      }
    >
      <div className="unsaved-modal__body">
        <div className="modal-alert is-warning" role="alert">
          <Icon name="warning" size={18} />
          <div className="modal-alert__body">
            <p className="modal-alert__title">
              {isNeverSaved
                ? t("unsaved.neverSavedTitle")
                : t("unsaved.editedTitle")}
            </p>
            <p className="modal-alert__desc">
              {isNeverSaved
                ? t("unsaved.neverSavedDesc")
                : t("unsaved.editedDesc")}
            </p>
          </div>
        </div>
      </div>
    </ModalDialog>
  );
}
