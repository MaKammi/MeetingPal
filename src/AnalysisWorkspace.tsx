import { useEffect, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { Plus, X, RefreshCw, FileText } from "lucide-react";
import { api, desktop } from "./api";
import { Modal } from "./Modal";
import { ModelPicker } from "./ModelPicker";
import { diagnostic } from "./diagnostics";
import { duration } from "./types";
import type {
  AnalysisRun,
  Meeting,
  ModelSpec,
  ReportSection,
  ReportTemplate,
  RunOptions,
  SectionKind,
  Translate,
} from "./types";
import bundled from "../resources/report-templates.json";

export const bundledTemplates = bundled as ReportTemplate[];
export const templateName = (v: ReportTemplate, t: Translate) =>
  t(v.name, v.nameEn || v.name);
const stageName = (value: string, t: Translate) =>
  ({
    queued: t("Wartet", "Queued"),
    running: t("In Arbeit", "Running"),
    transcription: t("Transkription", "Transcription"),
    video: t("Videoauswertung", "Video analysis"),
    analysis: t("Abschnitte auswerten", "Analyzing excerpts"),
    synthesis: t("Protokoll zusammenführen", "Synthesizing report"),
    complete: t("Abgeschlossen", "Completed"),
    failed: t("Unterbrochen", "Interrupted"),
    cancelled: t("Abgebrochen", "Cancelled"),
  })[value] || value;
type Act = (work: () => Promise<unknown>) => Promise<void>;

export function AnalysisDialog({
  meeting: m,
  models,
  t,
  onClose,
  onStarted,
}: {
  meeting: Meeting;
  models: ModelSpec[];
  t: Translate;
  onClose: () => void;
  onStarted: (m: Meeting) => void;
}) {
  const previous = m.runs?.at(-1)?.options;
  const [options, setOptions] = useState<RunOptions>(() => ({
    templateId: previous?.templateId || "minutes",
    language: previous?.language || m.config.language,
    detail: previous?.detail || "standard",
    analysis: previous?.analysis || m.config.analysis,
    transcription:
      m.transcript.length && (m.transcriptComplete ?? m.status === "complete")
        ? null
        : m.media.length
          ? m.config.finalTranscription || m.config.transcription
          : null,
    videoMode: "reuse",
    vision: previous?.vision || m.config.vision,
    maxRequests: previous?.maxRequests || 2000,
    inputs: previous?.inputs || {},
  }));
  const [templates, setTemplates] =
    useState<ReportTemplate[]>(bundledTemplates);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let alive = true;
    api<ReportTemplate[]>("list_templates")
      .then((rows) => {
        if (alive) {
          setTemplates(rows);
          setOptions((o) =>
            rows.some((r) => r.id === o.templateId)
              ? o
              : { ...o, templateId: "minutes", inputs: {} },
          );
        }
      })
      .catch((e) => {
        if (alive) setError(String(e));
      });
    return () => {
      alive = false;
    };
  }, []);
  const patch = (change: Partial<RunOptions>) =>
    setOptions((o) => ({ ...o, ...change }));
  const template = templates.find((v) => v.id === options.templateId);
  const selections = [
    options.analysis,
    ...(options.transcription ? [options.transcription] : []),
    ...(options.videoMode === "frames" || options.videoMode === "native"
      ? [options.vision]
      : []),
  ];
  const missing = selections.filter(
    (s) =>
      s.provider === "local" &&
      !models.some((m) => m.id === s.model && m.installed),
  );
  const canStart =
    !!template &&
    selections.every((s) => s.model.trim()) &&
    !missing.length &&
    options.maxRequests >= 1 &&
    options.maxRequests <= 100000 &&
    (options.transcription ||
      m.transcript.length ||
      options.videoMode === "frames" ||
      options.videoMode === "native" ||
      (options.videoMode === "reuse" && m.visuals.length));
  const transmissions = [
    ...(options.analysis.provider !== "local"
      ? [
          `${options.analysis.provider}: ${t("Transkript und vorhandene Bildbeschreibungen", "transcript and existing image descriptions")}`,
        ]
      : []),
    ...(options.transcription && options.transcription.provider !== "local"
      ? [`${options.transcription.provider}: ${t("Audio", "audio")}`]
      : []),
    ...((options.videoMode === "frames" || options.videoMode === "native") &&
    options.vision.provider !== "local"
      ? [
          `${options.vision.provider}: ${options.videoMode === "native" ? t("Videoclips mit Ton", "video clips with audio") : t("Bilder", "images")}`,
        ]
      : []),
  ];
  return (
    <Modal
      className="analysis-dialog"
      labelledBy="analysis-title"
      onClose={() => !busy && onClose()}
    >
      <div className="section-heading">
        <h2 id="analysis-title">
          {t("Auswertung erstellen", "Create analysis")}
        </h2>
        <button
          className="icon-button"
          aria-label={t("Schließen", "Close")}
          onClick={onClose}
          disabled={busy}
        >
          <X size={18} />
        </button>
      </div>
      <p className="muted">
        {t(
          "Erstelle eine weitere Auswertung. Vorhandene Ergebnisse bleiben erhalten.",
          "Create another analysis. Existing results remain available.",
        )}
      </p>
      <div className="two-columns">
        <label className="field-label">
          {t("Vorlage", "Template")}
          <select
            value={options.templateId}
            onChange={(e) => patch({ templateId: e.target.value, inputs: {} })}
          >
            {templates.map((v) => (
              <option key={v.id} value={v.id}>
                {templateName(v, t)}
              </option>
            ))}
          </select>
        </label>
        <label className="field-label">
          {t("Detailgrad", "Detail level")}
          <select
            value={options.detail}
            onChange={(e) =>
              patch({ detail: e.target.value as RunOptions["detail"] })
            }
          >
            <option value="brief">{t("Kurz", "Brief")}</option>
            <option value="standard">{t("Normal", "Standard")}</option>
            <option value="detailed">{t("Ausführlich", "Detailed")}</option>
          </select>
        </label>
      </div>
      {template && (
        <div className="template-outline">
          <p>
            {t(
              template.description,
              template.descriptionEn || template.description,
            )}
          </p>
          <span className="muted small">
            {template.sections
              .map((s) => t(s.title, s.titleEn || s.title))
              .join(" · ")}
          </span>
        </div>
      )}
      {template?.inputs.map((input) => (
        <label className="field-label" key={input.key}>
          {input.label}
          <input
            maxLength={1000}
            value={options.inputs[input.key] ?? input.defaultValue}
            onChange={(e) =>
              patch({
                inputs: { ...options.inputs, [input.key]: e.target.value },
              })
            }
          />
        </label>
      ))}
      <ModelPicker
        label={t("Auswertung", "Analysis")}
        task="analysis"
        online
        value={options.analysis}
        t={t}
        onChange={(analysis) => patch({ analysis })}
      />
      <div className="two-columns">
        <label className="field-label">
          {t("Ausgabesprache", "Output language")}
          <select
            value={options.language}
            onChange={(e) => patch({ language: e.target.value })}
          >
            <option value="auto">
              {t("Wie im Gespräch", "Match the meeting")}
            </option>
            {[
              ["de", "Deutsch"],
              ["en", "English"],
              ["fr", "Français"],
              ["es", "Español"],
              ["it", "Italiano"],
              ["pt", "Português"],
              ["nl", "Nederlands"],
              ["ja", "日本語"],
              ["zh", "中文"],
            ].map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </select>
        </label>
        <label className="field-label">
          {t(
            "Anfragelimit für diesen Durchlauf",
            "Request budget for this run",
          )}
          <input
            type="number"
            min={1}
            max={100000}
            value={options.maxRequests}
            onChange={(e) => patch({ maxRequests: Number(e.target.value) })}
          />
        </label>
      </div>
      <label className="checkbox-row">
        <input
          type="checkbox"
          checked={!!options.transcription}
          disabled={!m.media.length}
          onChange={(e) =>
            patch({
              transcription: e.target.checked
                ? m.config.finalTranscription || m.config.transcription
                : null,
            })
          }
        />
        <span>
          {t("Audio erneut transkribieren", "Transcribe audio again")}
          <small>
            {t(
              "Sonst wird das vorhandene Transkript verwendet. Manuelle Korrekturen bleiben geschützt.",
              "Otherwise, the existing transcript is used. Manual corrections stay protected.",
            )}
          </small>
        </span>
      </label>
      {!(m.transcriptComplete ?? m.status === "complete") && (
        <p className="warning-box">
          {options.transcription
            ? t(
                "Das Transkript ist noch nicht vollständig verarbeitet. Die neue Transkription vervollständigt es vor der Auswertung.",
                "The transcript has not been fully processed. Transcription completes it before analysis.",
              )
            : t(
                "Diese Auswertung verwendet nur den bisher erkannten Text. Aktiviere die Transkription, um die gesamte Aufnahme zu verarbeiten.",
                "This analysis uses only the text recognized so far. Enable transcription to process the entire recording.",
              )}
        </p>
      )}
      {options.transcription && (
        <ModelPicker
          label={t("Neue Transkription", "New transcription")}
          task="transcription"
          online
          value={options.transcription}
          t={t}
          onChange={(transcription) => patch({ transcription })}
        />
      )}
      {(m.videoFiles.length > 0 || m.visuals.length > 0) && (
        <>
          <label className="field-label">
            {t("Video und Bilder", "Video and images")}
            <select
              value={options.videoMode}
              onChange={(e) =>
                patch({
                  videoMode: e.target.value as RunOptions["videoMode"],
                  ...(e.target.value === "native" &&
                  options.vision.provider !== "gemini"
                    ? { vision: { provider: "gemini", model: "" } }
                    : {}),
                })
              }
            >
              <option value="reuse">
                {t(
                  "Vorhandene Bildbeschreibungen verwenden",
                  "Use existing image descriptions",
                )}
              </option>
              <option value="none">
                {t("Nur das Transkript verwenden", "Use transcript only")}
              </option>
              <option value="frames" disabled={!m.videoFiles.length}>
                {t("Bilder erneut auswerten", "Analyze images again")}
              </option>
              <option value="native" disabled={!m.videoFiles.length}>
                {t(
                  "Videoclips mit Gemini auswerten",
                  "Analyze video clips with Gemini",
                )}
              </option>
            </select>
          </label>
          {(options.videoMode === "frames" ||
            options.videoMode === "native") && (
            <ModelPicker
              label={t("Videoauswertung", "Video analysis")}
              task="vision"
              online
              nativeVideo={options.videoMode === "native"}
              value={options.vision}
              t={t}
              onChange={(vision) => patch({ vision })}
            />
          )}
        </>
      )}
      <div className="info-box">
        <div>
          <strong>{t("Datenübertragung", "Data transfer")}</strong>
          <p>
            {transmissions.length
              ? transmissions.join(" · ")
              : t(
                  "Die Auswertung erfolgt vollständig lokal.",
                  "Analysis runs entirely on this device.",
                )}
          </p>
          {transmissions.length > 0 && (
            <small>
              {t(
                "API-Kosten entstehen beim gewählten Anbieter. Das Anfragelimit ist keine Preisgrenze.",
                "Your provider bills API usage. The request budget is not a price limit.",
              )}
            </small>
          )}
        </div>
      </div>
      {!!missing.length && (
        <p className="warning-box">
          {t(
            "Installiere zuerst diese Modelle unter KI-Modelle:",
            "First install these models under AI models:",
          )}{" "}
          {Array.from(new Set(missing.map((s) => s.model))).join(", ")}
        </p>
      )}
      {!!error && (
        <p className="error-text" role="alert">
          {diagnostic(error, t)}
        </p>
      )}
      <div className="modal-footer">
        <button className="secondary" disabled={busy} onClick={onClose}>
          {t("Abbrechen", "Cancel")}
        </button>
        <button
          className="primary"
          disabled={busy || !canStart || !desktop}
          onClick={async () => {
            setBusy(true);
            setError("");
            try {
              onStarted(
                await api<Meeting>("start_analysis", { id: m.id, options }),
              );
              onClose();
            } catch (e) {
              setError(String(e));
            } finally {
              setBusy(false);
            }
          }}
        >
          {busy
            ? t("Wird gestartet …", "Starting …")
            : t("Neue Auswertung starten", "Start new analysis")}
        </button>
      </div>
    </Modal>
  );
}

