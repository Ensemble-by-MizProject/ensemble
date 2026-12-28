import { useEffect, useId, useMemo, useState } from "react";
import { useI18n } from "../../i18n";
import { saveProjectDialog } from "../../lib/tauri";
import type { ProjectMetadataDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ModalDialog } from "../ui/ModalDialog";
import { TagAutocompleteInput } from "../ui/TagAutocompleteInput";
import { DraftBackdrop } from "./DraftBackdrop";

export interface NewProjectWizardResult {
  metadata: Partial<ProjectMetadataDto>;
  firstChapterTitle: string;
  savePath?: string | null;
}

export interface NewProjectWizardModalProps {
  open: boolean;
  onClose: () => void;
  autocompleteEnabled?: boolean;
  useEffExtension?: boolean;
  onCreate: (result: NewProjectWizardResult) => Promise<void>;
}

const AO3_RATINGS = [
  { value: "Not Rated", short: "NR", descKey: "wizard.ratingDesc.nr" },
  { value: "General Audiences", short: "G", descKey: "wizard.ratingDesc.g" },
  { value: "Teen And Up Audiences", short: "T", descKey: "wizard.ratingDesc.t" },
  { value: "Mature", short: "M", descKey: "wizard.ratingDesc.m" },
  { value: "Explicit", short: "E", descKey: "wizard.ratingDesc.e" },
] as const;

const AO3_ARCHIVE_WARNINGS = [
  "Creator Chose Not To Use Archive Warnings",
  "Graphic Depictions Of Violence",
  "Major Character Death",
  "No Archive Warnings Apply",
  "Rape/Non-Con",
  "Underage",
];

const AO3_CATEGORIES = ["F/F", "F/M", "Gen", "M/M", "Multi", "Other"];

function toggleValue(list: string[], value: string): string[] {
  return list.includes(value)
    ? list.filter((item) => item !== value)
    : [...list, value];
}

function toggleWarning(list: string[], value: string): string[] {
  if (list.includes(value)) {
    return list.filter((item) => item !== value);
  }
  const CNTUAW = "Creator Chose Not To Use Archive Warnings";
  const NAWA = "No Archive Warnings Apply";
  let next = [...list, value];
  if (value === NAWA) {
    next = next.filter((item) => item !== CNTUAW);
  } else if (value === CNTUAW) {
    next = next.filter((item) => item !== NAWA);
  }
  return next;
}

function slugifyFileName(raw: string): string {
  const clean = raw
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 64);
  return clean || "untitled-work";
}

