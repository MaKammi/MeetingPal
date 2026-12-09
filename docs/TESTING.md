# Tests und Abnahme

## Automatisiert

`npm run check`: TypeScript, Produktions-Bundle und Frontend-Datenschutz-/Format-Tests.

`npm run test:e2e`: Browser-Interaktion für leere Bibliothek, Modellverwaltung, Aufnahme-Dialog, Einwilligung, Cloud-/Offline-Umschaltung und Einstellungen. Die Browser-Vorschau ruft keine echten Aufnahmefunktionen auf. Dabei wird geprüft, dass die Seite keine externen Assets lädt.

`cargo test --manifest-path src-tauri/Cargo.toml --locked`: Offline-/Budgetgrenzen, Quellenprüfung, Ausschnittschutz, Originalaudio-Unverändertheit, dauerhafte/idempotente Aufträge, Wiederherstellung, Pfadgrenzen, PDF und mehrstündige Untertitelzeiten.

Die Gemini-Regressionsprüfungen decken Antwortlimits, gesperrte und fehlende Antworten, getrennte Text-/Thinking-Teile sowie die modellabhängigen Thinking-Parameter ab. Simulierte Abbrüche während der Audio- und Textauswertung prüfen die wiederholte Aufteilung, fortsetzbare Teilergebnisse, den Schutz manueller Transkriptkorrekturen und die Begrenzung auf die kleinsten vorhandenen Audioabschnitte. Sie benötigen keine Cloud-Schlüssel. Frontend-Tests prüfen die verständliche Anzeige gespeicherter Gerätefehler und des Gemini-Abbruchgrunds.

CI baut die Rust-Anwendung zusätzlich für Windows x64, macOS ARM64/x64 und Linux x64. Erfolgreiches Kompilieren beweist keine Mikrofon-, Portal-, Bluetooth- oder Echtzeiteigenschaften.

Die Protokollprüfungen in `tests/report-layouts.spec.ts` decken alle fünf Ansichten auf Deutsch und Englisch ab, einschließlich schmaler Fenster, Quellenwiedergabe, alter Texte ohne Zusatzfelder, Auswahl der Standardvorlage und gespeicherter Aufgabenhäkchen. Die Rust-Tests prüfen die dauerhafte Speicherung pro Auswertung sowie Belegprüfung, Zusammenführung und Export strukturierter Entscheidungsdetails. `tests/updates.spec.ts` prüft den globalen Update-Toast, „Später“, neue Versionsmeldungen, Downloadfortschritt und automatische Wiederholungen nach fehlgeschlagenen Prüfungen. Die vorhandene Einstellung für automatische Updateprüfungen und der Aufnahmeschutz bleiben wirksam.

## Nachweise für 0.2.2 vom 9. Dezember 2026

Vor der Veröffentlichung bestanden der Produktionsbuild, 14 Frontend-Tests, 26 Browser-Interaktionstests und 55 native Unit-Tests. Nach den letzten Korrekturen an Aufgabenhäkchen bestanden die sechs gezielten Browserprüfungen für Protokollansichten und Update-Toast erneut. Alle fünf Ansichten und der Toast wurden anhand gerenderter Screenshots geprüft.

Der lokale Integrationstest mit Qwen bestand mit allen fünf eingebauten Protokolltypen und einer eigenen Vorlage. Er prüfte sechs gespeicherte Auswertungen, kurze Eintragstitel, gültige Quellen, alle fünf Exportformate und den Erhalt manueller Transkriptkorrekturen. Es wurden keine Cloud-Anfragen ausgeführt. Die Versionsnummer des Testlaufs war vor der Release-Anhebung noch 0.2.1.

