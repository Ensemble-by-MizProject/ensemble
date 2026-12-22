import { useEffect, useId, useState } from "react";
import type { ProjectMetadataDto } from "../../types/ipc";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { ModalDialog } from "../ui/ModalDialog";
import { TagAutocompleteInput } from "../ui/TagAutocompleteInput";

export interface NewProjectWizardResult {
  metadata: Partial<ProjectMetadataDto>;
  firstChapterTitle: string;
}

export interface NewProjectWizardModalProps {
  open: boolean;
  onClose: () => void;
  autocompleteEnabled?: boolean;
  onCreate: (result: NewProjectWizardResult) => Promise<void>;
}

const WIZARD_STEPS = [
  { id: 0, label: "Story Basics", icon: "edit_document" },
  { id: 1, label: "Fandoms", icon: "auto_awesome_mosaic" },
  { id: 2, label: "Cast & Ships", icon: "group" },
  { id: 3, label: "Tags & Create", icon: "local_offer" },
] as const;

const AO3_RATINGS = [
  { value: "Not Rated", short: "NR", desc: "Unrated or still deciding" },
  { value: "General Audiences", short: "G", desc: "Suitable for all readers" },
  { value: "Teen And Up Audiences", short: "T", desc: "Mild themes or language" },
  { value: "Mature", short: "M", desc: "Adult themes, not explicit" },
  { value: "Explicit", short: "E", desc: "Explicit adult content" },
];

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

