import { Download, LoaderCircle } from "lucide-react";
import { updateError, type useUpdates } from "./useUpdates";
import type { Translate } from "./types";

export function UpdateToast({
  updates,
  recording,
  t,
}: {
  updates: ReturnType<typeof useUpdates>;
  recording: boolean;
  t: Translate;
}) {
  if (!updates.toastVisible || !updates.version) return null;
  const installing = updates.status === "installing";
  return (
    <section
      className="update-toast"
      aria-label={t("Programmupdate", "App update")}
    >
      <div className="update-toast-icon" aria-hidden="true">
        {installing ? (
          <LoaderCircle className="spin" size={22} />
        ) : (
          <Download size={22} />
        )}
      </div>
      <div className="update-toast-content">
        <h2>
          {installing
            ? t("Update wird installiert", "Installing update")
            : t("Ein Update ist verfügbar", "An update is available")}
        </h2>
        <p role="status">
          {installing
            ? updates.percent === null
              ? t("Download wird vorbereitet …", "Preparing download…")
              : t(
                  `${updates.percent} % heruntergeladen`,
                  `${updates.percent}% downloaded`,
                )
            : t(
                `MeetingPal ${updates.version} ist verfügbar.`,
                `MeetingPal ${updates.version} is available.`,
              )}
        </p>
        {installing && (
          <progress
            aria-label={t("Update herunterladen", "Downloading update")}
            max={100}
            value={updates.percent ?? undefined}
          />
        )}
        {!installing && (
          <p className="update-toast-hint">
            {recording
              ? t(
                  "Nach der Aufnahme kannst du das Update starten.",
                  "You can install the update after recording.",
                )
              : t(
                  "Die App wird nach der Installation neu gestartet.",
                  "The app will restart after installation.",
                )}
          </p>
        )}
        {updates.error && (
          <p className="update-toast-error" role="alert">
            {updateError(updates.error, t)}
          </p>
        )}
        <div className="update-toast-actions">
          <button
            type="button"
            className="primary"
            disabled={recording || installing || updates.status === "checking"}
            onClick={() => void updates.install()}
            aria-label={t(
              `Version ${updates.version} installieren und neu starten`,
              `Install ${updates.version} and restart`,
            )}
          >
            {installing
              ? t("Wird installiert …", "Installing…")
              : updates.error
                ? t("Erneut versuchen", "Try again")
                : t("Jetzt installieren", "Install now")}
          </button>
          {!installing && (
            <button
              type="button"
              className="text-button"
              onClick={updates.dismiss}
            >
              {t("Später", "Later")}
            </button>
          )}
        </div>
      </div>
    </section>
  );
}