Die [GitHub-Codeprüfung](https://github.com/MaKammi/MeetingPal/actions/runs/48256035646) für den Release-Commit `e2fb282` bestand einschließlich aller 26 Browser-Interaktionstests. Im [Paketlauf](https://github.com/MaKammi/MeetingPal/actions/runs/48256036306) bestanden die nativen Tests und die Medienpipeline mit den gebündelten Codecs auf Windows x64, macOS Intel, macOS Apple Silicon und Linux x64. Alle vier Plattformpakete wurden erfolgreich gebaut; die Updatepakete wurden mit gebundener Versionsnummer signiert.

Das [öffentliche Release 0.2.2](https://github.com/MaKammi/MeetingPal/releases/tag/v0.2.2) enthält 15 Dateien. Alle 14 Einträge in `SHA256SUMS` stimmen mit den veröffentlichten Dateiprüfsummen überein; die heruntergeladenen Metadaten, Signaturdateien und alle sechs Updateziele wurden geprüft. Der echte Windows-Updater lud anonym 104.652.453 Byte herunter und bestätigte Signatur und Version 0.2.2. Die aktuelle Version meldete keinen Updatebedarf. Der Test führte keinen Installer aus.

Die [Abnahme der installierten Pakete](https://github.com/MaKammi/MeetingPal/actions/runs/48262583783) bestand in allen sechs Konfigurationen: Windows mit normalen und direkten Netzwerkeinstellungen, macOS Intel und Apple Silicon sowie Ubuntu DEB und AppImage. Alle sechs Berichte bestätigen Version 0.2.2 und null Cloud-Anfragen. Geprüft wurden Programmstart, Import, Wiedergabeaufbereitung, echte lokale Transkription und Protokollauswertung, PDF-Export sowie das Netzwerkverhalten im Offline-Betrieb.

Auch die [Orca-Abnahme](https://github.com/MaKammi/MeetingPal/actions/runs/48262583839) bestand: Bibliothek, Suche und Aufnahmedialog wurden im installierten Linux-Paket auf Deutsch und Englisch geprüft.

## Hardware-Abnahme – vor Produktfreigabe offen

Pro Gerät OS-Version, CPU/GPU, RAM, Audiogeräte, Abtastraten, Display-Skalierung, Modelle und Laufzeitstände protokollieren. Ausschließlich freigegebenes Testmaterial verwenden.

| Test | Erfolgskriterium |
|---|---|
| Zwei Stunden, Mic + Desktop, Video an/aus | Keine verlorenen abgeschlossenen Segmente; gemessene A/V- und Spurabweichung ≤100 ms |
| Aufnahmeprozess beenden, App neu starten | Abgeschlossene Segmente wieder da; höchstens letztes Fünfsekundensegment fehlt |
| Pause mehrfach, einschließlich kurz vor Segmentgrenze | Keine Pausen-Audiodaten im aktiven Verlauf; Video-/Audiozeit bleibt gemeinsam |
| Mikrofon-/Screen-Rechte verweigern | Sichtbare Erklärung, kein falscher Aufnahme-Erfolg |
| USB entfernen, Bluetooth wechseln, Standardgerät ändern | Fehler/Lücken sichtbar; sinnvolle Wiederherstellung ohne Audioverlust anderer Spur |
| Fenster schließen/vergrößern, Monitore/DPI wechseln | Nur gewählte Pixel; bei ungültigem Bereich Abbruch des Bildpfads, Audio läuft weiter |
| Disk voll / Standby / Bildschirm gesperrt | Erhaltene Segmente, klare Warnungen, kein stiller Erfolg |
| Live/Assistant mit langsamer CPU | Rückstand sichtbar; Aufnahme bleibt unabhängig |
| Netz aus, falscher Schlüssel, 429, Budget erschöpft | KI stoppt/wartet nachvollziehbar; Aufnahme ungestört; Wiederholung ohne doppelte Ergebnisse |
| Deutsch/Englisch, Überlappung, Stille, Fachbegriffe | Keine erfundenen Verantwortlichen/Termine; Belege passen; Qualität manuell dokumentiert |
| Präsentation, Frames und native Clips | Crop bleibt erhalten; Zeitmarken und Quellen stimmen |
| PDF/Markdown/JSON/SRT/VTT | Umlaute, lange Texte, Stundenzeiten, Sprecher und Belege stimmen |
| Offline-Profil nach Modellinstallation | Firewall/Packet-Capture: keine externen Verbindungen aus App und Unterprozessen; Loopback zulässig |
| Installer/Deinstallation auf sauberem Gerät | App und gebündelte Laufzeiten starten; persönliche Bibliothek bleibt kontrollierbar |

Zielgeräte: Windows 11 x64; macOS 14.2+ Intel und Apple Silicon; Ubuntu 24.04 GNOME unter Wayland **und** X11. CI-Mac-Runners verwenden ein neueres macOS und ersetzen insbesondere den 14.2-Test nicht.

## Freigabe

- Signierungszertifikate/Notarisierung sicher in CI-Secrets konfigurieren; diese werden nicht im Repository abgelegt.
- FFmpeg-/Codec-Konfiguration sowie sämtliche Lizenz- und korrespondierenden Quellmaterialien prüfen.
- Modelldateien bleiben getrennte, ausdrückliche Downloads; Lizenzdarstellung prüfen.
- Abnahmematrix mit Messwerten ausfüllen; keine ungeprüften Zielwerte als Garantien veröffentlichen.
- Der Paketlauf prüft die Medienpipeline mit den tatsächlich gebündelten Codecs im Release-Profil auf vier Zielen. Manuelle Testpakete bleiben zwei Tage als Actions-Artefakte verfügbar.
- Bei einem Versionstag prüft der Releasejob die Manifestdaten jeder Plattform, verifiziert die Updatepakete mit dem öffentlichen Schlüssel und überprüft die SHA-256-Werte im GitHub-Entwurf. Nutzer erreichen die Installer und den Updatefeed über das öffentliche Release.
- Nach der Veröffentlichung prüft `cargo test --manifest-path src-tauri/Cargo.toml --test published_update -- --ignored --nocapture` den anonymen öffentlichen Feed mit dem echten Tauri-Updater. Eine simulierte ältere Version lädt das signierte Plattformpaket herunter, die aktuelle Version meldet keinen Updatebedarf. Der Test führt keinen Installer aus.

## Nachweise für 0.1.2 vom 24. November 2026

Die Windows-Entwicklungsmaschine lief mit Windows 11 Pro (Build 26300) auf einem Intel Core i7-1265U. Der erzwungene Abbruch eines separaten Testprozesses ließ drei vollständige Fünfsekundensegmente einschließlich beider Originalspuren und Audiomix wiederherstellen. Der teilweise geschriebene vierte Abschnitt gelangte nicht ins Manifest. Die drei Commit-Zeiten im Debug-Lauf betrugen 52,5, 61,6 und 53,6 ms. Ein Stromausfall und die Capture-Hardware sind eigene Prüffälle.

Die Cloud-Abnahme verwendet dieselben Adapter wie die Modellauswahl. Für die folgenden Stichproben waren die Zugangsdaten in MeetingPal hinterlegt.

| Anbieter und Modell | Durchgeführter Aufruf | Ergebnis |
|---|---|---|
| OpenAI `gpt-4o-transcribe-diarize` | Öffentliches Testaudio, fortlaufende Sprechersegmente und Zeitmarken | Bestanden |
| OpenAI `gpt-4o-mini-transcribe` | Dasselbe Audio mit Text-Deltas und abgeschlossenem Transkript | Bestanden |
| OpenAI `gpt-4.1-mini` und Anthropic `claude-haiku-4-5` | Strukturierte Auswertung eines synthetischen Transkripts mit Beleg-ID | Beide bestanden |
| Gemini `gemini-2.5-flash` | Synthetisches WebM hochladen, verarbeiten, beschreiben und löschen | Bestanden |

Die lokalen UI-Tests prüfen die Tastaturbedienung der verschachtelten Dialoge, die Fokusrückgabe, die deutsch- und englischsprachige Modellauswahl und die Bibliothekssuche. Die automatisierte WCAG-Prüfung (axe-core) findet in Bibliothek, Aufnahme-Dialog, Modellkatalog und Einstellungen keine Verstöße der geprüften Stufen A/AA. Manuelle Prüfungen mit Screenreadern und auf weiteren Plattformen bleiben Teil der Abnahme.

Der Befehl `cargo test --manifest-path src-tauri/Cargo.toml --test cloud_models -- --ignored --nocapture --test-threads=1` wiederholt die kostenpflichtigen API-Tests. Ein anderes Modell lässt sich direkt im Auswahldialog mit Testdaten prüfen.

### Synchronität auf Geräten messen

Für die Messung eine ruhige Testumgebung mit kontrolliertem Mikrofoneingang verwenden. Alle 60 Sekunden ein gemeinsames sichtbares und hörbares Referenzsignal abspielen, beispielsweise einen weißen Vollbildblitz auf Schwarz und einen gleichzeitigen 250-ms-Ton. Das Signal muss auf beiden Audiospuren erscheinen. Die Aufnahme vor dem ersten Signal starten, mindestens zwei Stunden laufen lassen und die Wiedergabe vorbereiten. Die Zeitauflösung der Auswertung beträgt 10 ms für Audio und rund 17 ms für Video. Das Skript prüft Dauer, durchgängige Segmente, Markeranzahl und die maximale paarweise Abweichung.

```sh
python scripts/measure-capture.py MEETINGORDNER --device "OS, Hardware, Skalierung, Eingabe und Ausgabe" --ffmpeg PFAD_ZU_FFMPEG
```

Für die Audio-Abnahme dient zusätzlich `--audio-only`. `python scripts/test-measure-capture.py` kontrolliert die Messung mit synchronen, absichtlich verspäteten und fehlenden Signalen. Der Rust-Test für zwei simulierte Stunden verwendet unabhängige Geräteuhren mit ±200 ppm und 0–3 ms Zustellschwankung. Im Windows-Test lag die berechnete obere Grenze der Spurabweichung bei 38,00 ms.

### Veröffentlichte Pakete prüfen

Der GitHub-Workflow **Installed release acceptance** lädt die Installer des angegebenen Tags, vergleicht SHA-256, prüft mitgelieferte Lizenz- und Quelldateien und startet die installierte Anwendung in einer temporären Bibliothek. Die vorab verifizierten Whisper- und Qwen-Modelle bleiben beim Netzwerktest lokal. Der Test umfasst den WebView-Start, Import des öffentlichen Benchmark-Audios, Wiedergabeaufbereitung, echte lokale Inferenz und PDF-Export. Für jedes Ziel entsteht ein JSON-Bericht mit Laufzeiten. Unter Linux beobachtet `strace` auch die Kindprozesse, unter Windows die Filtering Platform zusammen mit der Prozessüberwachung. macOS beobachtet die IP-Pakete der Anwendung, der lokalen Laufzeiten und der WebKit-Prozesse mit PKTAP und prüft den Loopback-Verkehr der lokalen Inferenz als Positivkontrolle. Auf einem eigenen Rechner führt `--check-offline NEUE_BERICHTSDATEI [MODELLORDNER]` denselben Produktdurchlauf aus. Ohne Modellordner entfallen die Inferenzmessungen.

## Zusätzliche Prüfungen für 0.1.3

Die automatisierte Prüfung mit axe-core erstreckt sich auch auf Quellenauswahl, Vorschau, Zuschnitt und die fünf Detailansichten eines bereits verarbeiteten Meetings. Für die Detailansichten prüft Playwright Deutsch und Englisch mit Beispieldaten, einschließlich leerer Ergebnislisten und eines abgeschlossenen Auftrags. Testfälle prüfen die Übersetzung gespeicherter Warnungen sowie den Erhalt von Modell-IDs, HTTP-Fehlercodes und externen Systemmeldungen. Der lokale Whisper-/Qwen-Integrationstest mit dem öffentlichen Audio einschließlich manueller Korrektur und anschließender Meeting-Frage bestand erneut.

Am 24. November 2026 lieferten die Anbieterlisten 65 Gemini-, 99 OpenAI- und 14 Anthropic-Einträge. Nach Auswahl für den jeweiligen Aufgabentyp bestanden `gemini-4-argon` (Videoclip), `gpt-6.2-sol` und `claude-fable-5-2` (belegte Zusammenfassung) sowie `gpt-transcribe` (öffentliches Audio mit Streaming) den echten API-Test. Beim nächsten Abruf entscheidet der dann aktuelle Anbieterkatalog über die Vorschläge. Playwright prüft zusätzlich den Wechsel aus dem lokalen Meeting zu Gemini, Abbrechen, gespeicherte Modell-IDs, aktualisierte Modelllisten und verspätete Antworten anderer Anbieter.

Ein synthetisches Video von 123 Sekunden durchlief die echte Gemini-Videopipeline einschließlich Upload, Verarbeitung und Löschung. Die drei übermittelten Clips waren 37.538.907, 38.076.853 und 1.903.975 Byte groß. Für diesen Test fielen 18 Anbieteranfragen an.

Die installierte Version 0.1.3 bestätigt den Start erst nach dem ersten erfolgreichen WebView-Aufruf. Der Paketbericht weist Start, Import, Wiedergabeaufbereitung, Transkription, Inhaltsanalyse und PDF-Export einzeln in Millisekunden aus. Nach der Veröffentlichung startet ein separater Workflow diese Prüfung mit beiden macOS-Architekturen, Windows, dem Ubuntu-Deb-Paket und dem entpackten AppImage. Windows läuft auf zwei separaten VMs mit Standardkonfiguration und deaktivierter automatischer Proxyerkennung. Der Standardtest meldet jeden externen Kontakt der Anwendung oder ihrer Kindprozesse einschließlich DNS als Fehler. Ein Bericht mit den bereits abgeschlossenen Messungen bleibt auch bei einem Netzwerkbefund erhalten. Windows kann den Namen `wpad` mit der systemweiten Proxyerkennung auflösen. Die Vergleichsmessung verändert ausschließlich die Netzwerkkonfiguration der dafür neu bereitgestellten VM. [Microsoft-Dokumentation zu WPAD](https://learn.microsoft.com/en-us/troubleshoot/windows-server/networking/disable-http-proxy-auth-features#how-to-disable-wpad)

Der Workflow **Spoken interface acceptance** installiert das veröffentlichte Ubuntu-Deb-Paket und bedient MeetingPal in einer temporären X11-Sitzung mit Orca. Er prüft den AT-SPI-Fokus und die Reihenfolge der von Orca gesprochenen Beschriftungen für Startschaltfläche, Bibliothekssuche per Strg+K, Aufnahmedialog und Fokusrückgabe per Escape. Jede Aktion läuft mit deutscher und englischer Oberfläche. [Erster Durchlauf mit dem öffentlichen Paket 0.1.2](https://github.com/MaKammi/MeetingPal/actions/runs/45416296119)

### Installierte Pakete 0.1.3

Messungen mit elf Sekunden öffentlichem Testaudio auf separaten GitHub-VMs, alle Zeiten in Millisekunden. Whisper-Small und Qwen waren vor dem Start lokal installiert. Die beiden Linux-Pakete, beide macOS-Architekturen und der Windows-Installer bestanden die Prüfung der jeweils 18 Distributionsdateien. Die Netzwerkbeobachtung umfasst die Anwendung und ihre Hilfsprozesse. [Paketabnahme](https://github.com/MaKammi/MeetingPal/actions/runs/45424590962)

| Paket | Start | Import | Wiedergabeaufbereitung | Transkription | Auswertung | PDF |
|---|---:|---:|---:|---:|---:|---:|
| Ubuntu AppImage | 1.457 | 151 | 71 | 8.088 | 26.494 | 34 |
| Ubuntu Deb | 1.668 | 236 | 83 | 7.158 | 25.370 | 43 |
| Windows x64, Standard | 8.551 | 113 | 15 | 6.660 | 23.838 | 42 |
| Windows x64, ohne WPAD | 8.563 | 118 | 17 | 6.558 | 24.260 | 41 |
| macOS Apple Silicon | 3.203 | 143 | 7 | 50.609 | 164.434 | 98 |
| macOS Intel | 2.032 | 95 | 22 | 149.181 | 122.689 | 129 |

Alle sechs Durchläufe mit den veröffentlichten Installern bestanden. Der Windows-Standardlauf wurde nach einem Zeitlimit beim Herunterladen des Testmodells wiederholt. Die Windows Filtering Platform beobachtete im erfolgreichen Standardlauf 16 Prozesse und 32 lokale Verbindungen. Auch die Vergleichsmessung mit denselben Installerbytes vor der Veröffentlichung bestand in beiden Proxyeinstellungen. [Windows-Vergleichsmessung](https://github.com/MaKammi/MeetingPal/actions/runs/45417825521)

Der öffentliche Feed lieferte sechs Plattformziele. Der echte Windows-Updater lud für eine simulierte ältere Installation 104.433.282 Byte herunter und verifizierte die Signatur von 0.1.3. Orca sprach im installierten Ubuntu-Paket die getesteten Beschriftungen und den Dialogwechsel in beiden Oberflächensprachen. [Orca-Abnahme](https://github.com/MaKammi/MeetingPal/actions/runs/45424590718)

## Prüfungen für 0.1.4

Mit dem öffentlichen englischen Benchmark-Audio und dem in MeetingPal eingerichteten Zugang hat `gemini-3.5-transcribe` die Aufnahme in 1,99 Sekunden mit Wortzeitmarken und Sprecherkennung transkribiert. `gemini-4-argon` war das erste kompatible Modell im aktuellen Gemini-Katalog und bestand denselben Transkriptionstest in 9,56 Sekunden. Beide Durchläufe benötigten jeweils einen Modellaufruf. Der Dialogtest prüft beide Transkriptfelder, Anbieterwechsel aus einem lokalen Profil, Aktualisieren nach leerer Liste, ältere widersprüchliche Profile sowie den Abstand zwischen Fähigkeiten und Testschaltfläche bei 900 und 1920 Pixeln Fensterbreite.

Ein zusätzlicher Test bediente das aus dem getaggten Build installierte Ubuntu-Paket über die echte WebKit-Oberfläche. Bei „Auswertung & Assistenz“ und „Transkription“ ließ sich Google Gemini jeweils direkt aus dem lokalen Meeting wählen. Auf der frischen VM ohne Zugangsschlüssel erschien der Hinweis zum fehlenden Gemini-Schlüssel. Die Aktualisierung war bedienbar, die Rückkehr zur lokalen Auswahl funktionierte in beiden Feldern. [Prüfung der installierten Modellauswahl](https://github.com/MaKammi/MeetingPal/actions/runs/45430716088)

### Installierte Pakete 0.1.4

Alle sechs Durchläufe mit den veröffentlichten Paketen bestanden. Auf jeder VM importierte MeetingPal elf Sekunden öffentliches Testaudio, erstellte mit lokalen Modellen ein Transkript und eine Auswertung und exportierte ein PDF. Die gemessenen Zeiten sind in Millisekunden angegeben. Jeder Durchlauf bestätigte alle 18 Distributionsdateien, null Cloud-Anfragen und keine Verbindungen zu externen IP-Adressen. [Berichte der Paketabnahme](https://github.com/MaKammi/MeetingPal/actions/runs/45433780389)

| Paket | Start | Import | Wiedergabeaufbereitung | Transkription | Auswertung | PDF |
|---|---:|---:|---:|---:|---:|---:|
| Windows x64, Standard | 7.889 | 107 | 15 | 6.657 | 23.727 | 41 |
| Windows x64, ohne WPAD | 6.752 | 89 | 11 | 6.076 | 18.444 | 37 |
| macOS Intel | 11.412 | 130 | 46 | 205.188 | 266.432 | 67 |
| macOS Apple Silicon | 5.024 | 1.299 | 30 | 34.380 | 226.763 | 59 |
| Ubuntu Deb | 1.805 | 171 | 61 | 8.752 | 27.634 | 39 |
| Ubuntu AppImage | 2.462 | 199 | 58 | 8.803 | 28.395 | 40 |

Der öffentliche Updatefeed enthielt sechs Plattformziele. Die SHA-256-Prüfsummen aller 15 veröffentlichten Dateien stimmten mit den Build-Ergebnissen überein. Der Windows-Updater lud für eine simulierte ältere Installation 104.438.336 Byte ohne GitHub-Anmeldung herunter und bestätigte die Signatur für 0.1.4. [Veröffentlichte Dateien](https://github.com/MaKammi/MeetingPal/releases/tag/v0.1.4)

Orca bestätigte im installierten Ubuntu-Paket Fokus, Beschriftungen und Dialogwechsel auf Deutsch und Englisch. [Orca-Abnahme](https://github.com/MaKammi/MeetingPal/actions/runs/45433780418)

## Prüfungen für 0.1.6 (8. Dezember 2026)

Der Release-Commit `565c19a` bestand lokal 38 Rust-Tests, 11 Frontend-Tests und 18 Browser-Tests. Die [GitHub-Prüfungen](https://github.com/MaKammi/MeetingPal/actions/runs/48046940762) bestanden ebenfalls. Der [Paketlauf](https://github.com/MaKammi/MeetingPal/actions/runs/48046941472) prüfte die nativen Tests und die Medienpipeline mit den gebündelten Codecs auf Windows x64, macOS Intel, macOS Apple Silicon und Linux x64; alle vier Builds und die Veröffentlichung waren erfolgreich.

Das [öffentliche Release 0.1.6](https://github.com/MaKammi/MeetingPal/releases/tag/v0.1.6) enthält 15 Dateien und einen Updatefeed für sechs Plattformziele. Alle 14 Einträge in `SHA256SUMS` stimmen mit den von GitHub veröffentlichten Dateiprüfsummen überein. Der echte Windows-Updater lud für eine simulierte ältere Installation 104.458.888 Byte ohne GitHub-Anmeldung herunter und bestätigte die Signatur für 0.1.6; für die aktuelle Version meldete er kein weiteres Update. Der Prüflauf führte den Installer nicht aus.

## Prüfungen für 0.2.0 (8. Dezember 2026)

Lokal bestanden 51 Rust-Tests, 11 Frontend-Tests und 22 Browser-Tests. Die neuen Browserfälle prüfen fehlgeschlagene Erstauswertungen, Modellwechsel für Text/Audio/Video, Fortsetzen und Abbrechen, Ergebniswahl und Export sowie eigene Vorlagen mit Eingabefeldern. Vorlagen lassen sich in deutscher und englischer Oberfläche erstellen und auf ein vorhandenes Meeting anwenden; die vorherige Auswertung bleibt sichtbar. Die automatisierten Barrierefreiheitsprüfungen der neuen Dialoge und Ansichten bestanden in beiden Sprachen. Die native Medienpipeline und die Messskript-Tests bestanden ebenfalls. Ein zusätzlicher Regressionstest bestätigt, dass Rückfragen zu älteren Quellen die aktuelle Modellwahl und Offline-Einstellung beibehalten, während Exporte das ursprüngliche Auswertungsmodell ausweisen.

Ein echter Modelltest mit synthetischem Gespräch erzeugte zunächst automatisch ein lokales Ergebnisprotokoll mit `qwen-text`, anschließend eine neue Auswertung mit `gemini-4-neon` und einer eigenen Vorlage. Beide Ergebnisse blieben auswählbar, manuelle Transkriptkorrekturen unverändert und alle fünf Exportformate gültig. Der lokale Durchlauf benötigte keine Cloud-Anfragen; der zweite Durchlauf benötigte zwei Anfragen und 2.214 Token. Die Testbibliothek wurde getrennt von der persönlichen Bibliothek angelegt.

Die Auswertung einer getrennten Kopie eines 65 Minuten und 35 Sekunden langen Meetings mit 730 Transkriptsegmenten wurde mit `gemini-4-neon` vollständig abgeschlossen. Der fertige Bericht enthielt vier Abschnitte mit insgesamt 42 Einträgen; alle Quellenkennungen waren gültig und das Transkript blieb unverändert. PDF, Markdown und JSON ließen sich exportieren. Wiederholte HTTP-503-Antworten während der Abnahme bestätigten das Fortsetzen ohne erneute Anfragen für die bereits gespeicherten Abschnitte. Der finale Test verwendete 15 gespeicherte Teilauswertungen und genau eine erfolgreiche abschließende Anfrage. Die insgesamt 37 Anfragen des Testdurchlaufs enthalten auch unterbrochene Versuche und Versuche mit den früheren Verarbeitungseinstellungen; sie sind kein Richtwert für einen neuen Durchlauf.

Die Veröffentlichung 0.2.0 und ihr Windows-Updater waren erfolgreich; alle 14 Prüfsummen und sechs Updateziele wurden geprüft. Die nachgeschaltete Paketabnahme fand jedoch unter Linux und macOS einen leeren Standardbericht für das kurze öffentliche Sprachbeispiel. Beide Windows-Durchläufe und die Orca-Prüfung bestanden. Dieser echte Modellfall ist Anlass der Korrektur 0.2.1; die fehlgeschlagenen Prüfungen wurden nicht abgeschwächt.

## Prüfungen für 0.2.1 (8. Dezember 2026)

Lokal bestanden 53 Rust-Tests, 11 Frontend-Tests und 22 Browser-Tests. Die neuen Regressionstests prüfen, dass Kurz-, Ergebnis- und Verlaufsprotokolle Inhalte enthalten müssen, während reine Aufgaben-/Entscheidungslisten und eigene Vorlagen leer bleiben dürfen. Die lokale JSON-Grammatik erzwingt die erforderliche Zusammenfassung; dieselbe Prüfung gilt für Cloud-Antworten und gespeicherte Teilergebnisse. Leere ältere Cache-Ergebnisse werden neu erzeugt.

Der opt-in Test mit echten lokalen Modellen wurde um die automatische Auswertung des öffentlichen Sprachbeispiels mit der neuen Protokollpipeline erweitert. Der vollständige Durchlauf mit Whisper und Qwen bestand in 97,37 Sekunden: Transkription, bestehende Analyse, neuer automatischer Bericht, Meeting-Frage und Erhalt manueller Korrekturen. Er benötigte keine Cloud-Anfragen.

Die [GitHub-Codeprüfung](https://github.com/MaKammi/MeetingPal/actions/runs/48102872451) für den Release-Commit `61fc76b` bestand ebenfalls. Ein erster Lauf wurde wegen anhaltender Download-Zeitüberschreitungen des Ubuntu-Paketservers während der Einrichtung abgebrochen; der zweite Lauf bestand vollständig.

Im [Paketlauf](https://github.com/MaKammi/MeetingPal/actions/runs/48102873303) bestanden die nativen Tests und die Medienpipeline mit den gebündelten Codecs auf Windows x64, macOS Intel, macOS Apple Silicon und Linux x64. Alle vier Plattformpakete wurden erfolgreich gebaut. Wiederholungen betrafen fehlende GitHub-Runner-Kapazität für Apple Silicon und langsame Ubuntu-Paketdownloads; dabei wurden erfolgreiche Plattformbuilds beibehalten.

Das [öffentliche Release 0.2.1](https://github.com/MaKammi/MeetingPal/releases/tag/v0.2.1) enthält 15 Dateien. Alle 14 Einträge in `SHA256SUMS` stimmen mit den veröffentlichten Dateiprüfsummen überein; die heruntergeladenen Metadaten und alle sechs Updateziele wurden geprüft. Der echte Windows-Updater lud anonym 104.613.238 Byte herunter und bestätigte Signatur und Version 0.2.1. Die aktuelle Version meldete keinen Updatebedarf. Der Test führte keinen Installer aus.

Die [Abnahme der installierten Pakete](https://github.com/MaKammi/MeetingPal/actions/runs/48118146741) bestand in allen sechs Konfigurationen: Windows mit normalen und direkten Netzwerkeinstellungen, macOS Intel und Apple Silicon sowie Ubuntu DEB und AppImage. Alle sechs Berichte bestätigen Version 0.2.1, einen abgeschlossenen Auswertungsdurchlauf und null Cloud-Anfragen. Geprüft wurden Programmstart, Import, Wiedergabeaufbereitung, echte lokale Transkription und Protokollauswertung, PDF-Export sowie das Netzwerkverhalten im Offline-Betrieb. Der AppImage-Job wurde nach langsamen Ubuntu-Paketdownloads auf einem neuen Runner wiederholt; der Anwendungstest blieb unverändert. Damit besteht der zuvor unter Linux und macOS fehlgeschlagene Fall mit demselben öffentlichen Sprachbeispiel.

Auch die [Orca-Abnahme](https://github.com/MaKammi/MeetingPal/actions/runs/48118146878) bestand: Bibliothek, Suche und Aufnahmedialog wurden im installierten Linux-Paket auf Deutsch und Englisch geprüft.

## Lokal nachgewiesen (18. November 2026)

- Windows: Frontend-Build, Unit-Tests und Browser-Interaktion erfolgreich.
- Windows: kompletter synthetischer Videoimport → Wiedergabe → Frame-Auswahl → PDF/Markdown/JSON/SRT/VTT erfolgreich.
- Windows: derselbe Encoder wie bei Bildschirmaufnahmen verarbeitet künstliche RGBA-Bilder inklusive Zuschnitt zu drei abspielbaren VP8-Segmenten. Ausgabegröße und undurchsichtiges YUV420P werden geprüft; damit ist der zuvor beobachtete Transparenz-/`auto_alt_ref`-Fehler abgedeckt.
- Windows: echte Whisper-Small-Transkription des öffentlichen Benchmark-Audios, abschließende Transkript-Nachbearbeitung, idempotente Wiederholung und Erhalt manueller Korrekturen erfolgreich. Lokale Qwen3-Auswertung mit schemaerzwungenen Quellen und Meeting-Frage erfolgreich; null Cloud-Anfragen.
- Windows: Desktop-App startet; alle vier gebündelten Laufzeiten werden als bereit erkannt.
- Öffentliches Release 0.1.1: Der Windows-Updater meldete die veröffentlichte Version als aktuell und lud für eine simulierte ältere Installation den vollständigen NSIS-Installer ohne GitHub-Anmeldung. Die Prüfung von Signatur und gebundener Versionsnummer bestand. Der Test führte den Installer nicht aus. Die Anwendung aus dem veröffentlichten Installer enthält das Common-Controls-v6-Manifest, das auch der Windows-Prüfprozess benötigt.
- Windows: Der lokale KI-Integrationstest besteht auch mit absichtlich unerreichbaren `HTTP_PROXY`-/`HTTPS_PROXY`-/`ALL_PROXY`-Zielen und leerem `NO_PROXY`, sobald die Modelle installiert sind. Loopback-Inferenz verwendet einen separaten Client ohne Proxy. Dies ergänzt die noch offene vollständige Netzwerk-/Firewall-Abnahme.
- PDF-Testexport mit Poppler gerendert und visuell geprüft; Umlaute auch nach Textextraktion korrekt, Überschriften, Quellen und Seitennummern lesbar. Die reproduzierbare Vorlage entsteht mit `cargo run --manifest-path src-tauri/Cargo.toml --example export_fixture` unter `test-results/exports`.

Die opt-in Integrationstests stehen unter `src-tauri/tests`. `cargo test --manifest-path src-tauri/Cargo.toml --test pipeline -- --ignored` benötigt die gebündelten Codecs. `--test local_ai -- --ignored` lädt ausdrücklich etwa 3 GB öffentliche Modelle nach `runtime-data/test-models` und prüft die echte lokale KI. Diese Tests zeichnen weder Mikrofon noch Bildschirm auf.
