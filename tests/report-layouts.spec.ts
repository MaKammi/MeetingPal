import { expect, test, type Page } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";
import {
  defaultConfig,
  type AnalysisResult,
  type AnalysisRun,
  type EvidenceItem,
  type Meeting,
  type ReportTemplate,
} from "../src/types";
import bundled from "../resources/report-templates.json" with { type: "json" };

async function fixture(page: Page, locale = "de") {
  const config = { ...defaultConfig(), title: "IT-Jour fixe" };
  const transcript = [
    { id: "s1", startMs: 2000, endMs: 4000, text: "Die SGW trägt die Kosten." },
    {
      id: "s2",
      startMs: 5000,
      endMs: 7000,
      text: "Alternativ bleibt der Verteiler kostenlos.",
    },
    {
      id: "s3",
      startMs: 15000,
      endMs: 17000,
      text: "Pluspol testet Ende Januar die Backups.",
    },
  ].map((s) => ({ ...s, speaker: null, provisional: false, edited: false }));
  const decision: EvidenceItem = {
    title: "Pressekonto umwandeln",
    text: "Das Presseteam hat vorläufig zugestimmt.",
    sources: ["s1"],
    decisionStatus: "conditional",
    rationale: { text: "Gemeinsames Arbeiten erleichtern.", sources: ["s1"] },
    conditions: { text: "SGW trägt die Kosten.", sources: ["s1"] },
    alternatives: [
      { text: "Kostenlosen Verteiler beibehalten.", sources: ["s2"] },
    ],
  };
  const tasks: EvidenceItem[] = [
    {
      title: "Backups testen",
      text: "Wiederherstellung des Webservers testen.",
      sources: ["s3"],
      owner: "Pluspol",
      dueDate: "Ende Januar",
    },
    {
      text: "Christian und Volker über die Kostenlage informieren.",
      sources: ["s1"],
      owner: null,
      dueDate: null,
    },
  ];
  const bySection: Record<string, EvidenceItem[]> = {
    summary: [
      {
        title: "Kosten trennen",
        text: "Die SGW übernimmt ihre IT-Kosten. Die Backups werden geprüft.",
        sources: ["s1", "s3"],
      },
    ],
    decisions: [
      decision,
      {
        text: "Vollständiger alter Beschluss ohne neue Metadaten bleibt lesbar.",
        sources: ["s3"],
      },
    ],
    tasks,
    next: tasks,
    questions: [
      { text: "Wie werden die Kosten genau aufgeteilt?", sources: ["s1"] },
    ],
    discussion: [
      {
        title: "Backups",
        text: "Wiederherstellung Ende Januar prüfen.",
        sources: ["s3"],
      },
      {
        title: "IT-Kosten",
        text: "Die Verteilung der Kosten wurde besprochen.",
        sources: ["s1"],
      },
    ],
    outcomes: [
      { text: "Der Wiederherstellungstest wurde vereinbart.", sources: ["s3"] },
    ],
    alternatives: [
      {
        text: "Eine nicht eindeutig zugeordnete Alternative bleibt vollständig erhalten.",
        sources: ["s2"],
      },
    ],
    pending: [],
    dependencies: [
      {
        text: "Die Zuständigkeit für die E-Mail muss geklärt werden.",
        sources: ["s1"],
      },
    ],
  };
  const m: Meeting = {
    id: "layout-meeting",
    createdAt: "2026-12-09T10:00:00Z",
    updatedAt: "2026-12-09T10:00:00Z",
    config,
    status: "complete",
    durationMs: 30000,
    tags: [],
    notes: "",
    markers: [],
    media: [
      {
        id: "audio",
        startMs: 0,
        endMs: 30000,
        mixed: "recording.wav",
        microphone: null,
        desktop: null,
      },
    ],
    transcript,
    analysis: null,
    visuals: [],
    answers: [],
    warnings: [],
    cloudRequests: 0,
    tokens: 0,
    videoFiles: [],
    playbackFile: null,
    completedReportTasks: [],
  };
  m.runs = (bundled as ReportTemplate[]).map((template) => {
    const result: AnalysisResult = {
      sections: template.sections.map((s) => ({
        ...s,
        items: structuredClone(bySection[s.id] || []),
      })),
      summary: [],
      tasks: [],
      topics: [],
      decisions: [],
      questions: [],
      provisional: false,
      generatedAt: m.createdAt,
    };
    return {
      id: template.id,
      createdAt: m.createdAt,
      completedAt: m.createdAt,
      state: "complete",
      stage: "complete",
      completed: 1,
      total: 1,
      error: null,
      options: {
        templateId: template.id,
        language: "de",
        detail: "standard",
        analysis: config.analysis,
        transcription: null,
        videoMode: "reuse",
        vision: config.vision,
        maxRequests: 2000,
        inputs: {},
      },
      template,
      transcript,
      visuals: [],
      result,
      cloudRequests: 0,
      tokens: 0,
    } satisfies AnalysisRun;
  });
  m.selectedRunId = "minutes";
  m.analysis = m.runs.find((r) => r.id === "minutes")!.result;
  const calls: { command: string; args: any }[] = [];
  let rejectNextSave = false;
  await page.exposeFunction(
    "reportInvoke",
    (command: string, args: any = {}) => {
      calls.push({ command, args });
      const summary = {
        id: m.id,
        title: config.title,
        createdAt: m.createdAt,
        durationMs: m.durationMs,
        status: m.status,
        tags: [],
        mode: config.mode,
        offline: true,
      };
      if (command === "bootstrap")
        return {
          settings: { locale, updateChecks: "manual", defaultConfig: config },
          activeMeeting: null,
          meetings: [summary],
          models: [],
          runtimes: {},
          keys: {},
          dataDirectory: "test",
        };
      if (command === "get_meeting") return m;
      if (command === "list_meetings") return [summary];
      if (command === "get_jobs") return [];
      if (command === "list_templates") return bundled;
      if (command === "media_path") return "recording.wav";
      if (command === "select_analysis") {
        m.selectedRunId = args.runId;
        m.analysis = m.runs!.find((r) => r.id === args.runId)!.result;
        return m;
      }
      if (command === "set_report_task_done") {
        if (rejectNextSave) {
          rejectNextSave = false;
          throw new Error("This task is no longer available.");
        }
        const key = JSON.stringify([
          args.runId || "legacy",
          args.generatedAt,
          args.sectionId,
          args.itemIndex,
        ]);
        m.completedReportTasks = m.completedReportTasks!.filter(
          (k) => k !== key,
        );
        if (args.done) m.completedReportTasks.push(key);
        return m;
      }
      return 0;
    },
  );
  await page.addInitScript(() =>
    Object.assign(window, {
      isTauri: true,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        convertFileSrc: () => "http://asset.localhost/recording.wav",
        invoke: (cmd: string, args = {}) =>
          (window as any).reportInvoke(cmd, args),
      },
    }),
  );
  const wav = Buffer.alloc(44 + 8000 * 2 * 30);
  wav.write("RIFF", 0);
  wav.writeUInt32LE(wav.length - 8, 4);
  wav.write("WAVEfmt ", 8);
  wav.writeUInt32LE(16, 16);
  wav.writeUInt16LE(1, 20);
  wav.writeUInt16LE(1, 22);
  wav.writeUInt32LE(8000, 24);
  wav.writeUInt32LE(16000, 28);
  wav.writeUInt16LE(2, 32);
  wav.writeUInt16LE(16, 34);
  wav.write("data", 36);
  wav.writeUInt32LE(wav.length - 44, 40);
  await page.route("http://asset.localhost/**", (route) =>
    route.fulfill({ contentType: "audio/wav", body: wav }),
  );
  await page.goto("/");
  await page.getByRole("button", { name: /IT-Jour fixe/ }).click();
  return {
    m,
    calls,
    failNextSave: () => {
      rejectNextSave = true;
    },
  };
}