export function RunHistory({
  meeting: m,
  t,
  act,
  update,
}: {
  meeting: Meeting;
  t: Translate;
  act: Act;
  update: (m: Meeting) => void;
}) {
  const runs = m.runs || [];
  const latest = runs.at(-1);
  const selected = runs.find((r) => r.id === m.selectedRunId);
  const [budget, setBudget] = useState(latest?.options.maxRequests || 2000);
  useEffect(
    () => setBudget(latest?.options.maxRequests || 2000),
    [latest?.id, latest?.options.maxRequests],
  );
  if (!runs.length) return null;
  return (
    <section
      className="panel run-history"
      aria-label={t("Auswertungen", "Analyses")}
    >
      {runs.some((r) => r.result) && (
        <label className="field-label">
          {t("Angezeigte Auswertung", "Displayed analysis")}
          <select
            value={m.selectedRunId || ""}
            onChange={(e) =>
              void act(async () =>
                update(
                  await api<Meeting>("select_analysis", {
                    id: m.id,
                    runId: e.target.value,
                  }),
                ),
              )
            }
          >
            {runs
              .filter((r) => r.result)
              .map((r, i) => (
                <option key={r.id} value={r.id}>
                  {i + 1}.{" "}
                  {r.id === "legacy"
                    ? t("Bisherige Auswertung", "Previous analysis")
                    : templateName(r.template, t)}{" "}
                  · {r.options.analysis.model} ·{" "}
                  {new Date(r.createdAt || m.createdAt).toLocaleString(
                    t("de-DE", "en-US"),
                  )}
                </option>
              ))}
          </select>
        </label>
      )}
      {selected && (
        <p className="muted small">
          {templateName(selected.template, t)} v{selected.template.version} ·{" "}
          {selected.options.analysis.provider} /{" "}
          {selected.options.analysis.model} · {selected.options.language} ·{" "}
          {selected.id === "legacy" ? (
            t("Verbrauch nicht separat erfasst", "Usage not tracked separately")
          ) : (
            <>
              {selected.cloudRequests} {t("Anfragen", "requests")} ·{" "}
              {selected.tokens.toLocaleString()}{" "}
              {t("Cloud-Tokens", "cloud tokens")}
            </>
          )}
        </p>
      )}
      {selected?.transcriptComplete === false && (
        <p className="warning-box">
          {t(
            "Diese Auswertung basiert auf einem noch nicht vollständig verarbeiteten Transkript.",
            "This analysis is based on a transcript that has not been fully processed.",
          )}
        </p>
      )}
      {latest && latest.state !== "complete" && (
        <div className="run-status" aria-live="polite">
          <strong>
            {templateName(latest.template, t)} ·{" "}
            {stageName(
              latest.state === "running" ? latest.stage : latest.state,
              t,
            )}
          </strong>
          {["queued", "running"].includes(latest.state) && (
            <>
              <progress
                aria-label={t(
                  "Fortschritt der Auswertung",
                  "Analysis progress",
                )}
                value={latest.total ? latest.completed : undefined}
                max={latest.total || 1}
              />
              <span>
                {latest.completed} / {latest.total || "…"}
              </span>
              <button
                className="text-button"
                onClick={() =>
                  void act(async () =>
                    update(
                      await api<Meeting>("cancel_analysis", {
                        id: m.id,
                        runId: latest.id,
                      }),
                    ),
                  )
                }
              >
                {t("Auswertung abbrechen", "Cancel analysis")}
              </button>
            </>
          )}
          <small>
            {latest.cloudRequests} {t("Anfragen", "requests")} ·{" "}
            {latest.tokens.toLocaleString()} {t("Cloud-Tokens", "cloud tokens")}
          </small>
          {latest.state === "cancelled" && m.processingRunId === latest.id && (
            <p>
              {t(
                "Der Abbruch wird abgeschlossen. Ein bereits laufender KI-Aufruf wird noch beendet.",
                "Cancellation is finishing. A model request already in progress is still completing.",
              )}
            </p>
          )}
          {latest.error && (
            <p className="error-text">{diagnostic(latest.error, t)}</p>
          )}
          {latest.state === "failed" && (
            <div className="field-row">
              <label className="field-label">
                {t(
                  "Anfragelimit dieses Durchlaufs",
                  "Request budget for this run",
                )}
                <input
                  type="number"
                  min={1}
                  max={100000}
                  value={budget}
                  onChange={(e) => setBudget(Number(e.target.value))}
                />
              </label>
              <button
                className="secondary"
                disabled={budget < 1 || budget > 100000}
                onClick={() =>
                  void act(async () =>
                    update(
                      await api<Meeting>("resume_analysis", {
                        id: m.id,
                        runId: latest.id,
                        maxRequests: budget,
                      }),
                    ),
                  )
                }
              >
                <RefreshCw size={16} />
                {t("Fortsetzen", "Resume")}
              </button>
            </div>
          )}
        </div>
      )}
      {runs.length > 1 && (
        <details>
          <summary>
            {t("Alle Durchläufe", "All runs")} ({runs.length})
          </summary>
          <ul className="run-list">
            {runs.map((r) => (
              <li key={r.id}>
                <span>
                  {templateName(r.template, t)} · {r.options.analysis.model} ·{" "}
                  {stageName(r.state, t)} ·{" "}
                  {new Date(r.createdAt || m.createdAt).toLocaleString(
                    t("de-DE", "en-US"),
                  )}
                </span>
                {r.result && (
                  <button
                    className="text-button"
                    onClick={() =>
                      void act(async () =>
                        update(
                          await api<Meeting>("select_analysis", {
                            id: m.id,
                            runId: r.id,
                          }),
                        ),
                      )
                    }
                  >
                    {t("Anzeigen", "Show")}
                  </button>
                )}
                {r.error && <small>{diagnostic(r.error, t)}</small>}
              </li>
            ))}
          </ul>
        </details>
      )}
    </section>
  );
}

