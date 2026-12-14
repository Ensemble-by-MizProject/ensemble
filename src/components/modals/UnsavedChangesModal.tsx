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

function actionVerb(kind: UnsavedActionKind | null): {
  title: string;
  discardLabel: string;
  saveLabel: string;
} {
  switch (kind) {
    case "close-window":
      return {
        title: "Close Ensemble?",
        discardLabel: "Discard & Close",
        saveLabel: "Save & Close",
      };
    case "return-welcome":
      return {
        title: "Return to Welcome Screen?",
        discardLabel: "Discard & Leave",
        saveLabel: "Save & Leave",
      };
    case "new-project":
      return {
        title: "Create New Project?",
        discardLabel: "Discard & Create New",
        saveLabel: "Save & Create New",
      };
    case "open-project":
    case "open-recent":
      return {
        title: "Open Another Project?",
        discardLabel: "Discard & Open",
        saveLabel: "Save & Open",
      };
    case "import-ao3":
      return {
        title: "Save or Discard Current Work?",
        discardLabel: "Discard & Import",
        saveLabel: "Save & Import",
      };
    default:
      return {
        title: "Unsaved Changes",
        discardLabel: "Discard Changes",
        saveLabel: "Save Changes",
      };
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
  const copy = actionVerb(actionKind);
  const safeTitle = projectTitle.trim() || "Untitled Work";

  return (
    <ModalDialog
      open={open}
      onClose={() => {
        if (!saving) onCancel();
      }}
      size="sm"
      icon="warning"
      title={copy.title}
      subtitle={`"${safeTitle}" has unsaved changes`}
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
            Cancel
          </Button>
          <div className="unsaved-modal__actions">
            <Button
              variant="outlined"
              className="m3-btn--danger-outline"
              disabled={saving}
              onClick={onDiscardAndContinue}
            >
              {copy.discardLabel}
            </Button>
            <Button
              variant="primary"
              icon="save"
              disabled={saving}
              onClick={onSaveAndContinue}
            >
              {saving ? "Saving..." : copy.saveLabel}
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
                ? "This project has never been saved to disk"
                : "You have unsaved edits since your last save"}
            </p>
            <p className="modal-alert__desc">
              {isNeverSaved
                ? "Continuing without saving will permanently discard your draft, chapters, and Work Skin CSS."
                : "Edits made since your last .ao3proj save will be lost if you do not save first."}
            </p>
          </div>
        </div>
      </div>
    </ModalDialog>
  );
}
