import {
  createContext,
  useContext,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  CalendarDays,
  CheckCircle2,
  CircleHelp,
  ListChecks,
  UserRound,
} from "lucide-react";
import { api } from "./api";
import { diagnostic } from "./diagnostics";
import { duration } from "./types";
import type {
  AnalysisResult,
  AnalysisRun,
  CitedText,
  EvidenceItem,
  Meeting,
  ReportSection,
  Translate,
} from "./types";
import {
  firstSourceTime,
  reportLayout,
  reportSections,
  reportTaskKey,
} from "./reportPresentation";
import "./reports.css";

interface ReportContextValue {
  t: Translate;
  sources: Map<string, { at: number; text: string }>;
  onSource: (id: string) => void;
  done: (section: string, index: number) => boolean;
  toggleTask: (section: string, index: number, done: boolean) => void;
  saving: boolean;
}
const ReportContext = createContext<ReportContextValue | null>(null);
function useReport() {
  const value = useContext(ReportContext);
  if (!value) throw new Error("Missing report context");
  return value;
}
function Sources({ ids }: { ids: string[] }) {
  const { t, sources, onSource } = useReport();
  const unique = [...new Set(ids)];
  if (!unique.length) return null;
  return (
    <details className="report-sources">
      <summary>
        {t(
          `${unique.length} ${unique.length === 1 ? "Beleg" : "Belege"}`,
          `${unique.length} ${unique.length === 1 ? "source" : "sources"}`,
        )}
      </summary>
      <div className="report-source-links">
        {unique.map((id) => {
          const source = sources.get(id);
          return (
            <button
              type="button"
              key={id}
              disabled={!source}
              onClick={() => onSource(id)}
              title={source?.text}
              aria-label={
                source
                  ? t(
                      `Quelle bei ${duration(source.at)} abspielen`,
                      `Play source at ${duration(source.at)}`,
                    )
                  : t("Quelle nicht verfügbar", "Source unavailable")
              }
            >
              {source
                ? duration(source.at)
                : t("Nicht verfügbar", "Unavailable")}
            </button>
          );
        })}
      </div>
    </details>
  );
}
function CitedDetail({ label, detail }: { label: string; detail: CitedText }) {
  return (
    <div className="report-detail-field">
      <dt>{label}</dt>
      <dd>
        <p>{detail.text}</p>
        <Sources ids={detail.sources} />
      </dd>
    </div>
  );
}
function DecisionFields({ item }: { item: EvidenceItem }) {
  const { t } = useReport();
  return (
    <dl className="report-decision-fields">
      {item.rationale && (
        <CitedDetail
          label={t("Begründung", "Rationale")}
          detail={item.rationale}
        />
      )}
      {item.conditions && (
        <CitedDetail
          label={t("Bedingung", "Condition")}
          detail={item.conditions}
        />
      )}
      {item.alternatives?.map((detail, index) => (
        <CitedDetail
          key={index}
          label={t("Besprochene Alternative", "Discussed alternative")}
          detail={detail}
        />
      ))}
    </dl>
  );
}
function DecisionStatus({
  status,
}: {
  status: EvidenceItem["decisionStatus"];
}) {
  const { t } = useReport();
  if (!status) return null;
  const labels = {
    accepted: t("Beschlossen", "Agreed"),
    conditional: t("Bedingte Zustimmung", "Conditional agreement"),
    proposed: t("Vorschlag", "Proposed"),
    pending: t("Ausstehend", "Pending"),
  };
  return (
    <span className={`report-status ${status === "accepted" ? "" : "pending"}`}>
      {labels[status]}
    </span>
  );
}
function Entry({ item, numbered }: { item: EvidenceItem; numbered?: number }) {
  const { t } = useReport();
  const details = !!(
    item.rationale ||
    item.conditions ||
    item.alternatives?.length
  );
  return (
    <article
      className={`report-entry ${numbered !== undefined ? "numbered" : ""}`}
    >
      {numbered !== undefined && (
        <span className="report-number" aria-hidden="true">
          {String(numbered + 1).padStart(2, "0")}
        </span>
      )}
      <div>
        <DecisionStatus status={item.decisionStatus} />
        {item.title && <h4>{item.title}</h4>}
        <p>{item.text}</p>
        <Sources ids={item.sources} />
        {details && (
          <details className="report-details">
            <summary>
              {t("Begründung und Details", "Rationale and details")}
            </summary>
            <DecisionFields item={item} />
          </details>
        )}
      </div>
    </article>
  );
}
function Empty() {
  const { t } = useReport();
  return (
    <p className="report-muted report-empty">
      {t(
        "Dazu wurden keine Angaben festgehalten.",
        "No information was recorded for this section.",
      )}
    </p>
  );
}
function TaskLabel({
  section,
  item,
  index,
}: {
  section: string;
  item: EvidenceItem;
  index: number;
}) {
  const { t, done, toggleTask, saving } = useReport();
  const checked = done(section, index);
  return (
    <label className={`report-task-label ${checked ? "completed" : ""}`}>
      <input
        type="checkbox"
        checked={checked}
        disabled={saving}
        onChange={(event) => toggleTask(section, index, event.target.checked)}
        aria-label={t(
          `Aufgabe erledigt: ${item.title || item.text}`,
          `Task completed: ${item.title || item.text}`,
        )}
      />
      <span>
        {item.title && item.title !== item.text && (
          <strong>{item.title}</strong>
        )}
        <span>{item.text}</span>
      </span>
    </label>
  );
}
function Tasks({
  section,
  compact = false,
}: {
  section: ReportSection;
  compact?: boolean;
}) {
  const { t, done } = useReport();
  const [unassigned, setUnassigned] = useState(false);
  const count = section.items.filter((item) => !item.owner?.trim()).length;
  const completed = section.items.filter((_, index) =>
    done(section.id, index),
  ).length;
  const rows = section.items
    .map((item, index) => ({ item, index }))
    .filter(({ item }) => !unassigned || !item.owner?.trim());
  return (
    <section
      className={`report-section ${compact ? "report-surface" : ""}`}
      aria-label={section.title}
    >
      <h3 className="report-section-heading">
        <ListChecks size={19} aria-hidden="true" />
        {section.title}
      </h3>
      {!section.items.length ? (
        <Empty />
      ) : (
        <>
          {!compact && (
            <div className="report-task-toolbar">
              <div
                className="report-filters"
                aria-label={t("Aufgaben filtern", "Filter tasks")}
              >
                <button
                  type="button"
                  aria-pressed={!unassigned}
                  onClick={() => setUnassigned(false)}
                >
                  {t("Alle", "All")} · {section.items.length}
                </button>
                <button
                  type="button"
                  aria-pressed={unassigned}
                  onClick={() => setUnassigned(true)}
                >
                  {t("Ohne Zuständigkeit", "Unassigned")} · {count}
                </button>
              </div>
              <span className="report-muted report-small" role="status">
                {t(
                  `${completed} von ${section.items.length} abgehakt`,
                  `${completed} of ${section.items.length} completed`,
                )}
              </span>
            </div>
          )}
          {compact ? (
            <div className="report-task-cards">
              {rows.map(({ item, index }) => (
                <article key={index} className="report-task-card">
                  <TaskLabel section={section.id} item={item} index={index} />
                  <div className="report-task-meta">
                    <span>
                      <UserRound size={14} aria-hidden="true" />
                      {item.owner?.trim() ||
                        t("Zuständigkeit nicht genannt", "Owner not specified")}
                    </span>
                    <span>
                      <CalendarDays size={14} aria-hidden="true" />
                      {item.dueDate?.trim() ||
                        t("Termin nicht genannt", "Date not specified")}
                    </span>
                  </div>
                  <Sources ids={item.sources} />
                </article>
              ))}
            </div>
          ) : (
            <>
              <div className="report-task-table-wrap">
                <table className="report-task-table">
                  <thead>
                    <tr>
                      <th>{t("Aufgabe", "Task")}</th>
                      <th>{t("Verantwortlich", "Owner")}</th>
                      <th>{t("Termin", "Due")}</th>
                      <th>{t("Belege", "Sources")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {rows.map(({ item, index }) => (
                      <tr key={index}>
                        <td>
                          <TaskLabel
                            section={section.id}
                            item={item}
                            index={index}
                          />
                        </td>
                        <td data-label={t("Verantwortlich", "Owner")}>
                          {item.owner?.trim() || (
                            <span className="report-muted">
                              {t("Nicht genannt", "Not specified")}
                            </span>
                          )}
                        </td>
                        <td data-label={t("Termin", "Due")}>
                          {item.dueDate?.trim() || (
                            <span className="report-muted">
                              {t("Nicht genannt", "Not specified")}
                            </span>
                          )}
                        </td>
                        <td>
                          <Sources ids={item.sources} />
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
                {!rows.length && (
                  <p className="report-empty">
                    {t(
                      "Alle Aufgaben haben eine Zuständigkeit.",
                      "Every task has an owner.",
                    )}
                  </p>
                )}
              </div>
              {count > 0 && (
                <aside className="report-task-note">
                  <CircleHelp size={19} aria-hidden="true" />
                  <div>
                    <strong>
                      {t("Zuständigkeiten klären", "Clarify ownership")}
                    </strong>
                    <p>
                      {t(
                        `Für ${count} ${count === 1 ? "Aufgabe" : "Aufgaben"} wurde keine Zuständigkeit genannt.`,
                        `No owner was specified for ${count} ${count === 1 ? "task" : "tasks"}.`,
                      )}
                    </p>
                  </div>
                </aside>
              )}
            </>
          )}
        </>
      )}
    </section>
  );
}
function Section({
  section,
  numbered = false,
}: {
  section: ReportSection;
  numbered?: boolean;
}) {
  if (section.kind === "tasks") return <Tasks section={section} />;
  return (
    <section
      className="report-section report-surface"
      aria-label={section.title}
    >
      <h3 className="report-section-heading">{section.title}</h3>
      {section.items.length ? (
        section.items.map((item, index) => (
          <Entry
            key={index}
            item={item}
            numbered={numbered ? index : undefined}
          />
        ))
      ) : (
        <Empty />
      )}
    </section>
  );
}
function Overview({ sections }: { sections: ReportSection[] }) {
  const summary = sections.find((s) => s.id === "summary");
  const decisions = sections.find((s) => s.id === "decisions");
  const tasks = sections.filter((s) => s.kind === "tasks");
  const questions = sections.find((s) => s.id === "questions");
  const used = new Set([summary, decisions, questions, ...tasks]);
  return (
    <>
      {summary && (
        <section className="report-summary" aria-label={summary.title}>
          <h3>{summary.title}</h3>
          {summary.items.length ? (
            summary.items.map((item, index) => (
              <Entry key={index} item={item} />
            ))
          ) : (
            <Empty />
          )}
        </section>
      )}
      <div className="report-overview-columns">
        <div className="report-stack">
          {decisions && (
            <section className="report-section report-surface">
              <h3 className="report-section-heading">
                <CheckCircle2 size={19} aria-hidden="true" />
                {decisions.title}
              </h3>
              {decisions.items.length ? (
                decisions.items.map((item, index) => (
                  <Entry key={index} item={item} />
                ))
              ) : (
                <Empty />
              )}
            </section>
          )}
          {sections
            .filter((s) => !used.has(s) && s.items.length)
            .map((s) => (
              <Section key={s.id} section={s} />
            ))}
        </div>
        <div className="report-stack">
          {tasks.map((s) => (
            <Tasks key={s.id} section={s} compact />
          ))}
          {questions && <Section section={questions} />}
        </div>
      </div>
    </>
  );
}
function Brief({ sections }: { sections: ReportSection[] }) {
  return (
    <div className="report-reading-sheet">
      {sections.map((section) =>
        section.kind === "tasks" ? (
          <Tasks key={section.id} section={section} compact />
        ) : (
          <section
            key={section.id}
            className="report-section"
            aria-label={section.title}
          >
            <h3>{section.title}</h3>
            {section.items.length ? (
              section.items.map((item, index) => (
                <Entry key={index} item={item} numbered={index} />
              ))
            ) : (
              <Empty />
            )}
          </section>
        ),
      )}
    </div>
  );
}
function Decisions({ sections }: { sections: ReportSection[] }) {
  const { t } = useReport();
  const [selected, setSelected] = useState(0);
  const detailId = useId();
  const decisionSections = sections.filter(
    (s) => s.id === "decisions" || s.id === "pending",
  );
  const entries = decisionSections.flatMap((s) =>
    s.items.map((item) => ({ item, section: s })),
  );
  const current = entries[selected] || entries[0];
  return (
    <>
      {current ? (
        <div className="report-decision-layout">
          <nav
            className="report-decision-nav"
            aria-label={t("Entscheidung auswählen", "Select a decision")}
          >
            {entries.map(({ item, section }, index) => (
              <button
                type="button"
                key={index}
                aria-pressed={selected === index}
                aria-controls={detailId}
                onClick={() => setSelected(index)}
              >
                <span className="report-number">
                  {String(index + 1).padStart(2, "0")}
                </span>
                <span className="report-decision-nav-title">
                  {item.title || item.text}
                </span>
                <DecisionStatus
                  status={
                    item.decisionStatus ||
                    (section.id === "pending" ? "pending" : null)
                  }
                />
              </button>
            ))}
          </nav>
          <article
            className="report-decision-record report-surface"
            id={detailId}
            aria-live="polite"
          >
            <DecisionStatus
              status={
                current.item.decisionStatus ||
                (current.section.id === "pending" ? "pending" : null)
              }
            />
            <h3>{current.item.title || current.section.title}</h3>
            <p>{current.item.text}</p>
            <Sources ids={current.item.sources} />
            <DecisionFields item={current.item} />
          </article>
        </div>
      ) : (
        <Empty />
      )}
      {sections
        .filter((s) => !decisionSections.includes(s))
        .map((s) => (
          <Section key={s.id} section={s} />
        ))}
    </>
  );
}
function Timeline({ section }: { section: ReportSection }) {
  const { sources, t } = useReport();
  const times = useMemo(
    () => new Map([...sources].map(([id, value]) => [id, value.at])),
    [sources],
  );
  const entries = useMemo(
    () =>
      section.items
        .map((item, index) => ({
          item,
          index,
          at: firstSourceTime(item, times),
        }))
        .sort(
          (a, b) =>
            (a.at ?? Infinity) - (b.at ?? Infinity) || a.index - b.index,
        ),
    [section.items, times],
  );
  const [expanded, setExpanded] = useState(
    () => new Set(entries.slice(0, 2).map((e) => e.index)),
  );
  const allOpen = entries.every((e) => expanded.has(e.index));
  return (
    <section className="report-section" aria-label={section.title}>
      <div className="report-timeline-heading">
        <h3>{section.title}</h3>
        {entries.length > 0 && (
          <button
            type="button"
            className="text-button"
            onClick={() =>
              setExpanded(new Set(allOpen ? [] : entries.map((e) => e.index)))
            }
          >
            {allOpen
              ? t("Alle Kapitel schließen", "Collapse all chapters")
              : t("Alle Kapitel öffnen", "Expand all chapters")}
          </button>
        )}
      </div>
      {!entries.length ? (
        <Empty />
      ) : (
        <div className="report-timeline">
          {entries.map(({ item, index, at }, order) => (
            <div className="report-chapter" key={index}>
              <span className="report-chapter-time">
                {at === undefined ? "—" : duration(at)}
              </span>
              <details
                className="report-chapter-body"
                open={expanded.has(index)}
                onToggle={(event) => {
                  const open = event.currentTarget.open;
                  setExpanded((current) => {
                    if (current.has(index) === open) return current;
                    const next = new Set(current);
                    if (open) next.add(index);
                    else next.delete(index);
                    return next;
                  });
                }}
              >
                <summary>
                  {item.title || t(`Thema ${order + 1}`, `Topic ${order + 1}`)}
                </summary>
                <p>{item.text}</p>
                <Sources ids={item.sources} />
                <DecisionFields item={item} />
              </details>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}

export function ReportView({
  result,
  run,
  meeting,
  t,
  onSource,
  onMeetingChange,
}: {
  result: AnalysisResult;
  run?: AnalysisRun;
  meeting: Meeting;
  t: Translate;
  onSource: (id: string) => void;
  onMeetingChange: (m: Meeting) => void;
}) {
  const layout = reportLayout(run);
  const sections = reportSections(result, t);
  const [saving, setSaving] = useState(false);
  const [optimisticTasks, setOptimisticTasks] = useState<
    Record<string, boolean>
  >({});
  const [error, setError] = useState("");
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const sources = useMemo(
    () =>
      new Map([
        ...(run?.transcript || meeting.transcript).map(
          (s) => [s.id, { at: s.startMs, text: s.text }] as const,
        ),
        ...(run?.visuals || meeting.visuals).map(
          (s) => [s.id, { at: s.atMs, text: s.text }] as const,
        ),
      ]),
    [run?.transcript, run?.visuals, meeting.transcript, meeting.visuals],
  );
  const done = (section: string, index: number) => {
    const key = reportTaskKey(run?.id, result.generatedAt, section, index);
    return (
      optimisticTasks[key] ?? !!meeting.completedReportTasks?.includes(key)
    );
  };
  async function toggleTask(
    sectionId: string,
    itemIndex: number,
    completed: boolean,
  ) {
    if (saving) return;
    const key = reportTaskKey(
      run?.id,
      result.generatedAt,
      sectionId,
      itemIndex,
    );
    setOptimisticTasks((current) => ({ ...current, [key]: completed }));
    setSaving(true);
    setError("");
    try {
      const saved = await api<Meeting>("set_report_task_done", {
        id: meeting.id,
        runId: run?.id || null,
        generatedAt: result.generatedAt,
        sectionId,
        itemIndex,
        done: completed,
      });
      if (mounted.current) onMeetingChange(saved);
    } catch (cause) {
      setError(diagnostic(String(cause), t));
    } finally {
      setOptimisticTasks((current) => {
        const next = { ...current };
        delete next[key];
        return next;
      });
      setSaving(false);
    }
  }
  const titles = {
    minutes: t("Ergebnisübersicht", "Outcome overview"),
    brief: t("Kurzprotokoll", "Brief minutes"),
    decisions: t("Entscheidungsakte", "Decision record"),
    actions: t("Wer macht was bis wann?", "Who does what by when?"),
    chronological: t("Das Gespräch nach Themen", "Discussion by topic"),
    custom: run
      ? t(run.template.name, run.template.nameEn || run.template.name)
      : t("Auswertung", "Report"),
  };
  return (
    <ReportContext.Provider
      value={{ t, sources, onSource, done, toggleTask, saving }}
    >
      <div className={`report-view report-${layout}`}>
        <div className="report-view-heading">
          <h2>{titles[layout]}</h2>
        </div>
        {error && (
          <p className="warning-box" role="alert">
            {error}
          </p>
        )}
        {layout === "minutes" ? (
          <Overview sections={sections} />
        ) : layout === "brief" ? (
          <Brief sections={sections} />
        ) : layout === "decisions" ? (
          <Decisions sections={sections} />
        ) : layout === "chronological" ? (
          sections.map((section) =>
            section.id === "discussion" ? (
              <Timeline key={section.id} section={section} />
            ) : (
              <Section key={section.id} section={section} />
            ),
          )
        ) : (
          sections.map((section) => (
            <Section key={section.id} section={section} />
          ))
        )}
      </div>
    </ReportContext.Provider>
  );
}