export function ReportView({
  sections,
  run,
  meeting,
  t,
  onSource,
}: {
  sections: ReportSection[];
  run?: AnalysisRun;
  meeting: Meeting;
  t: Translate;
  onSource: (id: string) => void;
}) {
  const refs = (ids: string[]) =>
    ids.map((id) => {
      const s = (run?.transcript || meeting.transcript).find(
        (s) => s.id === id,
      );
      const v = (run?.visuals || meeting.visuals).find((v) => v.id === id);
      return (
        <button
          key={id}
          className="source-link"
          onClick={() => onSource(id)}
          title={s?.text || v?.text}
        >
          {duration(s?.startMs ?? v?.atMs ?? 0)}
        </button>
      );
    });
  return (
    <div className="report-sections">
      {sections.map((section) => (
        <section className="panel" key={section.id}>
          <h2>{section.title}</h2>
          {!section.items.length ? (
            <p className="muted">
              {t(
                "Dazu wurden keine Angaben festgehalten.",
                "No information was recorded for this section.",
              )}
            </p>
          ) : section.kind === "tasks" ? (
            <div className="table-scroll">
              <table>
                <thead>
                  <tr>
                    <th>{t("Aufgabe", "Task")}</th>
                    <th>{t("Verantwortlich", "Owner")}</th>
                    <th>{t("Termin", "Due")}</th>
                    <th>{t("Quellen", "Sources")}</th>
                  </tr>
                </thead>
                <tbody>
                  {section.items.map((item, i) => (
                    <tr key={i}>
                      <td>{item.text}</td>
                      <td>{item.owner || "—"}</td>
                      <td>{item.dueDate || "—"}</td>
                      <td>{refs(item.sources)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : section.kind === "paragraphs" ? (
            section.items.map((item, i) => (
              <p key={i}>
                {item.text}{" "}
                <span className="source-links">{refs(item.sources)}</span>
              </p>
            ))
          ) : (
            <ul className="result-list">
              {section.items.map((item, i) => (
                <li key={i}>
                  {item.text}{" "}
                  <span className="source-links">{refs(item.sources)}</span>
                </li>
              ))}
            </ul>
          )}
        </section>
      ))}
    </div>
  );
}

const emptyTemplate = (): ReportTemplate => ({
  id: "",
  version: 0,
  builtin: false,
  name: "",
  description: "",
  instructions: "",
  style: "",
  sections: [{ id: "section-1", title: "", kind: "paragraphs" }],
  inputs: [],
});
export function TemplatesPage({ t }: { t: Translate }) {
  const [templates, setTemplates] =
    useState<ReportTemplate[]>(bundledTemplates);
  const [editing, setEditing] = useState<ReportTemplate | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [deleting, setDeleting] = useState<ReportTemplate | null>(null);
  const refresh = async () =>
    setTemplates(await api<ReportTemplate[]>("list_templates"));
  useEffect(() => {
    refresh().catch((e) => setError(String(e)));
  }, []);
  const work = async (fn: () => Promise<void>) => {
    setBusy(true);
    setError("");
    try {
      await fn();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  const patch = (part: Partial<ReportTemplate>) =>
    setEditing((v) => (v ? { ...v, ...part } : v));
  return (
    <>
      <div className="page-heading">
        <div>
          <div className="eyebrow">{t("AUSWERTUNGEN", "ANALYSES")}</div>
          <h1>{t("Vorlagen", "Templates")}</h1>
          <p>
            {t(
              "Wiederverwendbare Anweisungen für deine Meeting-Protokolle.",
              "Reusable instructions for your meeting reports.",
            )}
          </p>
        </div>
        <div className="field-row">
          <button
            className="secondary"
            disabled={busy || !desktop}
            onClick={() =>
              void work(async () => {
                const path = await open({
                  multiple: false,
                  filters: [
                    { name: "MeetingPal Markdown", extensions: ["md"] },
                  ],
                });
                if (typeof path === "string") {
                  await api("import_template", { path });
                  await refresh();
                }
              })
            }
          >
            {t("Importieren", "Import")}
          </button>
          <button
            className="primary"
            onClick={() => {
              setError("");
              setEditing(emptyTemplate());
            }}
          >
            <Plus size={16} />
            {t("Eigene Vorlage", "Custom template")}
          </button>
        </div>
      </div>
      {error && !editing && (
        <p className="error-text" role="alert">
          {diagnostic(error, t)}
        </p>
      )}
      <div className="template-grid">
        {templates.map((v) => (
          <article className="panel template-card" key={v.id}>
            <FileText size={22} />
            <h2>{templateName(v, t)}</h2>
            <p>{t(v.description, v.descriptionEn || v.description)}</p>
            <p className="muted small">
              {v.sections
                .map((s) => t(s.title, s.titleEn || s.title))
                .join(" · ")}
            </p>
            <small>
              {v.builtin
                ? t("Mitgeliefert", "Built-in")
                : t("Eigene Vorlage", "Custom template")}{" "}
              · v{v.version}
            </small>
            <div className="field-row">
              <button
                className="secondary"
                onClick={() => {
                  setError("");
                  setEditing(structuredClone(v));
                }}
              >
                {v.builtin ? t("Ansehen", "View") : t("Bearbeiten", "Edit")}
              </button>
              <button
                className="text-button"
                onClick={() => {
                  setError("");
                  setEditing({
                    ...structuredClone(v),
                    id: "",
                    version: 0,
                    builtin: false,
                    name: templateName(v, t) + t(" – Kopie", " – Copy"),
                    nameEn: "",
                    descriptionEn: "",
                    sections: v.sections.map((s) => ({
                      ...s,
                      title: t(s.title, s.titleEn || s.title),
                      titleEn: "",
                    })),
                  });
                }}
              >
                {t("Duplizieren", "Duplicate")}
              </button>
              <button
                className="text-button"
                disabled={busy || !desktop}
                onClick={() =>
                  void work(async () => {
                    const path = await save({
                      defaultPath: `${v.name}.md`,
                      filters: [{ name: "Markdown", extensions: ["md"] }],
                    });
                    if (path) await api("export_template", { id: v.id, path });
                  })
                }
              >
                {t("Exportieren", "Export")}
              </button>
              {!v.builtin && (
                <button className="text-button" onClick={() => setDeleting(v)}>
                  {t("Löschen", "Delete")}
                </button>
              )}
            </div>
          </article>
        ))}
      </div>
      {editing && (
        <Modal
          className="template-editor"
          labelledBy="template-editor-title"
          onClose={() => !busy && setEditing(null)}
        >
          <div className="section-heading">
            <h2 id="template-editor-title">
              {editing.builtin
                ? templateName(editing, t)
                : t("Vorlage bearbeiten", "Edit template")}
            </h2>
            <button
              className="icon-button"
              aria-label={t("Schließen", "Close")}
              disabled={busy}
              onClick={() => setEditing(null)}
            >
              <X size={18} />
            </button>
          </div>
          {editing.builtin && (
            <p className="info-box">
              {t(
                "Dupliziere diese Vorlage, um sie anzupassen.",
                "Duplicate this template to customize it.",
              )}
            </p>
          )}
          <fieldset disabled={editing.builtin || busy}>
            <label className="field-label">
              {t("Name", "Name")}
              <input
                maxLength={200}
                value={editing.name}
                onChange={(e) => patch({ name: e.target.value, nameEn: "" })}
              />
            </label>
            <label className="field-label">
              {t("Beschreibung", "Description")}
              <input
                maxLength={2000}
                value={editing.description}
                onChange={(e) =>
                  patch({ description: e.target.value, descriptionEn: "" })
                }
              />
            </label>
            <label className="field-label">
              {t("Ziel und Arbeitsanweisungen", "Goal and instructions")}
              <textarea
                rows={6}
                maxLength={6000}
                value={editing.instructions}
                onChange={(e) => patch({ instructions: e.target.value })}
              />
            </label>
            <label className="field-label">
              {t("Schreibstil", "Writing style")}
              <input
                maxLength={1000}
                value={editing.style}
                onChange={(e) => patch({ style: e.target.value })}
              />
            </label>
            <h3>{t("Abschnitte und Reihenfolge", "Sections and order")}</h3>
            {editing.sections.map((s, i) => (
              <div className="template-section-editor" key={s.id}>
                <label className="field-label">
                  {t("Überschrift", "Heading")} {i + 1}
                  <input
                    maxLength={160}
                    value={s.title}
                    onChange={(e) =>
                      patch({
                        sections: editing.sections.map((v, j) =>
                          j === i
                            ? { ...v, title: e.target.value, titleEn: "" }
                            : v,
                        ),
                      })
                    }
                  />
                </label>
                <label className="field-label">
                  {t("Darstellung", "Presentation")} {i + 1}
                  <select
                    value={s.kind}
                    onChange={(e) =>
                      patch({
                        sections: editing.sections.map((v, j) =>
                          j === i
                            ? { ...v, kind: e.target.value as SectionKind }
                            : v,
                        ),
                      })
                    }
                  >
                    <option value="paragraphs">
                      {t("Absätze", "Paragraphs")}
                    </option>
                    <option value="bullets">{t("Liste", "List")}</option>
                    <option value="tasks">
                      {t("Aufgabentabelle", "Task table")}
                    </option>
                  </select>
                </label>
                <button
                  type="button"
                  className="text-button"
                  disabled={i === 0}
                  aria-label={t(
                    `Abschnitt ${i + 1} nach oben`,
                    `Move section ${i + 1} up`,
                  )}
                  onClick={() => {
                    const sections = [...editing.sections];
                    [sections[i - 1], sections[i]] = [
                      sections[i],
                      sections[i - 1],
                    ];
                    patch({ sections });
                  }}
                >
                  ↑
                </button>
                <button
                  type="button"
                  className="text-button"
                  disabled={i === editing.sections.length - 1}
                  aria-label={t(
                    `Abschnitt ${i + 1} nach unten`,
                    `Move section ${i + 1} down`,
                  )}
                  onClick={() => {
                    const sections = [...editing.sections];
                    [sections[i + 1], sections[i]] = [
                      sections[i],
                      sections[i + 1],
                    ];
                    patch({ sections });
                  }}
                >
                  ↓
                </button>
                <button
                  type="button"
                  className="text-button"
                  disabled={editing.sections.length === 1}
                  aria-label={t(
                    `Abschnitt ${i + 1} entfernen`,
                    `Remove section ${i + 1}`,
                  )}
                  onClick={() =>
                    patch({
                      sections: editing.sections.filter((_, j) => j !== i),
                    })
                  }
                >
                  <X size={16} />
                </button>
              </div>
            ))}
            <button
              type="button"
              className="secondary"
              disabled={editing.sections.length >= 8}
              onClick={() =>
                patch({
                  sections: [
                    ...editing.sections,
                    { id: crypto.randomUUID(), title: "", kind: "bullets" },
                  ],
                })
              }
            >
              {t("Abschnitt hinzufügen", "Add section")}
            </button>
            <h3>
              {t(
                "Zusätzliche Eingaben beim Start",
                "Additional inputs when starting",
              )}
            </h3>
            {editing.inputs.map((input, i) => (
              <div className="field-row" key={input.key}>
                <label className="field-label">
                  {t("Bezeichnung", "Label")} {i + 1}
                  <input
                    value={input.label}
                    maxLength={160}
                    onChange={(e) =>
                      patch({
                        inputs: editing.inputs.map((v, j) =>
                          j === i ? { ...v, label: e.target.value } : v,
                        ),
                      })
                    }
                  />
                </label>
                <label className="field-label">
                  {t("Vorgabe", "Default")} {i + 1}
                  <input
                    maxLength={1000}
                    value={input.defaultValue}
                    onChange={(e) =>
                      patch({
                        inputs: editing.inputs.map((v, j) =>
                          j === i ? { ...v, defaultValue: e.target.value } : v,
                        ),
                      })
                    }
                  />
                </label>
                <button
                  type="button"
                  className="text-button"
                  aria-label={t(
                    `Eingabe ${i + 1} entfernen`,
                    `Remove input ${i + 1}`,
                  )}
                  onClick={() =>
                    patch({ inputs: editing.inputs.filter((_, j) => j !== i) })
                  }
                >
                  <X size={16} />
                </button>
              </div>
            ))}
            <button
              type="button"
              className="secondary"
              disabled={editing.inputs.length >= 8}
              onClick={() =>
                patch({
                  inputs: [
                    ...editing.inputs,
                    { key: crypto.randomUUID(), label: "", defaultValue: "" },
                  ],
                })
              }
            >
              {t("Eingabe hinzufügen", "Add input")}
            </button>
          </fieldset>
          <details className="template-outline">
            <summary>{t("Aufbauvorschau", "Structure preview")}</summary>
            {editing.sections.map((s) => (
              <div key={s.id}>
                <h3>{s.title || t("Ohne Überschrift", "Untitled")}</h3>
                <p className="muted">
                  {s.kind === "tasks"
                    ? t(
                        "Aufgabe · Verantwortlich · Termin · Quellen",
                        "Task · Owner · Due · Sources",
                      )
                    : s.kind === "bullets"
                      ? t("• Einträge mit Quellen", "• Items with sources")
                      : t("Absätze mit Quellen", "Paragraphs with sources")}
                </p>
              </div>
            ))}
          </details>
          {error && (
            <p className="error-text" role="alert">
              {diagnostic(error, t)}
            </p>
          )}
          <div className="modal-footer">
            <button
              className="secondary"
              disabled={busy}
              onClick={() => setEditing(null)}
            >
              {t("Schließen", "Close")}
            </button>
            {!editing.builtin && (
              <button
                className="primary"
                disabled={
                  busy ||
                  !desktop ||
                  !editing.name.trim() ||
                  !editing.instructions.trim() ||
                  editing.sections.some((s) => !s.title.trim()) ||
                  editing.inputs.some((i) => !i.label.trim())
                }
                onClick={() =>
                  void work(async () => {
                    await api("save_template", { template: editing });
                    await refresh();
                    setEditing(null);
                  })
                }
              >
                {t("Vorlage speichern", "Save template")}
              </button>
            )}
          </div>
        </Modal>
      )}
      {deleting && (
        <Modal
          className="confirm-modal"
          labelledBy="delete-template-title"
          onClose={() => !busy && setDeleting(null)}
        >
          <h2 id="delete-template-title">
            {t("Vorlage löschen?", "Delete template?")}
          </h2>
          <p>
            {templateName(deleting, t)}.{" "}
            {t(
              "Gespeicherte Auswertungen behalten ihre Vorlagenversion.",
              "Saved analyses keep their template version.",
            )}
          </p>
          <div className="field-row">
            <button className="secondary" onClick={() => setDeleting(null)}>
              {t("Abbrechen", "Cancel")}
            </button>
            <button
              className="danger"
              disabled={busy}
              onClick={() =>
                void work(async () => {
                  await api("delete_template", { id: deleting.id });
                  await refresh();
                  setDeleting(null);
                })
              }
            >
              {t("Löschen", "Delete")}
            </button>
          </div>
          {error && (
            <p role="alert" className="error-text">
              {diagnostic(error, t)}
            </p>
          )}
        </Modal>
      )}
    </>
  );
}
