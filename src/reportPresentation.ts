import type {
  AnalysisResult,
  AnalysisRun,
  EvidenceItem,
  ReportSection,
  Translate,
} from "./types";

export type ReportLayout =
  | "minutes"
  | "brief"
  | "decisions"
  | "actions"
  | "chronological"
  | "custom";
export function reportLayout(run?: AnalysisRun): ReportLayout {
  if (!run || run.id === "legacy") return "minutes";
  if (!run.template.builtin) return "custom";
  const id = run.template.id;
  return ["minutes", "brief", "decisions", "actions", "chronological"].includes(
    id,
  )
    ? (id as ReportLayout)
    : "custom";
}
export function reportSections(
  result: AnalysisResult,
  t: Translate,
): ReportSection[] {
  if (result.sections?.length) return result.sections;
  return [
    {
      id: "summary",
      title: t("Zusammenfassung", "Summary"),
      kind: "paragraphs",
      items: result.summary,
    },
    {
      id: "decisions",
      title: t("Beschlüsse", "Decisions"),
      kind: "bullets",
      items: result.decisions,
    },
    {
      id: "tasks",
      title: t("Nächste Schritte", "Next steps"),
      kind: "tasks",
      items: result.tasks,
    },
    {
      id: "questions",
      title: t("Offene Fragen", "Open questions"),
      kind: "bullets",
      items: result.questions,
    },
    {
      id: "topics",
      title: t("Themen", "Topics"),
      kind: "paragraphs",
      items: result.topics,
    },
  ];
}
export const reportTaskKey = (
  runId: string | undefined,
  generatedAt: string,
  sectionId: string,
  index: number,
) => JSON.stringify([runId || "legacy", generatedAt, sectionId, index]);

export function firstSourceTime(
  item: EvidenceItem,
  times: Map<string, number>,
): number | undefined {
  const found = item.sources
    .map((id) => times.get(id))
    .filter((n): n is number => n !== undefined);
  return found.length ? Math.min(...found) : undefined;
}
