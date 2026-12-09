# Entwicklung

## Struktur

| Pfad | Aufgabe |
|---|---|
| `src/` | React-Oberfläche, deutsch/englische Texte, Typen und IPC-Client |
| `src-tauri/src/capture*.rs` | Native Aufnahme, Segmentierung und Synchronisierung |
| `src-tauri/src/storage.rs` | Bibliothek, Suche, Wiederherstellung, Aufträge |
| `src-tauri/src/models.rs` | Modellkatalog und geprüfte Downloads |
| `src-tauri/src/providers.rs` | Cloud- und lokale KI-Adapter |
| `src-tauri/src/jobs.rs` | Fortsetzbare Verarbeitung |
| `src-tauri/src/media.rs` | Import, Medienkonvertierung, Wiedergabe, Bilder |
| `src-tauri/src/exports.rs` | Markdown, PDF, JSON, Untertitel |
| `resources/` | Gepinnte Kataloge, Schrift/Lizenz, Testaudio, Icon |
| `scripts/` | Runtime-Builds und explizite Aktualisierung des Katalogs |
| `third-party/` | Gepatchter scap-Quellcode samt Lizenz |

Die Browser-Vorschau zeigt absichtlich eine leere Bibliothek und kann keine Desktop-Operationen vortäuschen. Für Aufnahme-/Importtests `npm run desktop` verwenden.

## Laufzeiten

`npm run runtimes:build` erstellt `src-tauri/binaries`. Teilbuilds sind mit `node scripts/build-runtimes.mjs --only=whisper,llama` möglich. Downloads und Builds liegen im ignorierten `vendor/`-Verzeichnis. Runtimes werden aus `resources/runtimes.json` geladen; KI-Quellen sind auf Commit-IDs festgelegt. FFmpeg-Archive werden vor Entpacken mit SHA-256 geprüft.

Die Standardbuilds verwenden CPU-Verarbeitung auf Windows/Linux und Metal-Unterstützung auf macOS, sofern vom jeweiligen Upstream aktiviert. Kein CUDA-/Vulkan-Zwang. Lokale Echtzeitfähigkeit muss mit dem Leistungscheck und der tatsächlichen Hardware bewertet werden. Windows-CPU-Binaries benötigen AVX2; eine ältere CPU-Baseline ist ein separates Distributionsziel.

`npm run catalog:update` aktualisiert den Katalog ausdrücklich anhand der Hugging-Face-LFS-Metadaten. Änderungen an Revision, Dateigröße, Lizenz und SHA-256 vor Commit prüfen. Das installierte Programm lädt keine Modelle selbstständig.

## Protokollansichten

`ReportView.tsx` stellt die fünf eingebauten Protokolltypen jeweils als Ergebnisübersicht, Leseblatt, Entscheidungsakte, Aufgabenliste oder Gesprächskapitel dar. Ergebnisprotokolle sind der Standard für neue Auswertungen und ältere Ergebnisse ohne Vorlagentyp. Eigene Vorlagen behalten ihre Abschnitte und werden nach Abschnittstyp dargestellt.

Neue Auswertungen erhalten kurze Eintragstitel. Entscheidungen können zusätzlich einen Status sowie getrennte, jeweils belegte Begründungen, Bedingungen und Alternativen enthalten. Diese Daten werden bei der Zusammenführung bewahrt, auf gültige Quellen geprüft und mit exportiert. Ältere Auswertungen ohne diese optionalen Felder bleiben vollständig lesbar; die Oberfläche deutet bestehende Fließtexte nicht nachträglich als strukturierte Beschlüsse um.

Aufgabenhäkchen werden im Meeting unter `completedReportTasks` getrennt vom KI-Ergebnis gespeichert. Ihre Referenz besteht aus Auswertung, Erstellungszeit, Abschnitt und Eintragsindex. Der IPC-Befehl `set_report_task_done` validiert die Referenz und speichert atomar. Ein Wechsel der Auswertung übernimmt keine Häkchen aus anderen Durchläufen.

## Anbieter

Die Modell-ID wird vom Nutzer ausgewählt oder aus dem authentifizierten Modellkatalog des Anbieters übernommen. Es gibt keinen unsichtbaren Anbieterwechsel. Geheimnisse werden nur im Rust-Prozess verarbeitet; die Oberfläche erhält ausschließlich den Status „vorhanden“ und speichert keine Schlüssel in Einstellungen.

Provider-Antworten sind Daten. Keine Tools, Funktionsaufrufe, Shell-Kommandos oder externen Aktionen aus Meeting-Inhalten. Systemanweisungen verlangen quellenbasierte JSON-Ausgaben; alle Belege müssen im Meeting existieren. Lokale Ausgaben werden zusätzlich mit JSON-Grammatiken und einer Liste zulässiger Quellen-IDs eingeschränkt. Antworten ohne Beleg werden als nicht beantwortbar angezeigt. Fehlende Ergebnisabschnitte gelten als Fehler statt als erfolgreiches leeres Protokoll. Die App kann die inhaltliche Richtigkeit einer gültigen Quellenreferenz nicht automatisch garantieren.

