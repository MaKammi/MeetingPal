import { expect, test, type Page } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";
import {
  defaultConfig,
  type Meeting,
  type ReportTemplate,
  type RunOptions,
} from "../src/types";
import bundled from "../resources/report-templates.json" with { type: "json" };

async function fixture(page: Page, locale = "de", completed = false) {
  const templates = structuredClone(bundled) as ReportTemplate[];
  const calls: { command: string; args: any }[] = [];
  const config = {
    ...defaultConfig(),
    title: "Security review",
    consent: true,
  };
  const transcript = [
    {
      id: "speech-1",
      startMs: 10000,
      endMs: 15000,
      text: "Alex prepares the review.",
      speaker: "Alex",
      provisional: false,
      edited: true,
    },
  ];
  const m: Meeting = {
    id: "meeting-1",
    createdAt: "2026-12-08T10:00:00Z",
    updatedAt: "2026-12-08T10:00:00Z",
    config,
    status: completed ? "complete" : "needs_attention",
    durationMs: 3935000,
    tags: [],
    notes: "",
    markers: [],
    media: [
      {
        id: "audio-1",
        startMs: 0,
        endMs: 15000,
        mixed: "audio.wav",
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
    videoFiles: ["video.webm"],
    playbackFile: null,
    runs: [],
  };
  const options: RunOptions = {
    templateId: "brief",
    language: "en",
    detail: "brief",
    analysis: config.analysis,
    transcription: null,
    videoMode: "reuse",
    vision: config.vision,
    maxRequests: 2000,
    inputs: {},
  };
  if (completed) {
    m.analysis = {
      summary: [],
      topics: [],
      decisions: [],
      tasks: [],
      questions: [],
      provisional: false,
      generatedAt: m.createdAt,
      sections: [
        {
          id: "summary",
          title: "Overview",
          kind: "paragraphs",
          items: [{ text: "A completed result.", sources: ["speech-1"] }],
        },
        {
          id: "next",
          title: "Next steps",
          kind: "tasks",
          items: [
            {
              text: "Prepare review",
              sources: ["speech-1"],
              owner: "Alex",
              dueDate: "Friday",
            },
          ],
        },
      ],
    };
    m.runs = [
      {
        id: "run-1",
        createdAt: m.createdAt,
        completedAt: m.createdAt,
        state: "complete",
        stage: "complete",
        completed: 1,
        total: 1,
        error: null,
        options,
        template: templates[0],
        transcript: structuredClone(transcript),
        visuals: [],
        result: m.analysis,
        cloudRequests: 2,
        tokens: 500,
      },
    ];
    m.selectedRunId = "run-1";
  }
  await page.exposeFunction(
    "analysisFixture",
    async (command: string, args: any = {}) => {
      calls.push({ command, args });
      const summary = {
        id: m.id,
        title: config.title,
        createdAt: m.createdAt,
        durationMs: m.durationMs,
        status: m.status,
        tags: [],
        mode: config.mode,
        offline: config.offline,
      };
      if (command === "bootstrap")
        return {
          settings: { locale, defaultConfig: config, updateChecks: "manual" },
          meetings: [summary],
          models: [
            "qwen-text",
            "qwen-vision",
            "whisper-small",
            "whisper-turbo",
          ].map((id) => ({ id, installed: true, name: id, files: [] })),
          runtimes: {},
          keys: { gemini: true, openai: true },
          dataDirectory: "test",
          activeMeeting: null,
        };
      if (command === "get_meeting") return m;
      if (command === "list_meetings") return [summary];
      if (command === "get_jobs") return [];
      if (command === "list_templates") return templates;
      if (command === "provider_model_catalog")
        return [
          { id: "test-model", inputs: ["text", "audio", "image", "video"] },
        ];
      if (command === "start_analysis") {
        m.runs!.push({
          id: "run-2",
          createdAt: m.createdAt,
          completedAt: null,
          state: "failed",
          stage: "analysis",
          completed: 1,
          total: 4,
          error:
            "Analysis request budget reached. Increase the budget and resume this analysis.",
          options: args.options,
          template: templates.find((v) => v.id === args.options.templateId)!,
          transcript: m.transcript,
          visuals: [],
          result: null,
          cloudRequests: 1,
          tokens: 250,
        });
        m.status = "needs_attention";
        return m;
      }
      if (command === "resume_analysis") {
        const r = m.runs!.at(-1)!;
        r.state = "running";
        r.options.maxRequests = args.maxRequests;
        r.error = null;
        m.status = "processing";
        m.processingRunId = r.id;
        return m;
      }
      if (command === "cancel_analysis") {
        m.runs!.at(-1)!.state = "cancelled";
        m.status = "complete";
        m.processingRunId = null;
        return m;
      }
      if (command === "select_analysis") {
        m.selectedRunId = args.runId;
        m.analysis = m.runs!.find((r) => r.id === args.runId)!.result;
        return m;
      }
      if (command === "save_template") {
        const v = {
          ...args.template,
          id: args.template.id || "custom-1",
          version: args.template.version + 1,
        };
        const i = templates.findIndex((t) => t.id === v.id);
        if (i >= 0) templates[i] = v;
        else templates.push(v);
        return v;
      }
      if (command === "delete_template") {
        templates.splice(
          templates.findIndex((t) => t.id === args.id),
          1,
        );
        return null;
      }
      if (command === "plugin:dialog|save") return "C:/exports/report.md";
      return 0;
    },
  );
  await page.addInitScript(() =>
    Object.assign(window, {
      isTauri: true,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: (cmd: string, args = {}) =>
          (window as any).analysisFixture(cmd, args),
      },
    }),
  );
  await page.goto("/");
  return { calls, m, templates };
}

test("failed first analysis can change models, retranscribe, select a template and resume independently", async ({
  page,
}) => {
  const { calls } = await fixture(page);
  await page.getByRole("button", { name: /Security review/ }).click();
  await page
    .getByRole("button", { name: "Auswertung erstellen", exact: true })
    .click();
  const dialog = page.getByRole("dialog", { name: "Auswertung erstellen" });
  await dialog
    .getByRole("combobox", { name: "Vorlage", exact: true })
    .selectOption("actions");
  await dialog.getByLabel("Auswertung Anbieter").selectOption("gemini");
  await expect(
    dialog.getByLabel("Auswertung Modell", { exact: true }),
  ).toHaveValue("test-model");
  await dialog.getByLabel("Audio erneut transkribieren").check();
  await dialog
    .getByLabel("Neue Transkription Modell", { exact: true })
    .selectOption("whisper-turbo");
  await dialog.getByLabel("Video und Bilder").selectOption("native");
  await expect(
    dialog.getByLabel("Videoauswertung Modell", { exact: true }),
  ).toHaveValue("test-model");
  await dialog.getByLabel("Ausgabesprache").selectOption("en");
  await expect(dialog).toContainText("Videoclips mit Ton");
  expect(calls.filter((c) => c.command === "start_analysis")).toHaveLength(0);
  await dialog.getByRole("button", { name: "Neue Auswertung starten" }).click();
  const opts = calls.find((c) => c.command === "start_analysis")!.args.options;
  expect(opts).toMatchObject({
    templateId: "actions",
    language: "en",
    transcription: { provider: "local", model: "whisper-turbo" },
    analysis: { provider: "gemini", model: "test-model" },
    videoMode: "native",
  });
  await page.getByLabel("Anfragelimit dieses Durchlaufs").fill("3000");
  await page.getByRole("button", { name: "Fortsetzen", exact: true }).click();
  expect(
    calls.find((c) => c.command === "resume_analysis")!.args,
  ).toMatchObject({ runId: "run-2", maxRequests: 3000 });
  await expect(
    page.getByRole("progressbar", { name: "Fortschritt der Auswertung" }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Auswertung erstellen", exact: true }),
  ).toBeDisabled();
  await page.getByRole("button", { name: "Auswertung abbrechen" }).click();
  await expect(
    page.getByRole("button", { name: "Auswertung erstellen", exact: true }),
  ).toBeEnabled();
});

for (const locale of ["de", "en"]) {
  test(`versioned report, configuration and template editor are accessible in ${locale}`, async ({
    page,
  }) => {
    const { calls } = await fixture(page, locale, true);
    const de = locale === "de";
    await page.getByRole("button", { name: /Security review/ }).click();
    await expect(
      page.locator(".report-task-meta").getByText("Alex", { exact: true }),
    ).toBeVisible();
    await expect(
      page.getByText("A completed result.", { exact: false }),
    ).toBeVisible();
    const audit = async () =>
      expect(
        (
          await new AxeBuilder({ page })
            .withTags(["wcag2a", "wcag2aa", "wcag21aa"])
            .analyze()
        ).violations,
      ).toEqual([]);
    await audit();
    if (de) await page.screenshot({path:"runtime-data/analysis-report-ui.png",fullPage:true});
    await page
      .getByLabel(de ? "Exportformat" : "Export format")
      .selectOption("md");
    await expect
      .poll(() => calls.filter((c) => c.command === "export_meeting").length)
      .toBe(1);
    expect(
      calls.find((c) => c.command === "export_meeting")!.args,
    ).toMatchObject({ runId: "run-1", includeSources: false });
    await page
      .getByRole("button", {
        name: de ? "Auswertung erstellen" : "Create analysis",
        exact: true,
      })
      .click();
    await audit();
    await page
      .getByRole("dialog")
      .getByRole("button", { name: de ? "Abbrechen" : "Cancel", exact: true })
      .click();
    await page
      .getByRole("navigation")
      .getByRole("button", { name: de ? "Vorlagen" : "Templates", exact: true })
      .click();
    await audit();
    await page
      .getByRole("button", {
        name: de ? "Eigene Vorlage" : "Custom template",
        exact: true,
      })
      .click();
    const dialog = page.getByRole("dialog");
    await dialog
      .getByLabel(de ? "Name" : "Name", { exact: true })
      .fill("My security skill");
    await dialog
      .getByLabel(de ? "Ziel und Arbeitsanweisungen" : "Goal and instructions")
      .fill("Record security risks, decisions and measures.");
    await dialog
      .getByLabel(de ? "Überschrift 1" : "Heading 1", { exact: true })
      .fill("Risks");
    await dialog
      .getByRole("button", {
        name: de ? "Abschnitt hinzufügen" : "Add section",
      })
      .click();
    await dialog
      .getByLabel(de ? "Überschrift 2" : "Heading 2", { exact: true })
      .fill("Measures");
    await dialog
      .getByLabel(de ? "Darstellung 2" : "Presentation 2")
      .selectOption("tasks");
    await dialog
      .getByRole("button", { name: de ? "Eingabe hinzufügen" : "Add input" })
      .click();
    await dialog.getByLabel(de ? "Bezeichnung 1" : "Label 1").fill("Project");
    await dialog.getByLabel(de ? "Vorgabe 1" : "Default 1").fill("Delta");
    await dialog
      .getByText(de ? "Aufbauvorschau" : "Structure preview", { exact: true })
      .click();
    await audit();
    await dialog
      .getByRole("button", { name: de ? "Vorlage speichern" : "Save template" })
      .click();
    const saved = calls.find((c) => c.command === "save_template")!.args
      .template;
    expect(saved.sections).toHaveLength(2);
    expect(saved.sections[1].kind).toBe("tasks");
    expect(saved.inputs[0].defaultValue).toBe("Delta");
    await expect(
      page.getByRole("heading", { name: "My security skill" }),
    ).toBeVisible();
    await page.setViewportSize({ width: 720, height: 900 });
    await expect(
      page.getByRole("heading", { name: "My security skill" }),
    ).toBeVisible();
    await page.getByRole("navigation").getByRole("button", {
      name: de ? /Meine Meetings/ : /My meetings/i,
    }).click();
    await page.getByRole("button", { name: /Security review/ }).click();
    await page.getByRole("button", {
      name: de ? "Auswertung erstellen" : "Create analysis", exact: true,
    }).click();
    await dialog.getByRole("combobox", {
      name: de ? "Vorlage" : "Template", exact: true,
    }).selectOption("custom-1");
    await expect(dialog.getByLabel("Project", { exact: true })).toHaveValue("Delta");
    await dialog.getByLabel("Project", { exact: true }).fill("Gamma");
    await dialog.getByRole("button", {
      name: de ? "Neue Auswertung starten" : "Start new analysis",
    }).click();
    expect(calls.find((c) => c.command === "start_analysis")!.args.options)
      .toMatchObject({ templateId: "custom-1", inputs: { [saved.inputs[0].key]: "Gamma" } });
    await expect(page.getByText("A completed result.", { exact: false })).toBeVisible();
  });
}

test("built-in templates can be duplicated while saved results keep their selected version", async ({
  page,
}) => {
  const { calls } = await fixture(page, "de", true);
  await page
    .getByRole("navigation")
    .getByRole("button", { name: "Vorlagen", exact: true })
    .click();
  const card = page.locator(".template-card").filter({
    has: page.getByRole("heading", { name: "Kurzprotokoll", exact: true }),
  });
  await card.getByRole("button", { name: "Ansehen", exact: true }).click();
  await expect(
    page.getByRole("dialog").getByLabel("Name", { exact: true }),
  ).toBeDisabled();
  await page
    .getByRole("dialog")
    .getByRole("button", { name: "Schließen", exact: true })
    .last()
    .click();
  await card.getByRole("button", { name: "Duplizieren", exact: true }).click();
  await page
    .getByRole("dialog")
    .getByLabel("Name", { exact: true })
    .fill("Custom brief");
  await page
    .getByRole("dialog")
    .getByRole("button", { name: "Vorlage speichern" })
    .click();
  expect(
    calls.find((c) => c.command === "save_template")!.args.template,
  ).toMatchObject({ id: "", builtin: false, version: 0 });
  const custom = page.locator(".template-card").filter({
    has: page.getByRole("heading", { name: "Custom brief", exact: true }),
  });
  await custom.getByRole("button", { name: "Löschen", exact: true }).click();
  await page
    .getByRole("dialog")
    .getByRole("button", { name: "Löschen", exact: true })
    .click();
  await expect(
    page.getByRole("heading", { name: "Custom brief", exact: true }),
  ).toHaveCount(0);
});