export function NewProjectWizardModal({
  open,
  onClose,
  autocompleteEnabled = true,
  onCreate,
}: NewProjectWizardModalProps) {
  const baseId = useId();
  const titleId = `${baseId}-title`;
  const authorId = `${baseId}-author`;
  const chapterId = `${baseId}-chapter`;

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
  const [titleError, setTitleError] = useState("");
  const [submitError, setSubmitError] = useState("");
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
    setTitleError("");
    setSubmitError("");
    setCreating(false);
  }, [open]);

  const goToStep = (next: number) => {
    if (step === 0 && next > 0 && !title.trim()) {
      setTitleError("Enter a work title before continuing.");
      return;
    }
    setTitleError("");
    setSubmitError("");
    setStep(next);
    setMaxVisited((prev) => Math.max(prev, next));
  };

  const handleCreate = async () => {
    const cleanTitle = title.trim();
    if (!cleanTitle) {
      setStep(0);
      setTitleError("Work title cannot be empty.");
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
      });
      onClose();
    } catch (err) {
      setSubmitError(
        err instanceof Error ? err.message : String(err || "Could not create project."),
      );
    } finally {
      setCreating(false);
    }
  };

  return (
    <ModalDialog
      open={open}
      onClose={onClose}
      title="Create New Project"
      subtitle="Step-by-step AO3 work setup with wrangling tag suggestions"
      icon="note_add"
      size="lg"
      footer={
        <div className="wizard-footer">
          <div className="wizard-footer__left">
            {step === 0 ? (
              <Button variant="text" onClick={onClose} disabled={creating}>
                Cancel
              </Button>
            ) : (
              <Button
                variant="outlined"
                icon="arrow_back"
                onClick={() => goToStep(step - 1)}
                disabled={creating}
              >
                Back
              </Button>
            )}
          </div>
          <div className="wizard-footer__right">
            {(step === 1 || step === 2) && (
              <Button
                variant="text"
                onClick={() => goToStep(step + 1)}
                disabled={creating}
              >
                Skip Step
              </Button>
            )}
            {step < WIZARD_STEPS.length - 1 ? (
              <Button
                variant="primary"
                icon="arrow_forward"
                onClick={() => goToStep(step + 1)}
                disabled={creating}
              >
                Next
              </Button>
            ) : (
              <Button
                variant="primary"
                icon="check"
                onClick={() => void handleCreate()}
                disabled={creating}
              >
                {creating ? "Creating Project..." : "Create Project"}
              </Button>
            )}
          </div>
        </div>
      }
    >
      <div className="wizard-shell">
        <nav className="wizard-stepper" aria-label="New project setup steps">
          {WIZARD_STEPS.map((item, idx) => {
            const isActive = idx === step;
            const isDone = idx < step;
            const clickable = idx <= maxVisited && !creating;
            return (
              <button
                key={item.id}
                type="button"
                className={`wizard-step${isActive ? " is-active" : ""}${isDone ? " is-done" : ""}`}
                aria-current={isActive ? "step" : undefined}
                disabled={!clickable}
                onClick={() => goToStep(idx)}
              >
                <span className="wizard-step__badge" aria-hidden="true">
                  {isDone ? <Icon name="check" size={14} /> : idx + 1}
                </span>
                <span className="wizard-step__label">{item.label}</span>
              </button>
            );
          })}
        </nav>

        {submitError && (
          <div className="modal-alert is-error" role="alert">
            <Icon name="error" size={18} />
            <span>{submitError}</span>
          </div>
        )}

        <div className="wizard-body">
          {step === 0 && (
            <div className="modal-form">
              <div className="modal-grid-2">
                <div className="form-field">
                  <label htmlFor={titleId} className="form-field__label">
                    Work Title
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
                    placeholder="Enter story title"
                    autoFocus
                  />
                  {titleError && <span className="form-field__error">{titleError}</span>}
                </div>
                <div className="form-field">
                  <label htmlFor={authorId} className="form-field__label">
                    Author / Pseud
                  </label>
                  <input
                    id={authorId}
                    type="text"
                    className="form-input"
                    value={author}
                    onChange={(e) => setAuthor(e.target.value)}
                    placeholder="Anonymous"
                  />
                </div>
              </div>

              <fieldset className="form-fieldset">
                <legend className="form-field__label">Rating</legend>
                <div className="wizard-rating-grid" role="radiogroup" aria-label="AO3 Rating">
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
                        <span className="wizard-rating-card__desc">{opt.desc}</span>
                      </button>
                    );
                  })}
                </div>
              </fieldset>

              <fieldset className="form-fieldset">
                <legend className="form-field__label">Archive Warnings</legend>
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
                <legend className="form-field__label">Categories</legend>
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
                label="Fandoms"
                kind="fandom"
                values={fandoms}
                onChange={setFandoms}
                autocompleteEnabled={autocompleteEnabled}
                placeholder="Type a fandom (for example: Genshin Impact or Project SEKAI)..."
                hint="Suggestions come from Ensemble's local JSON wrangling cache. Press Enter or comma to add custom fandoms."
              />
              <div className="wizard-quick-row">
                <span className="form-field__hint">Quick add:</span>
                <button
                  type="button"
                  aria-pressed={fandoms.includes("Original Work")}
                  className={`wizard-toggle-chip${fandoms.includes("Original Work") ? " is-selected" : ""}`}
                  onClick={() => setFandoms((prev) => toggleValue(prev, "Original Work"))}
                >
                  {fandoms.includes("Original Work") && <Icon name="check" size={14} />}
                  <span>Original Work</span>
                </button>
              </div>
            </div>
          )}

          {step === 2 && (
            <div className="modal-form">
              <TagAutocompleteInput
                label="Characters"
                kind="character"
                values={characters}
                onChange={setCharacters}
                fandomContext={fandoms}
                autocompleteEnabled={autocompleteEnabled}
                placeholder="Search characters from your selected fandoms..."
                hint={
                  fandoms.length > 0
                    ? `Prioritizing characters from: ${fandoms.join(", ")}`
                    : "Select fandoms on Step 2 to prioritize fandom-scoped character suggestions."
                }
              />
              <TagAutocompleteInput
                label="Relationships / Ships"
                kind="relationship"
                values={relationships}
                onChange={setRelationships}
                fandomContext={fandoms}
                characterContext={characters}
                autocompleteEnabled={autocompleteEnabled}
                placeholder="Use / for romantic ships and & for platonic relationships..."
                hint="AO3 convention: A/B (romantic) or A & B (platonic). Typing / or & suggests any character from the wrangling index."
              />
            </div>
          )}

          {step === 3 && (
            <div className="modal-form">
              <TagAutocompleteInput
                label="Additional Tags"
                kind="freeform"
                values={tags}
                onChange={setTags}
                autocompleteEnabled={autocompleteEnabled}
                placeholder="Add tropes, genres, or AU tags (for example: Slow Burn, Found Family)..."
                hint="Press Enter or comma to add any custom tag."
              />
              <div className="form-field">
                <label htmlFor={chapterId} className="form-field__label">
                  First Chapter Title (Optional)
                </label>
                <input
                  id={chapterId}
                  type="text"
                  className="form-input"
                  value={firstChapterTitle}
                  onChange={(e) => setFirstChapterTitle(e.target.value)}
                  placeholder="Chapter 1"
                />
              </div>

              <div className="wizard-summary" aria-label="Project setup summary">
                <h3 className="wizard-summary__title">Ready to Create</h3>
                <dl className="wizard-summary__grid">
                  <dt>Title</dt>
                  <dd>{title.trim() || "Untitled Work"}</dd>
                  <dt>Author</dt>
                  <dd>{author.trim() || "Anonymous"}</dd>
                  <dt>Rating</dt>
                  <dd>{rating}</dd>
                  <dt>Fandoms</dt>
                  <dd>{fandoms.length > 0 ? fandoms.join(", ") : "None yet"}</dd>
                  <dt>Characters</dt>
                  <dd>{characters.length > 0 ? characters.join(", ") : "None yet"}</dd>
                  <dt>Relationships</dt>
                  <dd>{relationships.length > 0 ? relationships.join(", ") : "None yet"}</dd>
                  <dt>Additional Tags</dt>
                  <dd>{tags.length > 0 ? tags.join(", ") : "None yet"}</dd>
                </dl>
              </div>
            </div>
          )}
        </div>
      </div>
    </ModalDialog>
  );
}
