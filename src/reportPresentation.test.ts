import { describe, expect, it } from "vitest";
import {
  firstSourceTime,
  reportLayout,
  reportSections,
  reportTaskKey,
} from "./reportPresentation";
import type { AnalysisResult, AnalysisRun } from "./types";

describe("report presentation compatibility", () => {
  it("keeps all legacy result categories and uses the outcome overview by default", () => {
    const item = { text: "Complete original text", sources: ["source"] };
    const result: AnalysisResult = {
      summary: [item],
      decisions: [item],
      tasks: [item],
      questions: [item],
      topics: [item],
      generatedAt: "",
      provisional: false,
    };
    expect(
      reportSections(result, (de) => de).map((s) => [s.id, s.items]),
    ).toEqual(
      ["summary", "decisions", "tasks", "questions", "topics"].map((id) => [
        id,
        [item],
      ]),
    );
    expect(reportLayout()).toBe("minutes");
    expect(reportLayout({ id: "legacy" } as AnalysisRun)).toBe("minutes");
    expect(
      reportLayout({
        id: "custom",
        template: { id: "minutes", builtin: false },
      } as AnalysisRun),
    ).toBe("custom");
  });
  it("uses the earliest real source and never invents 00:00 for missing sources", () => {
    const times = new Map([
      ["later", 5000],
      ["earlier", 2000],
    ]);
    expect(
      firstSourceTime(
        { text: "Topic", sources: ["later", "missing", "earlier"] },
        times,
      ),
    ).toBe(2000);
    expect(
      firstSourceTime({ text: "Topic", sources: ["missing"] }, times),
    ).toBeUndefined();
  });
  it("isolates task completion by report and remains compatible with migrated legacy reports", () => {
    expect(reportTaskKey(undefined, "date", "tasks", 0)).toBe(
      '["legacy","date","tasks",0]',
    );
    expect(reportTaskKey("legacy", "date", "tasks", 0)).toBe(
      reportTaskKey(undefined, "date", "tasks", 0),
    );
    expect(reportTaskKey("next", "date", "tasks", 0)).not.toBe(
      reportTaskKey("legacy", "date", "tasks", 0),
    );
  });
});