for (const locale of ["de", "en"]) {
  test(`five readable protocol layouts with accessible source details (${locale})`, async ({
    page,
  }) => {
    test.setTimeout(90000);
    await fixture(page, locale);
    const de = locale === "de";
    await expect(
      page.getByRole("heading", {
        name: de ? "Ergebnisübersicht" : "Outcome overview",
      }),
    ).toBeVisible();
    const picker = page.getByLabel(
      de ? "Angezeigte Auswertung" : "Displayed analysis",
    );
    for (const [id, className] of [
      ["minutes", "report-minutes"],
      ["brief", "report-brief"],
      ["decisions", "report-decisions"],
      ["actions", "report-actions"],
      ["chronological", "report-chronological"],
    ]) {
      await picker.selectOption(id);
      const view = page.locator(`.${className}`);
      await expect(view).toBeVisible();
      if (id === "decisions") {
        await expect(
          view.getByText("SGW trägt die Kosten.", { exact: true }),
        ).toBeVisible();
        await expect(
          view.getByText("Kostenlosen Verteiler beibehalten.", { exact: true }),
        ).toBeVisible();
        await view
          .getByRole("button", { name: /Vollständiger alter Beschluss/ })
          .click();
        await expect(view.locator(".report-decision-record")).toContainText(
          "Vollständiger alter Beschluss ohne neue Metadaten bleibt lesbar.",
        );
        await expect(
          view.getByText(
            "Eine nicht eindeutig zugeordnete Alternative bleibt vollständig erhalten.",
          ),
        ).toBeVisible();
      }
      if (id === "chronological") {
        await expect(
          view.locator(".report-chapter-body > summary").first(),
        ).toHaveText("IT-Kosten");
        await view
          .getByRole("button", {
            name: de ? "Alle Kapitel schließen" : "Collapse all chapters",
          })
          .click();
        await expect(view.locator(".report-chapter-body[open]")).toHaveCount(0);
        await view
          .getByRole("button", {
            name: de ? "Alle Kapitel öffnen" : "Expand all chapters",
          })
          .click();
        await expect(view.locator(".report-chapter-body[open]")).toHaveCount(2);
      }
      expect(
        (
          await new AxeBuilder({ page })
            .withTags(["wcag2a", "wcag2aa", "wcag21aa"])
            .analyze()
        ).violations,
      ).toEqual([]);
      if (de) await view.screenshot({ path: `runtime-data/report-${id}.png` });
      await page.setViewportSize({ width: 720, height: 1000 });
      expect(
        await view.evaluate((el) => el.scrollWidth <= el.clientWidth + 1),
      ).toBe(true);
      await page.setViewportSize({ width: 1320, height: 900 });
    }
    await page
      .getByRole("button", {
        name: de ? "Auswertung erstellen" : "Create analysis",
        exact: true,
      })
      .click();
    await expect(
      page
        .getByRole("dialog")
        .getByRole("combobox", {
          name: de ? "Vorlage" : "Template",
          exact: true,
        }),
    ).toHaveValue("minutes");
  });
}

