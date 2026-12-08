import { useState, useEffect } from "react";
import { LoaderCircle, RefreshCw } from "lucide-react";
import { api, desktop } from "./api";
import { diagnostic } from "./diagnostics";
import { useCloudModels } from "./useCloudModels";
import capabilities from "../resources/model-capabilities.json";
import type { ModelSelection, Provider, Translate } from "./types";
const providerNames: Record<Provider, string> = {
  local: "Lokal",
  openai: "OpenAI",
  anthropic: "Anthropic",
  gemini: "Google Gemini",
};
export function ModelPicker({
  label,
  value,
  onChange,
  task,
  t,
  online,
  nativeVideo = false,
}: {
  online: boolean;
  nativeVideo?: boolean;
  label: string;
  value: ModelSelection;
  onChange: (v: ModelSelection) => void;
  task: string;
  t: Translate;
}) {
  const { models, error, loading, refresh } = useCloudModels(
    value.provider,
    online,
  );
  const [manualProvider, setManualProvider] = useState<Provider | null>(null);
  const [probing, setProbing] = useState(false);
  const [receipt, setReceipt] = useState<{ key: string; text: string } | null>(
    null,
  );
  const input = task.endsWith("transcription")
    ? "audio"
    : task === "vision"
      ? nativeVideo
        ? "video"
        : "image"
      : "text";
  const key = [value.provider, value.model, input].join("/");
  const features =
    capabilities.find(
      (m) => m.provider === value.provider && m.model === value.model,
    )?.features ??
    models.find((m) => m.id === value.model)?.inputs ??
    [];
  const featureNames: Record<string, string> = {
    audio: t("Transkription", "Transcription"),
    text: t("Text", "Text"),
    image: t("Bilder", "Images"),
    video: t("Videodateien", "Video files"),
    timestamps: t("Zeitmarken", "Timestamps"),
    speakerLabels: t("Sprecher pro Abschnitt", "Speakers per section"),
    audioStream: t("Live-Vorschau", "Streaming preview"),
  };
  const suggestions = models.filter((model) => model.inputs.includes(input));
  const first = suggestions[0]?.id;
  const manual = manualProvider === value.provider;
  useEffect(() => {
    if (online && !loading && !error && !manual && !value.model && first)
      onChange({ provider: value.provider, model: first });
  }, [
    online,
    loading,
    error,
    manual,
    value.provider,
    value.model,
    first,
    onChange,
  ]);
  const providers: Provider[] = nativeVideo
    ? ["gemini"]
    : task.endsWith("transcription")
      ? ["local", "openai", "gemini"]
      : ["local", "openai", "anthropic", "gemini"];
  const local = task.endsWith("transcription")
    ? ["whisper-small", "whisper-turbo"]
    : task === "vision"
      ? ["qwen-vision"]
      : ["qwen-text", "qwen-vision"];
  return (
    <div className="model-picker">
      <label>{label}</label>
      <div className="field-row">
        <select
          aria-label={`${label} ${t("Anbieter", "provider")}`}
          value={value.provider}
          onChange={(e) => {
            const provider = e.target.value as Provider;
            setManualProvider(null);
            setReceipt(null);
            onChange({ provider, model: provider === "local" ? local[0] : "" });
          }}
        >
          {providers.map((p) => (
            <option key={p} value={p}>
              {p === "local"
                ? t("Lokal auf diesem Gerät", "Local on this device")
                : providerNames[p]}
            </option>
          ))}
        </select>
        {value.provider === "local" ? (
          <select
            aria-label={`${label} ${t("Modell", "model")}`}
            value={value.model}
            onChange={(e) => onChange({ ...value, model: e.target.value })}
          >
            {local.map((m) => (
              <option key={m}>{m}</option>
            ))}
          </select>
        ) : (
          <>
            {suggestions.length > 0 && !manual ? (
              <select
                aria-label={`${label} ${t("Modell", "model")}`}
                value={value.model || first}
                onChange={(e) => {
                  if (e.target.value === "__custom") {
                    setManualProvider(value.provider);
                    onChange({ ...value, model: "" });
                  } else onChange({ ...value, model: e.target.value });
                }}
              >
                {suggestions.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.id}
                  </option>
                ))}
                {value.model &&
                  !suggestions.some((m) => m.id === value.model) && (
                    <option value={value.model}>
                      {value.model} ·{" "}
                      {t("Gespeicherte Auswahl", "Saved selection")}
                    </option>
                  )}
                <option value="__custom">
                  {t("Eigene Modell-ID eingeben …", "Enter a custom model ID…")}
                </option>
              </select>
            ) : (
              <input
                aria-label={`${label} ${t("Modell", "model")}`}
                value={value.model}
                placeholder={
                  loading
                    ? t("Modelle werden geladen …", "Loading models…")
                    : t("Modell-ID eingeben", "Enter model ID")
                }
                onChange={(e) => {
                  setManualProvider(value.provider);
                  onChange({ ...value, model: e.target.value });
                }}
              />
            )}
            {manual && suggestions.length > 0 && (
              <button
                type="button"
                className="text-button"
                onClick={() => setManualProvider(null)}
              >
                {t("Zur Liste", "Show list")}
              </button>
            )}
            <button
              type="button"
              className="icon-button"
              title={t("Modelle vom Anbieter laden", "Load provider models")}
              disabled={loading || !online}
              onClick={refresh}
            >
              {loading ? (
                <LoaderCircle size={16} className="spin" />
              ) : (
                <RefreshCw size={16} />
              )}
            </button>
          </>
        )}
      </div>
      {!!features.length && (
        <small>
          {features.map((feature) => featureNames[feature]).join(" · ")}
        </small>
      )}
      {online &&
        value.provider !== "local" &&
        value.model.trim() &&
        desktop && (
          <button
            type="button"
            className="text-button"
            disabled={probing}
            title={t(
              "Verwendet feste Testdaten und kann API-Kosten verursachen.",
              "Uses fixed sample data and may incur API charges.",
            )}
            onClick={async () => {
              setProbing(true);
              try {
                const result = await api<{
                  elapsedMs: number;
                  requests: number;
                }>("probe_model", { selection: value, task: input });
                setReceipt({
                  key,
                  text:
                    t("Test bestanden", "Test passed") +
                    " · " +
                    (result.elapsedMs / 1000).toFixed(1) +
                    " s",
                });
              } catch (e) {
                setReceipt({ key, text: String(e) });
              } finally {
                setProbing(false);
              }
            }}
          >
            {probing
              ? t("Test läuft …", "Testing …")
              : t(
                  "Mit Testdaten beim Anbieter prüfen",
                  "Test with sample data at provider",
                )}
          </button>
        )}
      {online &&
        desktop &&
        value.provider !== "local" &&
        !loading &&
        !error &&
        !suggestions.length && (
          <small role="status">
            {t(
              "Der Anbieter meldet keine passenden Modelle. Du kannst die Liste aktualisieren oder eine Modell-ID eingeben.",
              "The provider returned no compatible models. Refresh the list or enter a model ID.",
            )}
          </small>
        )}
      {receipt?.key === key && (
        <small role="status">{diagnostic(receipt.text, t)}</small>
      )}
      {error && (
        <small className="error-text" role="alert">
          {diagnostic(error, t)}
        </small>
      )}
    </div>
  );
}
