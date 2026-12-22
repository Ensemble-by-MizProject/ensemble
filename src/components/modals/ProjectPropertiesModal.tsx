import { useEffect, useId, useState, type FormEvent } from "react";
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
  onSave,
}: ProjectPropertiesModalProps) {
  const baseId = useId();
  const formId = `${baseId}-form`;
  const titleInputId = `${baseId}-title`;
  const authorInputId = `${baseId}-author`;
  const ratingSelectId = `${baseId}-rating`;
  const fandomsInputId = `${baseId}-fandoms`;
  const relationshipsInputId = `${baseId}-relationships`;
  const charactersInputId = `${baseId}-characters`;
  const tagsInputId = `${baseId}-tags`;

  const [title, setTitle] = useState("");
  const [author, setAuthor] = useState("");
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
      setTitleError("Work title cannot be empty.");
      return;
    }

    setTitleError("");
    setSubmitError("");
    setSaving(true);
    try {
      await onSave({
        title: trimmedTitle,
        author: author.trim() || "Anonymous",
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
        err instanceof Error ? err.message : String(err || "Could not save project properties."),
      );
    } finally {
      setSaving(false);
    }
  };

  return (
    <ModalDialog
      open={open}
      onClose={onClose}
      title="Project Properties"
      subtitle="Edit AO3 work metadata, content warnings, categories, and tags"
      icon="description"
      size="lg"
      footer={
        metadata ? (
          <>
            <Button variant="text" onClick={onClose} disabled={saving}>
              Cancel
            </Button>
            <Button
              type="submit"
              form={formId}
              variant="primary"
              icon="save"
              disabled={saving}
            >
              {saving ? "Saving Properties..." : "Save Properties"}
            </Button>
          </>
        ) : (
          <Button variant="outlined" onClick={onClose}>
            Close
          </Button>
        )
      }
    >
      {!metadata ? (
        <EmptyStateCard
          icon="folder_off"
          title="No active project open"
          description="Create or open a project before editing its AO3 work properties."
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
              <span>{metadata.totalWords.toLocaleString()} words</span>
            </span>
            <span className="modal-meta-chip">
              <Icon name="folder" size={14} />
              <span className="modal-meta-chip__path">
                {metadata.filePath || "Unsaved draft"}
              </span>
            </span>
          </div>

          <div className="modal-grid-2">
            <div className={`form-field${titleError ? " has-error" : ""}`}>
              <label htmlFor={titleInputId} className="form-field__label">
                Work Title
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
                placeholder="Enter your work title"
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
                Author / Pseud
              </label>
              <input
                id={authorInputId}
                type="text"
                className="form-input"
                value={author}
                onChange={(e) => setAuthor(e.target.value)}
                placeholder="Anonymous"
              />
            </div>
          </div>

          <SelectField
            id={ratingSelectId}
            label="AO3 Rating"
            value={rating}
            options={AO3_RATING_OPTIONS}
            onChange={setRating}
          />

          <div className="modal-grid-2">
            <fieldset className="checkbox-fieldset">
              <legend className="checkbox-fieldset__legend">Archive Warnings</legend>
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
              <legend className="checkbox-fieldset__legend">Categories</legend>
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
              label="Fandoms"
              kind="fandom"
              values={fandoms}
              onChange={setFandoms}
              autocompleteEnabled={autocompleteEnabled}
              placeholder="Original Work, Fandom Name"
              hint="Press Enter or comma to add custom fandoms."
            />

            <TagAutocompleteInput
              id={relationshipsInputId}
              label="Relationships"
              kind="relationship"
              values={relationships}
              onChange={setRelationships}
              fandomContext={fandoms}
              characterContext={characters}
              autocompleteEnabled={autocompleteEnabled}
              placeholder="Character A/Character B, Character C & Character D"
              hint="Use / for romantic and & for platonic. Typing / or & suggests any character from the wrangling index."
            />
          </div>

          <div className="modal-grid-2">
            <TagAutocompleteInput
              id={charactersInputId}
              label="Characters"
              kind="character"
              values={characters}
              onChange={setCharacters}
              fandomContext={fandoms}
              autocompleteEnabled={autocompleteEnabled}
              placeholder="Character A, Character B"
              hint="Prioritizes characters from selected fandoms."
            />

            <TagAutocompleteInput
              id={tagsInputId}
              label="Additional Tags"
              kind="freeform"
              values={tags}
              onChange={setTags}
              autocompleteEnabled={autocompleteEnabled}
              placeholder="Slow Burn, Alternate Universe"
              hint="Press Enter or comma to add freeform tags."
            />
          </div>
        </form>
      )}
    </ModalDialog>
  );
}
