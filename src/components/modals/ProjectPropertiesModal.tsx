import { useEffect, useId, useState, type FormEvent } from "react";
import { useI18n } from "../../i18n";
import type { ProjectMetadataDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ModalDialog } from "../ui/ModalDialog";
import { SelectField, type SelectOption } from "../ui/SelectField";
import { EmptyStateCard } from "../ui/StateCards";
import { TagAutocompleteInput } from "../ui/TagAutocompleteInput";

export interface ProjectPropertiesModalProps {
  open: boolean;
  onClose: () => void;
  metadata: ProjectMetadataDto | null;
  autocompleteEnabled?: boolean;
  allowAo3UrlEdit?: boolean;
  onSave: (updated: Partial<ProjectMetadataDto>) => Promise<void> | void;
}

const AO3_RATING_OPTIONS: SelectOption[] = [
  { value: "Not Rated", label: "Not Rated" },
  { value: "General Audiences", label: "General Audiences" },
  { value: "Teen And Up Audiences", label: "Teen And Up Audiences" },
  { value: "Mature", label: "Mature" },
  { value: "Explicit", label: "Explicit" },
];

const AO3_ARCHIVE_WARNINGS: string[] = [
  "Creator Chose Not To Use Archive Warnings",
  "Graphic Depictions Of Violence",
  "Major Character Death",
  "No Archive Warnings Apply",
  "Rape/Non-Con",
  "Underage",
];

const AO3_CATEGORIES: string[] = [
  "F/F",
  "F/M",
  "Gen",
  "M/M",
  "Multi",
  "Other",
];

function toggleListValue(list: string[], value: string): string[] {
  return list.includes(value)
    ? list.filter((item) => item !== value)
    : [...list, value];
}

