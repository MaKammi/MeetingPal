import { describe, expect, it } from "vitest";
import { diagnostic } from "./diagnostics";
import type { Translate } from "./types";

const de: Translate = (german) => german;
const en: Translate = (_, english) => english;

describe("stored and live diagnostics", () => {
  it("localizes recorded warnings without changing the underlying string", () => {
    const original = "Screen recording permission was not granted.";
    expect(diagnostic(original, de)).toContain(
      "Berechtigung zur Bildschirmaufnahme",
    );
    expect(diagnostic(original, en)).toBe(original);
  });
  it("retains HTTP status, dynamic model IDs and retry information", () => {
    expect(
      diagnostic(
        "Retryable: Provider returned HTTP 429. Check the key, model availability and quota.",
        de,
      ),
    ).toMatch(/HTTP 429.*wiederholt/);
    expect(
      diagnostic("No API key available for gemini. Add it in Settings.", de),
    ).toContain("Für gemini fehlt der API-Schlüssel");
  });
  it("preserves unknown operating system diagnostics", () => {
    expect(diagnostic("Audio Driver ABC: E160", de)).toBe(
      "Audio Driver ABC: E160",
    );
  });
  it("explains local analysis failures in existing and new meetings", () => {
    const stored = "error sending request for url (http://127.0.0.1:44072/v1/chat/completions)";
    expect(diagnostic(stored, de)).toBe("Die Anfrage an das lokale Modell wurde unterbrochen.");
    expect(diagnostic(stored, en)).toBe("The request to the local model was interrupted.");
    expect(diagnostic("The local model took too long to process this section.", de)).toContain("Zeitlimit");
  });
  it("explains Gemini output limits and preserves the provider's stop reason", () => {
    expect(diagnostic("Gemini reached its output limit before finishing its response.", de))
      .toContain("maximale Antwortlänge");
    expect(diagnostic("Gemini did not return a complete response (finish reason: SAFETY).", de))
      .toContain("Grund: SAFETY");
  });
  it("explains device loss in recordings made before the fix", () => {
    for (const [lane, translated] of [["Microphone", "Mikrofon"], ["Desktop audio", "Systemton"]]) {
      const warning = `${lane}: TerminalError { error: Context { source: DeviceLost, context: ErrorContext { operation: Start } } }`;
      expect(diagnostic(warning, de)).toContain(`${translated}: Die Verbindung zum Audiogerät`);
      expect(diagnostic(warning, en)).toBe(warning);
    }
  });
});