test("tasks persist across navigation/reload, are isolated by analysis, and source buttons seek the recording", async ({
  page,
}) => {
  const { calls, failNextSave } = await fixture(page);
  const picker = page.getByLabel("Angezeigte Auswertung");
  await picker.selectOption("actions");
  await page.getByRole("button", { name: "Ohne Zuständigkeit · 1" }).click();
  await expect(page.locator(".report-task-table tbody tr")).toHaveCount(1);
  await expect(
    page.getByRole("cell", { name: "Nicht genannt", exact: true }),
  ).toHaveCount(2);
  const task = page.getByRole("checkbox", {
    name: /Aufgabe erledigt: Christian/,
  });
  await task.check();
  await expect(task).toBeEnabled();
  await expect(task).toBeChecked();
  expect(
    calls.find((c) => c.command === "set_report_task_done")?.args,
  ).toMatchObject({
    runId: "actions",
    sectionId: "tasks",
    itemIndex: 1,
    done: true,
  });
  await picker.selectOption("minutes");
  await expect(task).not.toBeChecked();
  await picker.selectOption("actions");
  await expect(task).toBeChecked();
  await page.reload();
  await page.getByRole("button", { name: /IT-Jour fixe/ }).click();
  await expect(task).toBeChecked();
  await task.uncheck();
  await expect(task).toBeEnabled();
  await expect(task).not.toBeChecked();
  failNextSave();
  await task.click();
  await expect(task).toBeEnabled();
  await expect(task).not.toBeChecked();
  await expect(page.getByRole("alert")).toContainText(
    "Diese Aufgabe ist nicht mehr verfügbar.",
  );
  await page
    .locator(".report-task-table tbody tr")
    .last()
    .locator("summary")
    .click();
  await page
    .getByRole("button", { name: "Quelle bei 00:02 abspielen" })
    .click();
  await expect(page.locator(".player-disclosure")).toHaveAttribute("open", "");
  await expect
    .poll(() =>
      page
        .locator("audio")
        .evaluate((el) => (el as HTMLAudioElement).currentTime),
    )
    .toBeGreaterThanOrEqual(2);
  expect(calls.find((c) => c.command === "media_path")?.args.file).toBe(
    "recording.wav",
  );
});