Ein neuer Adapter muss Aufgaben-/Eingabefähigkeiten melden, Offline- und Budgetprüfung verwenden, Timeouts behandeln und Ergebnisse in die internen Schemas abbilden. Modellfähigkeiten unterscheiden sich innerhalb eines Anbieters; unbekannte Modellkombinationen dürfen nicht als bereits getestet dargestellt werden.

Bei Gemini teilen sich internes Nachdenken und die eigentliche Antwort das Ausgabelimit. Für die Transkription und strukturierte Auswertung verwendet MeetingPal deshalb bei Gemini 3/4 `thinkingLevel: LOW`, bei Gemini 2.5 ein begrenztes `thinkingBudget`; spezialisierte Transkriptionsmodelle behalten ihre eigene Konfiguration. Nur vollständig abgeschlossene Antworten werden übernommen. `MAX_TOKENS` führt bei der endgültigen Transkription und Auswertung zur Aufteilung des betroffenen Abschnitts. Gespeicherte Teilungen und Ergebnisse werden beim Fortsetzen wiederverwendet; jeder weitere Cloud-Aufruf zählt zum Anfragelimit. Andere Abbruchgründe werden angezeigt und lösen keine Aufteilung aus. Siehe [Gemini-Antwort- und Thinking-Konfiguration](https://aistudio.google.com/api-reference/generate-content).

## Betriebssysteme

Linux-Pakete siehe `.github/workflows/ci.yml`. Auf Wayland ist eine aktive Portal-/PipeWire-Sitzung notwendig; Headless-CI ersetzt keinen Aufnahmeversuch. Auf macOS sind Mikrofon- und Bildschirmfreigabe nötig. Nicht signierte Testbuilds sind nicht für reguläre öffentliche Verteilung vorgesehen.

Echte Provider-Tests sind opt-in und benötigen eigene Schlüssel. Schlüssel, Meeting-Inhalte, Exporte, Modelldateien und Debug-Logs gehören in die lokale Entwicklungsumgebung.

## Veröffentlichung

Vor Änderungen an Auswertungen `cargo run --manifest-path src-tauri/Cargo.toml --example check_analysis -- <installiertes-Modellverzeichnis>` ausführen. Der Test verwendet synthetische Gesprächsinhalte, echte lokale Inferenz, alle fünf eingebauten Protokolltypen und eine eigene Vorlage, Eintragstitel, Quellenprüfung, Versionswahl und alle Exportformate. Ein optionales zweites Argument mit einer Gemini-Modell-ID aktiviert ausdrücklich einen Cloud-Test für die eigene Vorlage mit denselben Testinhalten. Ein zusätzliches drittes Argument kann eine **Kopie** einer `meeting.json` übergeben: Dieser Modus sendet deren Transkript ausdrücklich an Gemini und prüft einen langen Durchlauf. Quelle und Aufnahme werden nicht verändert. Seine privaten, fortsetzbaren Testdaten liegen im ignorierten Verzeichnis `runtime-data/report-validation-<version>`; ein viertes Argument wählt eine separate Testbibliothek. Dieselbe Ausführung setzt einen fehlgeschlagenen Test fort. Testdaten und API-Schlüssel niemals einchecken.

1. Version in npm, beiden Lockfiles, `src-tauri/Cargo.toml` und `src-tauri/tauri.conf.json` anheben. Änderungen für Nutzer unter `docs/releases/<Version>.md` beschreiben.
2. Den geprüften Commit auf `main` mit einem stabilen Tag wie `v0.1.1` markieren und den Tag pushen. Ein manueller Start der Paketpipeline erzeugt ausschließlich Testpakete.
3. Die Paketpipeline baut Windows NSIS, beide macOS-DMGs samt `.app.tar.gz`, Ubuntu Deb und AppImage. Der Releasejob prüft Commit und SHA-256 jeder Datei. Die GitHub-Umgebung `release-signing` erlaubt Versionstags und enthält `TAURI_SIGNING_PRIVATE_KEY` sowie `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Der öffentliche Schlüssel steht in der Tauri-Konfiguration. Der private Schlüssel gehört in die gesicherte Ablage des Projektinhabers. Bestehende Installationen vertrauen nur ihrem eingebauten Schlüssel.
4. Der Releasejob bindet die Versionsnummer an die Tauri-Signatur, verifiziert sie mit Minisign und vergleicht die hochgeladenen Dateien mit GitHubs SHA-256-Werten. Nach vollständigem Upload wird das Release mit `latest.json` öffentlich sichtbar. Fertig veröffentlichte Versionen erhalten bei Korrekturen eine neue Versionsnummer.

Der Updater bezieht seinen Feed unter `https://github.com/MaKammi/MeetingPal/releases/latest/download/latest.json`. Installationsformat und CPU-Architektur bestimmen das Paket. Ein Debian-Update kann vom Betriebssystem eine Bestätigung mit erhöhten Rechten anfordern.