export function NewProjectWizardModal({
  open,
  onClose,
  autocompleteEnabled = true,
  useEffExtension = false,
  onCreate,
}: NewProjectWizardModalProps) {
  const { t } = useI18n();
  const baseId = useId();
  const titleId = `${baseId}-title`;
  const authorId = `${baseId}-author`;
  const chapterId = `${baseId}-chapter`;

  const steps = useMemo(
    () => [
      {
        id: 0,
        label: t("wizard.step.basics"),
        headline: t("wizard.step.basicsTitle"),
        desc: t("wizard.step.basicsDesc"),
        icon: "edit_document",
      },
      {
        id: 1,
        label: t("wizard.step.fandoms"),
        headline: t("wizard.step.fandomsTitle"),
        desc: t("wizard.step.fandomsDesc"),
        icon: "auto_awesome_mosaic",
      },
      {
        id: 2,
        label: t("wizard.step.cast"),
        headline: t("wizard.step.castTitle"),
        desc: t("wizard.step.castDesc"),
        icon: "group",
      },
      {
        id: 3,
        label: t("wizard.step.tags"),
        headline: t("wizard.step.tagsTitle"),
        desc: t("wizard.step.tagsDesc"),
        icon: "local_offer",
      },
      {
        id: 4,
        label: t("wizard.step.save"),
        headline: t("wizard.step.saveTitle"),
        desc: t("wizard.step.saveDesc"),
        icon: "folder_open",
      },
    ],
    [t],
  );

  const [step, setStep] = useState(0);
  const [maxVisited, setMaxVisited] = useState(0);
  const [title, setTitle] = useState("Untitled Work");
  const [author, setAuthor] = useState("Anonymous");
  const [rating, setRating] = useState("Not Rated");
  const [archiveWarnings, setArchiveWarnings] = useState<string[]>([
    "Creator Chose Not To Use Archive Warnings",
  ]);
  const [categories, setCategories] = useState<string[]>([]);
  const [fandoms, setFandoms] = useState<string[]>([]);
  const [characters, setCharacters] = useState<string[]>([]);
  const [relationships, setRelationships] = useState<string[]>([]);
  const [tags, setTags] = useState<string[]>([]);
  const [firstChapterTitle, setFirstChapterTitle] = useState("Chapter 1");
  const [saveMode, setSaveMode] = useState<"now" | "later">("now");
  const [savePath, setSavePath] = useState<string | null>(null);
  const [titleError, setTitleError] = useState("");
  const [submitError, setSubmitError] = useState("");
  const [pickingPath, setPickingPath] = useState(false);
  const [creating, setCreating] = useState(false);

  useEffect(() => {
    if (!open) return;
    setStep(0);
    setMaxVisited(0);
    setTitle("Untitled Work");
    setAuthor("Anonymous");
    setRating("Not Rated");
    setArchiveWarnings(["Creator Chose Not To Use Archive Warnings"]);
    setCategories([]);
    setFandoms([]);
    setCharacters([]);
    setRelationships([]);
    setTags([]);
    setFirstChapterTitle("Chapter 1");
    setSaveMode("now");
    setSavePath(null);
    setTitleError("");
    setSubmitError("");
    setPickingPath(false);
    setCreating(false);
  }, [open]);

  const activeStep = steps[step] ?? steps[0];
  const progressPercent = ((step + 1) / steps.length) * 100;
  const targetExt = useEffExtension ? "eff" : "ao3proj";

  const goToStep = (next: number) => {
    if (step === 0 && next > 0 && !title.trim()) {
      setTitleError(t("wizard.workTitleRequired"));
      return;
    }
    setTitleError("");
    setSubmitError("");
    setStep(next);
    setMaxVisited((prev) => Math.max(prev, next));
  };

  const handlePickSavePath = async () => {
    setPickingPath(true);
    setSubmitError("");
    try {
      const suggested = `${slugifyFileName(title)}.${targetExt}`;
      const chosen = await saveProjectDialog(suggested);
      if (chosen) {
        setSavePath(chosen);
        setSaveMode("now");
      }
    } catch (err) {
      setSubmitError(err instanceof Error ? err.message : String(err));
    } finally {
      setPickingPath(false);
    }
  };

  const handleCreate = async () => {
    const cleanTitle = title.trim();
    if (!cleanTitle) {
      setStep(0);
      setTitleError(t("wizard.workTitleRequired"));
      return;
    }
    setCreating(true);
    setSubmitError("");
    try {
      await onCreate({
        metadata: {
          title: cleanTitle,
          author: author.trim() || "Anonymous",
          rating,
          archiveWarnings,
          categories,
          fandoms,
          characters,
          relationships,
          tags,
        },
        firstChapterTitle: firstChapterTitle.trim() || "Chapter 1",
        savePath: saveMode === "now" ? savePath : null,
      });
      onClose();
    } catch (err) {
      setSubmitError(
        err instanceof Error ? err.message : String(err || t("wizard.createError")),
      );
    } finally {
      setCreating(false);
    }
  };

  return (
    <ModalDialog
      open={open}
      onClose={onClose}
      title={t("wizard.modalTitle")}
      subtitle={t("wizard.stepOf", { current: step + 1, total: steps.length })}
      icon="note_add"
      size="xl"
      className="modal-dialog--setup-wizard"
      footer={
        <div className="wizard-footer">
          <div className="wizard-footer__left">
            {step === 0 ? (
              <Button variant="text" onClick={onClose} disabled={creating}>
                {t("common.cancel")}
              </Button>
            ) : (
              <Button
                variant="outlined"
                icon="arrow_back"
                onClick={() => goToStep(step - 1)}
                disabled={creating}
              >
                {t("common.back")}
              </Button>
            )}
          </div>
          <div className="wizard-footer__right">
            {(step === 1 || step === 2 || step === 3) && (
              <Button
                variant="text"
                onClick={() => goToStep(step + 1)}
                disabled={creating}
              >
                {t("common.skip")}
              </Button>
            )}
            {step < steps.length - 1 ? (
              <Button
                variant="primary"
                icon="arrow_forward"
                onClick={() => goToStep(step + 1)}
                disabled={creating}
              >
                {t("common.next")}
              </Button>
            ) : (
              <Button
                variant="primary"
                icon={saveMode === "now" && savePath ? "save" : "check"}
                onClick={() => void handleCreate()}
                disabled={creating}
              >
                {creating
                  ? t("wizard.creating")
                  : saveMode === "now" && savePath
                    ? t("wizard.createAndSave")
                    : t("wizard.createProject")}
              </Button>
            )}
          </div>
        </div>
      }
    >
      <div className="setup-wizard">
        <aside className="setup-wizard__intro">
          <div className="setup-wizard__intro-content">
            <div
              className="setup-wizard__progress-track"
              role="progressbar"
              aria-valuemin={1}
              aria-valuemax={steps.length}
              aria-valuenow={step + 1}
              aria-label={t("wizard.stepOf", { current: step + 1, total: steps.length })}
            >
              <div
                className="setup-wizard__progress-fill"
                style={{ width: `${progressPercent}%` }}
              />
            </div>

            <div className="setup-wizard__icon-badge" aria-hidden="true">
              <Icon name={activeStep.icon} size={22} />
            </div>

            <h3 className="setup-wizard__headline">{activeStep.headline}</h3>
            <p className="setup-wizard__desc">{activeStep.desc}</p>

            <DraftBackdrop key={activeStep.id} step={activeStep.id} />

            <nav className="setup-wizard__rail" aria-label={t("wizard.modalTitle")}>
              {steps.map((item, idx) => {
                const isActive = idx === step;
                const isDone = idx < step;
                const clickable = idx <= maxVisited && !creating;
                return (
                  <button
                    key={item.id}
                    type="button"
                    className={`setup-wizard__rail-item${isActive ? " is-active" : ""}${isDone ? " is-done" : ""}`}
                    aria-current={isActive ? "step" : undefined}
                    disabled={!clickable}
                    onClick={() => goToStep(idx)}
                  >
                    <span className="setup-wizard__rail-dot" aria-hidden="true">
                      {isDone ? <Icon name="check" size={13} /> : idx + 1}
                    </span>
                    <span className="setup-wizard__rail-label">{item.label}</span>
                  </button>
                );
              })}
            </nav>
          </div>
        </aside>

        <section className="setup-wizard__pane" aria-live="polite">
          {submitError && (
            <div className="modal-alert is-error" role="alert">
              <Icon name="error" size={18} />
              <span>{submitError}</span>
            </div>
          )}

          {step === 0 && (
            <div className="modal-form">
              <div className="modal-grid-2">
                <div className="form-field">
                  <label htmlFor={titleId} className="form-field__label">
                    {t("wizard.workTitle")}
                  </label>
                  <input
                    id={titleId}
                    type="text"
                    className={`form-input${titleError ? " has-error" : ""}`}
                    value={title}
                    onChange={(e) => {
                      setTitle(e.target.value);
                      if (titleError) setTitleError("");
                    }}
                    placeholder={t("wizard.workTitlePlaceholder")}
                    autoFocus
                  />
                  {titleError && <span className="form-field__error">{titleError}</span>}
                </div>
                <div className="form-field">
                  <label htmlFor={authorId} className="form-field__label">
                    {t("wizard.authorPseud")}
                  </label>
                  <input
                    id={authorId}
                    type="text"
                    className="form-input"
                    value={author}
                    onChange={(e) => setAuthor(e.target.value)}
                    placeholder={t("wizard.defaultAuthor")}
                  />
                </div>
              </div>

              <fieldset className="form-fieldset">
                <legend className="form-field__label">{t("wizard.rating")}</legend>
                <div className="wizard-rating-grid" role="radiogroup" aria-label={t("wizard.rating")}>
                  {AO3_RATINGS.map((opt) => {
                    const selected = rating === opt.value;
                    return (
                      <button
                        key={opt.value}
                        type="button"
                        role="radio"
                        aria-checked={selected}
                        className={`wizard-rating-card${selected ? " is-selected" : ""}`}
                        onClick={() => setRating(opt.value)}
                      >
                        <span className="wizard-rating-card__short">{opt.short}</span>
                        <span className="wizard-rating-card__name">{opt.value}</span>
                        <span className="wizard-rating-card__desc">{t(opt.descKey)}</span>
                      </button>
                    );
                  })}
                </div>
              </fieldset>

              <fieldset className="form-fieldset">
                <legend className="form-field__label">{t("wizard.archiveWarnings")}</legend>
                <div className="wizard-chip-group">
                  {AO3_ARCHIVE_WARNINGS.map((warn) => {
                    const selected = archiveWarnings.includes(warn);
                    return (
                      <button
                        key={warn}
                        type="button"
                        aria-pressed={selected}
                        className={`wizard-toggle-chip${selected ? " is-selected" : ""}`}
                        onClick={() => setArchiveWarnings((prev) => toggleWarning(prev, warn))}
                      >
                        {selected && <Icon name="check" size={14} />}
                        <span>{warn}</span>
                      </button>
                    );
                  })}
                </div>
              </fieldset>

              <fieldset className="form-fieldset">
                <legend className="form-field__label">{t("wizard.categories")}</legend>
                <div className="wizard-chip-group">
                  {AO3_CATEGORIES.map((cat) => {
                    const selected = categories.includes(cat);
                    return (
                      <button
                        key={cat}
                        type="button"
                        aria-pressed={selected}
                        className={`wizard-toggle-chip${selected ? " is-selected" : ""}`}
                        onClick={() => setCategories((prev) => toggleValue(prev, cat))}
                      >
                        {selected && <Icon name="check" size={14} />}
                        <span>{cat}</span>
                      </button>
                    );
                  })}
                </div>
              </fieldset>
            </div>
          )}

          {step === 1 && (
            <div className="modal-form">
              <TagAutocompleteInput
                label={t("wizard.step.fandoms")}
                kind="fandom"
                values={fandoms}
                onChange={setFandoms}
                autocompleteEnabled={autocompleteEnabled}
                placeholder={t("wizard.fandomPlaceholder")}
                hint={t("wizard.fandomHint")}
              />
              <div className="wizard-quick-row">
                <span className="form-field__hint">{t("wizard.quickAdd")}</span>
                <button
                  type="button"
                  aria-pressed={fandoms.includes("Original Work")}
                  className={`wizard-toggle-chip${fandoms.includes("Original Work") ? " is-selected" : ""}`}
                  onClick={() => setFandoms((prev) => toggleValue(prev, "Original Work"))}
                >
                  {fandoms.includes("Original Work") && <Icon name="check" size={14} />}
                  <span>{t("wizard.originalWork")}</span>
                </button>
              </div>
            </div>
          )}

          {step === 2 && (
            <div className="modal-form">
              <TagAutocompleteInput
                label={t("wizard.characters")}
                kind="character"
                values={characters}
                onChange={setCharacters}
                fandomContext={fandoms}
                autocompleteEnabled={autocompleteEnabled}
                placeholder={t("wizard.charactersPlaceholder")}
                hint={
                  fandoms.length > 0
                    ? t("wizard.charactersHintScoped", { fandoms: fandoms.join(", ") })
                    : t("wizard.charactersHintDefault")
                }
              />
              <TagAutocompleteInput
                label={t("wizard.relationships")}
                kind="relationship"
                values={relationships}
                onChange={setRelationships}
                fandomContext={fandoms}
                characterContext={characters}
                autocompleteEnabled={autocompleteEnabled}
                placeholder={t("wizard.relationshipsPlaceholder")}
                hint={t("wizard.relationshipsHint")}
              />
            </div>
          )}

          {step === 3 && (
            <div className="modal-form">
              <TagAutocompleteInput
                label={t("wizard.additionalTags")}
                kind="freeform"
                values={tags}
                onChange={setTags}
                autocompleteEnabled={autocompleteEnabled}
                placeholder={t("wizard.additionalTagsPlaceholder")}
                hint={t("wizard.additionalTagsHint")}
              />
              <div className="form-field">
                <label htmlFor={chapterId} className="form-field__label">
                  {t("wizard.firstChapterTitle")}
                </label>
                <input
                  id={chapterId}
                  type="text"
                  className="form-input"
                  value={firstChapterTitle}
                  onChange={(e) => setFirstChapterTitle(e.target.value)}
                  placeholder={t("wizard.defaultChapterTitle")}
                />
              </div>
            </div>
          )}

          {step === 4 && (
            <div className="modal-form">
              <fieldset className="form-fieldset">
                <legend className="form-field__label">{t("wizard.saveModeTitle")}</legend>
                <div className="setup-wizard__save-options" role="radiogroup" aria-label={t("wizard.saveModeTitle")}>
                  <button
                    type="button"
                    role="radio"
                    aria-checked={saveMode === "now"}
                    className={`setup-wizard__save-card${saveMode === "now" ? " is-selected" : ""}`}
                    onClick={() => setSaveMode("now")}
                  >
                    <Icon name="folder_open" size={18} />
                    <span className="setup-wizard__save-card-body">
                      <strong>{t("wizard.saveNowLabel")}</strong>
                      <span>{t("wizard.saveNowDesc")}</span>
                    </span>
                  </button>
                  <button
                    type="button"
                    role="radio"
                    aria-checked={saveMode === "later"}
                    className={`setup-wizard__save-card${saveMode === "later" ? " is-selected" : ""}`}
                    onClick={() => setSaveMode("later")}
                  >
                    <Icon name="edit_note" size={18} />
                    <span className="setup-wizard__save-card-body">
                      <strong>{t("wizard.saveLaterLabel")}</strong>
                      <span>{t("wizard.saveLaterDesc")}</span>
                    </span>
                  </button>
                </div>
              </fieldset>

              {saveMode === "now" && (
                <div className="setup-wizard__path-box">
                  <div className="setup-wizard__path-meta">
                    <span className="form-field__label">{t("wizard.selectedPathLabel")}</span>
                    <code className="setup-wizard__path-value">
                      {savePath || t("wizard.noPathChosen")}
                    </code>
                  </div>
                  <div className="setup-wizard__path-actions">
                    <Button
                      variant="tonal"
                      size="sm"
                      icon="folder_open"
                      disabled={pickingPath || creating}
                      onClick={() => void handlePickSavePath()}
                    >
                      {savePath ? t("wizard.changeLocation") : t("wizard.chooseLocation")}
                    </Button>
                    {savePath && (
                      <Button
                        variant="text"
                        size="sm"
                        disabled={creating}
                        onClick={() => setSavePath(null)}
                      >
                        {t("common.clear")}
                      </Button>
                    )}
                  </div>
                </div>
              )}

              <div className="wizard-summary" aria-label={t("wizard.summaryTitle")}>
                <h3 className="wizard-summary__title">{t("wizard.summaryTitle")}</h3>
                <dl className="wizard-summary__grid">
                  <dt>{t("wizard.workTitle")}</dt>
                  <dd>{title.trim() || t("wizard.defaultWorkTitle")}</dd>
                  <dt>{t("wizard.authorPseud")}</dt>
                  <dd>{author.trim() || t("wizard.defaultAuthor")}</dd>
                  <dt>{t("wizard.rating")}</dt>
                  <dd>{rating}</dd>
                  <dt>{t("wizard.step.fandoms")}</dt>
                  <dd>{fandoms.length > 0 ? fandoms.join(", ") : t("wizard.noneYet")}</dd>
                  <dt>{t("wizard.characters")}</dt>
                  <dd>{characters.length > 0 ? characters.join(", ") : t("wizard.noneYet")}</dd>
                  <dt>{t("wizard.relationships")}</dt>
                  <dd>{relationships.length > 0 ? relationships.join(", ") : t("wizard.noneYet")}</dd>
                  <dt>{t("wizard.additionalTags")}</dt>
                  <dd>{tags.length > 0 ? tags.join(", ") : t("wizard.noneYet")}</dd>
                  <dt>{t("wizard.format")}</dt>
                  <dd><code>.{targetExt}</code></dd>
                </dl>
              </div>
            </div>
          )}
        </section>
      </div>
    </ModalDialog>
  );
}
