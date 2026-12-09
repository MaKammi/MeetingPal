import { expect, test } from "@playwright/test";
import { defaultConfig } from "../src/types";
import AxeBuilder from "@axe-core/playwright";

for (const offline of [true, false]) {
  test(`update checks respect the ${offline ? "offline" : "online"} profile and require an install click`, async ({
    page,
  }) => {
    const checks: boolean[] = [];
    let installs = 0;
    await page.exposeFunction(
      "updateTestInvoke",
      (cmd: string, args: { automatic?: boolean }) => {
        if (cmd === "bootstrap")
          return {
            settings: {
              locale: "de",
              updateChecks: "onlineOnly",
              retentionDays: null,
              defaultConfig: { ...defaultConfig(), offline },
            },
            activeMeeting: null,
            meetings: [],
            models: [],
            runtimes: {},
            keys: {},
            dataDirectory: "test",
          };
        if (cmd === "check_for_update") {
          checks.push(!!args.automatic);
          return "1.2.3";
        }
        if (cmd === "install_update") {
          installs++;
          throw new Error("UPDATE_RECORDING");
        }
        return 0;
      },
    );
    await page.addInitScript(() => {
      Object.assign(window, {
        isTauri: true,
        __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
        __TAURI_INTERNALS__: {
          transformCallback: () => 1,
          invoke: async (cmd: string, args = {}) => {
            try {
              return await (window as any).updateTestInvoke(cmd, args);
            } catch (error) {
              throw (error as Error).message;
            }
          },
        },
      });
    });
    await page.goto("/");
    await expect(
      page.getByRole("button", { name: "Neues Meeting starten" }),
    ).toBeVisible();
    if (offline) {
      // Observe beyond the two-second startup check, even when no IPC is sent.
      await expect(
        page.getByText("Hier beginnt dein nächstes gutes Meeting."),
      ).toBeVisible();
      await new Promise((resolve) => setTimeout(resolve, 2500));
      expect(checks).toEqual([]);
      await page
        .getByRole("button", { name: "Einstellungen", exact: true })
        .click();
      await page
        .getByRole("button", { name: "Jetzt nach Updates suchen" })
        .click();
    } else {
      await expect(
        page.getByText("MeetingPal 1.2.3 ist verfügbar."),
      ).toBeVisible();
      await expect(
        page.getByRole("button", { name: "Neues Meeting starten" }),
      ).toBeVisible();
    }
    const install = page.getByRole("button", {
      name: "Version 1.2.3 installieren und neu starten",
    });
    await expect(install).toBeVisible();
    expect(checks).toEqual([!offline]);
    expect(installs).toBe(0);
    await install.click();
    await expect(page.getByRole("alert")).toHaveText(
      "Beende zuerst die Aufnahme.",
    );
    expect(installs).toBe(1);
  });
}

test("the global update toast retries failed startup checks, remembers Later, and installs with progress", async ({
  page,
}) => {
  let checks = 0;
  let installs = 0;
  let version = "2.0.0";
  let finishInstall: (() => void) | undefined;
  await page.clock.install();
  await page.exposeFunction("toastInvoke", (command: string) => {
    if (command === "bootstrap")
      return {
        settings: {
          locale: "de",
          updateChecks: "always",
          defaultConfig: { ...defaultConfig(), offline: true },
        },
        activeMeeting: null,
        meetings: [],
        models: [],
        runtimes: {},
        keys: {},
        dataDirectory: "test",
      };
    if (command === "check_for_update") {
      checks++;
      if (checks === 1) throw new Error("UPDATE_TIMEOUT");
      return version;
    }
    if (command === "install_update") {
      installs++;
      return new Promise<void>((resolve) => {
        finishInstall = resolve;
      });
    }
    return 0;
  });
  await page.addInitScript(() => {
    const callbacks: Record<number, (event: any) => void> = {};
    let id = 0;
    let progressHandler = 0;
    Object.assign(window, {
      isTauri: true,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      updateProgress: (percent: number) =>
        callbacks[progressHandler]?.({ payload: percent }),
      __TAURI_INTERNALS__: {
        transformCallback: (callback: (event: any) => void) => {
          callbacks[++id] = callback;
          return id;
        },
        invoke: async (cmd: string, args: any = {}) => {
          if (cmd === "plugin:event|listen") {
            if (args.event === "update-progress")
              progressHandler = args.handler;
            return 1;
          }
          try {
            return await (window as any).toastInvoke(cmd, args);
          } catch (error) {
            throw (error as Error).message;
          }
        },
      },
    });
  });
  await page.goto("/");
  await expect(
    page.getByRole("button", { name: "Neues Meeting starten" }),
  ).toBeVisible();
  await page.clock.fastForward(2500);
  await expect.poll(() => checks).toBe(1);
  await expect(
    page.getByRole("region", { name: "Programmupdate" }),
  ).toHaveCount(0);
  await page.clock.fastForward(10 * 60 * 1000);
  const toast = page.getByRole("region", { name: "Programmupdate" });
  await expect(toast).toContainText("MeetingPal 2.0.0 ist verfügbar.");
  expect(installs).toBe(0);
  expect(
    (
      await new AxeBuilder({ page })
        .withTags(["wcag2a", "wcag2aa", "wcag21aa"])
        .analyze()
    ).violations,
  ).toEqual([]);
  await page.screenshot({ path: "runtime-data/update-toast.png" });
  await toast.getByRole("button", { name: "Später" }).click();
  await page.getByRole("button", { name: "KI-Modelle", exact: true }).click();
  await page.clock.fastForward(10 * 60 * 1000);
  await expect.poll(() => checks).toBe(3);
  await expect(toast).toHaveCount(0);
  version = "2.0.1";
  await page.clock.fastForward(10 * 60 * 1000);
  await expect(toast).toContainText("MeetingPal 2.0.1 ist verfügbar.");
  await toast
    .getByRole("button", { name: "Version 2.0.1 installieren und neu starten" })
    .click();
  await expect.poll(() => installs).toBe(1);
  await page.evaluate(() => (window as any).updateProgress(42));
  await expect(toast.getByRole("progressbar")).toHaveAttribute("value", "42");
  await expect(
    toast.getByRole("button", {
      name: "Version 2.0.1 installieren und neu starten",
    }),
  ).toBeDisabled();
  await expect(toast.getByRole("button", { name: "Später" })).toHaveCount(0);
  finishInstall?.();
});