export function ProjectPropertiesModal({
  open,
  onClose,
  metadata,
  autocompleteEnabled = true,
  allowAo3UrlEdit = false,
  onSave,
}: ProjectPropertiesModalProps) {
  const { t } = useI18n();
  const baseId = useId();
  const formId = `${baseId}-form`;
  const titleInputId = `${baseId}-title`;
  const authorInputId = `${baseId}-author`;
  const ao3UrlInputId = `${baseId}-ao3-url`;
  const ratingSelectId = `${baseId}-rating`;
  const fandomsInputId = `${baseId}-fandoms`;
  const relationshipsInputId = `${baseId}-relationships`;
  const charactersInputId = `${baseId}-characters`;
  const tagsInputId = `${baseId}-tags`;

  const [title, setTitle] = useState("");
  const [author, setAuthor] = useState("");
  const [ao3WorkUrl, setAo3WorkUrl] = useState("");
  const [ao3UrlError, setAo3UrlError] = useState("");
  const [rating, setRating] = useState("Not Rated");
  const [archiveWarnings, setArchiveWarnings] = useState<string[]>([]);
  const [categories, setCategories] = useState<string[]>([]);
  const [fandoms, setFandoms] = useState<string[]>([]);
  const [relationships, setRelationships] = useState<string[]>([]);
  const [characters, setCharacters] = useState<string[]>([]);
  const [tags, setTags] = useState<string[]>([]);
  const [titleError, setTitleError] = useState("");
  const [submitError, setSubmitError] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open || !metadata) return;
    setTitle(metadata.title);
    setAuthor(metadata.author);
    setAo3WorkUrl(metadata.ao3WorkUrl ?? "");
    setAo3UrlError("");
    setRating(
      AO3_RATING_OPTIONS.some((opt) => opt.value === metadata.rating)
        ? metadata.rating
        : "Not Rated",
    );
    setArchiveWarnings(metadata.archiveWarnings ?? []);
    setCategories(metadata.categories ?? []);
    setFandoms(metadata.fandoms ?? []);
    setRelationships(metadata.relationships ?? []);
    setCharacters(metadata.characters ?? []);
    setTags(metadata.tags ?? []);
    setTitleError("");
    setSubmitError("");
    setSaving(false);
  }, [open, metadata]);

  const handleSubmit = async (event: FormEvent) => {
    event.preventDefault();
    if (!metadata || saving) return;

    const trimmedTitle = title.trim();
    if (!trimmedTitle) {
      setTitleError(t("props.titleRequired"));
      return;
    }

    setTitleError("");
    setAo3UrlError("");
    const trimmedUrl = ao3WorkUrl.trim();
    if (allowAo3UrlEdit && trimmedUrl.length > 0) {
      if (!/^https:\/\/archiveofourown\.org\/works\/\d+(?:\/(?:navigate|edit|chapters\/\d+))?(?:[?#].*)?$/i.test(trimmedUrl)) {
        setAo3UrlError(t("props.ao3WorkUrlInvalid"));
        return;
      }
    }
    setSubmitError("");
    setSaving(true);
    try {
      await onSave({
        title: trimmedTitle,
        author: author.trim() || "Anonymous",
        ...(allowAo3UrlEdit ? { ao3WorkUrl: trimmedUrl } : {}),
        rating,
        archiveWarnings,
        categories,
        fandoms,
        relationships,
        characters,
        tags,
      });
      onClose();
    } catch (err) {
      setSubmitError(
        err instanceof Error ? err.message : String(err || t("props.saveError")),
      );
    } finally {
      setSaving(false);
    }
  };

  return (
    <ModalDialog
      open={open}
      onClose={onClose}
      title={t("props.modalTitle")}
      subtitle={t("props.modalSubtitle")}
      icon="description"
      size="lg"
      footer={
        metadata ? (
          <>
            <Button variant="text" onClick={onClose} disabled={saving}>
              {t("common.cancel")}
            </Button>
            <Button
              type="submit"
              form={formId}
              variant="primary"
              icon="save"
              disabled={saving}
            >
              {saving ? t("props.saving") : t("props.save")}
            </Button>
          </>
        ) : (
          <Button variant="outlined" onClick={onClose}>
            {t("common.close")}
          </Button>
        )
      }
    >
      {!metadata ? (
        <EmptyStateCard
          icon="folder_off"
          title={t("props.emptyTitle")}
          description={t("props.emptyDesc")}
        />
      ) : (
        <form id={formId} className="modal-form" onSubmit={handleSubmit} noValidate>
          {submitError && (
            <div className="modal-alert is-error" role="alert">
              <Icon name="error" size={18} />
              <span>{submitError}</span>
            </div>
          )}

          <div className="modal-meta-strip">
            <span className="modal-meta-chip">
              <Icon name="article" size={14} />
              <span>{t("props.wordsCount", { count: metadata.totalWords.toLocaleString() })}</span>
            </span>
            <span className="modal-meta-chip">
              <Icon name="folder" size={14} />
              <span className="modal-meta-chip__path">
                {metadata.filePath || t("props.unsavedDraft")}
              </span>
            </span>
          </div>

          <div className="modal-grid-2">
            <div className={`form-field${titleError ? " has-error" : ""}`}>
              <label htmlFor={titleInputId} className="form-field__label">
                {t("props.workTitle")}
              </label>
              <input
                id={titleInputId}
                type="text"
                className="form-input"
                value={title}
                onChange={(e) => {
                  setTitle(e.target.value);
                  if (titleError) setTitleError("");
                }}
                placeholder={t("props.workTitlePlaceholder")}
                aria-invalid={Boolean(titleError) || undefined}
                aria-describedby={titleError ? `${titleInputId}-err` : undefined}
                required
              />
              {titleError && (
                <div id={`${titleInputId}-err`} className="form-field__error" role="alert">
                  <Icon name="error" size={14} />
                  <span>{titleError}</span>
                </div>
              )}
            </div>

            <div className="form-field">
              <label htmlFor={authorInputId} className="form-field__label">
                {t("props.authorPseud")}
              </label>
              <input
                id={authorInputId}
                type="text"
                className="form-input"
                value={author}
                onChange={(e) => setAuthor(e.target.value)}
                placeholder={t("props.authorPlaceholder")}
              />
            </div>
          </div>

          <SelectField
            id={ratingSelectId}
            label={t("props.ao3Rating")}
            value={rating}
            options={AO3_RATING_OPTIONS}
            onChange={setRating}
          />

          <div className={`form-field${ao3UrlError ? " has-error" : ""}`}>
            <label htmlFor={ao3UrlInputId} className="form-field__label">
              {t("props.ao3WorkUrl")}
            </label>
            <input
              id={ao3UrlInputId}
              type="url"
              className="form-input"
              value={ao3WorkUrl}
              readOnly={!allowAo3UrlEdit}
              disabled={!allowAo3UrlEdit}
              onChange={(e) => {
                setAo3WorkUrl(e.target.value);
                if (ao3UrlError) setAo3UrlError("");
              }}
              placeholder={t("props.ao3WorkUrlPlaceholder")}
              aria-invalid={Boolean(ao3UrlError) || undefined}
            />
            <span className="form-field__hint">
              {allowAo3UrlEdit
                ? t("props.ao3WorkUrlHintEnabled")
                : t("props.ao3WorkUrlHintLocked")}
            </span>
            {ao3UrlError && (
              <div className="form-field__error" role="alert">
                <Icon name="error" size={14} />
                <span>{ao3UrlError}</span>
              </div>
            )}
          </div>

          <div className="modal-grid-2">
            <fieldset className="checkbox-fieldset">
              <legend className="checkbox-fieldset__legend">{t("props.archiveWarnings")}</legend>
              <div className="checkbox-list">
                {AO3_ARCHIVE_WARNINGS.map((warning, idx) => {
                  const cbId = `${baseId}-warn-${idx}`;
                  const checked = archiveWarnings.includes(warning);
                  return (
                    <label key={warning} htmlFor={cbId} className="checkbox-row">
                      <input
                        id={cbId}
                        type="checkbox"
                        className="checkbox-row__input"
                        checked={checked}
                        onChange={() =>
                          setArchiveWarnings((prev) => toggleListValue(prev, warning))
                        }
                      />
                      <span className="checkbox-row__label">{warning}</span>
                    </label>
                  );
                })}
              </div>
            </fieldset>

            <fieldset className="checkbox-fieldset">
              <legend className="checkbox-fieldset__legend">{t("props.categories")}</legend>
              <div className="checkbox-list checkbox-list--compact">
                {AO3_CATEGORIES.map((category, idx) => {
                  const cbId = `${baseId}-cat-${idx}`;
                  const checked = categories.includes(category);
                  return (
                    <label key={category} htmlFor={cbId} className="checkbox-row">
                      <input
                        id={cbId}
                        type="checkbox"
                        className="checkbox-row__input"
                        checked={checked}
                        onChange={() =>
                          setCategories((prev) => toggleListValue(prev, category))
                        }
                      />
                      <span className="checkbox-row__label">{category}</span>
                    </label>
                  );
                })}
              </div>
            </fieldset>
          </div>

          <div className="modal-grid-2">
            <TagAutocompleteInput
              id={fandomsInputId}
              label={t("props.fandoms")}
              kind="fandom"
              values={fandoms}
              onChange={setFandoms}
              autocompleteEnabled={autocompleteEnabled}
              placeholder={t("props.fandomsPlaceholder")}
              hint={t("props.fandomsHint")}
            />

            <TagAutocompleteInput
              id={relationshipsInputId}
              label={t("props.relationships")}
              kind="relationship"
              values={relationships}
              onChange={setRelationships}
              fandomContext={fandoms}
              characterContext={characters}
              autocompleteEnabled={autocompleteEnabled}
              placeholder={t("props.relationshipsPlaceholder")}
              hint={t("props.relationshipsHint")}
            />
          </div>

          <div className="modal-grid-2">
            <TagAutocompleteInput
              id={charactersInputId}
              label={t("props.characters")}
              kind="character"
              values={characters}
              onChange={setCharacters}
              fandomContext={fandoms}
              autocompleteEnabled={autocompleteEnabled}
              placeholder={t("props.charactersPlaceholder")}
              hint={t("props.charactersHint")}
            />

            <TagAutocompleteInput
              id={tagsInputId}
              label={t("props.additionalTags")}
              kind="freeform"
              values={tags}
              onChange={setTags}
              autocompleteEnabled={autocompleteEnabled}
              placeholder={t("props.additionalTagsPlaceholder")}
              hint={t("props.additionalTagsHint")}
            />
          </div>
        </form>
      )}
    </ModalDialog>
  );
}
