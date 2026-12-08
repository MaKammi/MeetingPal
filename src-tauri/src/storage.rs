use crate::domain::*;
use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use serde::{de::DeserializeOwned, Serialize};
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
    sync::Mutex,
};

pub struct Store {
    pub root: PathBuf,
    db: Mutex<Connection>,
    gate: Mutex<()>,
    // Held for the lifetime of the store; prevents a second app from resetting active jobs.
    _library_lock: fs::File,
}
pub fn atomic_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let tmp = path.with_extension("json.pending");
    let mut file = fs::File::create(&tmp)?;
    serde_json::to_writer_pretty(&mut file, value)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    // Older libraries may have a previous or pending file from the replacement sequence.
    // std::fs::rename replaces a regular file atomically on the supported local filesystems.
    let backup = path.with_extension("json.previous");
    if path.exists() {
        fs::copy(path, &backup)?;
    }
    drop(file);
    fs::rename(&tmp, path)?;
    #[cfg(unix)]
    if let Some(parent) = path.parent() {
        fs::File::open(parent)?.sync_all()?;
    }
    if backup.exists() {
        let _ = fs::remove_file(backup);
    }
    Ok(())
}
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let primary =
        fs::read(path).and_then(|b| serde_json::from_slice(&b).map_err(std::io::Error::other));
    match primary {
        Ok(value) => Ok(value),
        Err(error) => {
            for extension in ["json.pending", "json.previous"] {
                if let Ok(bytes) = fs::read(path.with_extension(extension)) {
                    if let Ok(value) = serde_json::from_slice(&bytes) {
                        return Ok(value);
                    }
                }
            }
            Err(error.into())
        }
    }
}
pub fn safe_child(root: &Path, relative: &str) -> Result<PathBuf> {
    let p = Path::new(relative);
    anyhow::ensure!(
        !relative.is_empty() && p.components().all(|c| matches!(c, Component::Normal(_))),
        "Invalid relative path"
    );
    let joined = root.join(p);
    if joined.exists() {
        anyhow::ensure!(
            joined.canonicalize()?.starts_with(root.canonicalize()?),
            "Path leaves the meeting folder"
        );
    }
    Ok(joined)
}
impl Store {
    pub fn open(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(root.join("meetings"))?;
        fs::create_dir_all(root.join("models"))?;
        let library_lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(root.join("library.lock"))?;
        fs2::FileExt::try_lock_exclusive(&library_lock)
            .context("This MeetingPal library is already open in another app instance.")?;
        let db = Connection::open(root.join("library.sqlite"))?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000;
            CREATE TABLE IF NOT EXISTS meetings(id TEXT PRIMARY KEY, summary TEXT NOT NULL, search TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS jobs(id TEXT PRIMARY KEY, meeting_id TEXT NOT NULL, kind TEXT NOT NULL, payload TEXT NOT NULL, state TEXT NOT NULL, attempts INTEGER NOT NULL DEFAULT 0, error TEXT, next_at INTEGER NOT NULL DEFAULT 0);
            CREATE INDEX IF NOT EXISTS jobs_pending ON jobs(state,next_at);
            CREATE INDEX IF NOT EXISTS jobs_meeting_state ON jobs(meeting_id,state);
            UPDATE jobs SET state='pending' WHERE state='running';")?;
        let store = Self {
            root,
            db: Mutex::new(db),
            gate: Mutex::new(()),
            _library_lock: library_lock,
        };
        store.rebuild_index()?;
        Ok(store)
    }
    pub fn folder(&self, id: &str) -> Result<PathBuf> {
        uuid::Uuid::parse_str(id).context("Invalid meeting identifier")?;
        safe_child(&self.root.join("meetings"), id)
    }
    pub fn load(&self, id: &str) -> Result<Meeting> {
        let mut meeting = read_json(&self.folder(id)?.join("meeting.json"))?;
        crate::analyses::migrate(&mut meeting);
        Ok(meeting)
    }
    pub fn save(&self, meeting: &Meeting) -> Result<()> {
        let _guard = self.gate.lock().unwrap();
        self.save_unlocked(meeting)
    }
    fn save_unlocked(&self, meeting: &Meeting) -> Result<()> {
        let folder = self.folder(&meeting.id)?;
        fs::create_dir_all(&folder)?;
        atomic_json(&folder.join("meeting.json"), meeting)?;
        self.index(meeting)
    }
    fn index(&self, meeting: &Meeting) -> Result<()> {
        let search = format!(
            "{} {} {} {}",
            meeting.config.title,
            meeting.tags.join(" "),
            meeting.notes,
            meeting
                .transcript
                .iter()
                .map(|t| t.text.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        );
        self.db.lock().unwrap().execute("INSERT INTO meetings(id,summary,search) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET summary=excluded.summary,search=excluded.search", params![meeting.id, serde_json::to_string(&MeetingSummary::from(meeting))?, search])?;
        Ok(())
    }
    pub fn update(
        &self,
        id: &str,
        action: impl FnOnce(&mut Meeting) -> Result<()>,
    ) -> Result<Meeting> {
        let _guard = self.gate.lock().unwrap();
        let mut meeting = self.load(id)?;
        action(&mut meeting)?;
        meeting.updated_at = chrono::Utc::now().to_rfc3339();
        self.save_unlocked(&meeting)?;
        Ok(meeting)
    }
    pub fn list(&self, query: &str) -> Result<Vec<MeetingSummary>> {
        let db = self.db.lock().unwrap();
        let mut stmt = db.prepare("SELECT summary FROM meetings WHERE instr(lower(search),lower(?1)) > 0 ORDER BY json_extract(summary,'$.createdAt') DESC")?;
        let rows = stmt.query_map([query], |row| row.get::<_, String>(0))?;
        rows.map(|r| Ok(serde_json::from_str(&r?)?)).collect()
    }
    pub fn rebuild_index(&self) -> Result<()> {
        for entry in fs::read_dir(self.root.join("meetings"))? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let path = entry.path().join("meeting.json");
            if let Ok(mut meeting) = read_json::<Meeting>(&path) {
                crate::analyses::migrate(&mut meeting);
                if matches!(meeting.status.as_str(), "recording" | "paused" | "starting") {
                    if let Ok(manifest) = read_json::<crate::capture::CaptureManifest>(
                        &entry.path().join("capture.json"),
                    ) {
                        meeting.media = manifest.segments;
                        meeting.duration_ms = manifest.duration_ms;
                        meeting.video_files = manifest.video_files;
                    }
                    meeting.status = "recovered".into();
                    meeting.warnings.push("Recording interrupted. Completed segments were recovered; the final unfinished segment may be missing.".into());
                    atomic_json(&path, &meeting)?;
                }
                self.index(&meeting)?;
                if let Some(run_id) = &meeting.processing_run_id {
                    if meeting.runs.iter().any(|r| {
                        r.id == *run_id
                            && matches!(r.state.as_str(), "queued" | "running" | "cancelled")
                    }) {
                        self.supersede_failed_jobs(&meeting.id)?;
                        self.ensure_report_job(&crate::analyses::job(&meeting.id, run_id))?;
                    }
                }
            }
        }
        Ok(())
    }
    pub fn enqueue(&self, job: &Job) -> Result<()> {
        self.db.lock().unwrap().execute("INSERT OR IGNORE INTO jobs(id,meeting_id,kind,payload,state) VALUES(?1,?2,?3,?4,CASE WHEN EXISTS(SELECT 1 FROM jobs WHERE meeting_id=?2 AND state IN ('failed','paused')) THEN 'paused' ELSE 'pending' END)", params![job.id, job.meeting_id, job.kind, job.payload])?;
        Ok(())
    }
    pub fn next_job(&self) -> Result<Option<Job>> {
        let db = self.db.lock().unwrap();
        // The process-wide library lock and this mutex keep selection and claim atomic.
        // Serialize each meeting so final ASR, cached sections and user edits never race a live job.
        let mut stmt = db.prepare("SELECT j.id,j.meeting_id,j.kind,j.payload,j.state,j.attempts,j.error FROM jobs j
            WHERE j.state='pending' AND j.next_at <= unixepoch()
              AND NOT EXISTS (SELECT 1 FROM jobs p WHERE p.meeting_id=j.meeting_id AND p.state='running')
              AND NOT EXISTS (SELECT 1 FROM jobs p WHERE p.meeting_id=j.meeting_id AND p.state='pending'
                AND p.kind <> 'finalize' AND (j.kind='finalize' OR p.rowid < j.rowid))
            ORDER BY CASE j.kind WHEN 'transcribe' THEN 0 WHEN 'live_analysis' THEN 1 ELSE 2 END, j.rowid LIMIT 1")?;
        let job = stmt.query_map([], job_row)?.next().transpose()?;
        if let Some(job) = &job {
            db.execute(
                "UPDATE jobs SET state='running',attempts=attempts+1 WHERE id=?1",
                [&job.id],
            )?;
        }
        Ok(job)
    }
    pub fn finish_job(&self, id: &str, error: Option<&str>, retry: bool) -> Result<()> {
        let state = if error.is_none() {
            "done"
        } else if retry {
            "pending"
        } else {
            "failed"
        };
        let db = self.db.lock().unwrap();
        db.execute(
            "UPDATE jobs SET state=?2,error=?3,next_at=unixepoch()+min(60,5*attempts) WHERE id=?1",
            params![id, state, error],
        )?;
        if state == "failed" {
            db.execute("UPDATE jobs SET state='paused' WHERE state='pending' AND meeting_id=(SELECT meeting_id FROM jobs WHERE id=?1)", [id])?;
        }
        Ok(())
    }
    pub fn jobs(&self, meeting_id: &str) -> Result<Vec<Job>> {
        let db = self.db.lock().unwrap();
        let mut stmt = db.prepare("SELECT id,meeting_id,kind,payload,state,attempts,error FROM jobs WHERE meeting_id=?1 ORDER BY rowid")?;
        let rows = stmt.query_map([meeting_id], job_row)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
    pub fn retry_jobs(&self, id: &str) -> Result<()> {
        self.db.lock().unwrap().execute("UPDATE jobs SET state='pending',attempts=0,error=NULL,next_at=0 WHERE meeting_id=?1 AND state IN ('failed','paused')", [id])?;
        Ok(())
    }
    pub fn supersede_failed_jobs(&self, id: &str) -> Result<()> {
        self.db.lock().unwrap().execute("UPDATE jobs SET state='cancelled' WHERE meeting_id=?1 AND state IN ('failed','paused')", [id])?;
        Ok(())
    }
    pub fn retry_report_job(&self, id: &str) -> Result<()> {
        self.db.lock().unwrap().execute("UPDATE jobs SET state='pending',attempts=0,error=NULL,next_at=0 WHERE id=?1 AND state='failed'", [id])?;
        Ok(())
    }
    pub fn ensure_report_job(&self, job: &Job) -> Result<()> {
        let db = self.db.lock().unwrap();
        db.execute("INSERT OR IGNORE INTO jobs(id,meeting_id,kind,payload,state) VALUES(?1,?2,'report',?3,'pending')",params![job.id,job.meeting_id,job.payload])?;
        db.execute("UPDATE jobs SET state='pending',error=NULL,next_at=0 WHERE id=?1 AND state IN ('failed','paused','cancelled')",[&job.id])?;
        Ok(())
    }
    pub fn has_active_jobs(&self) -> Result<bool> {
        Ok(self.db.lock().unwrap().query_row(
            "SELECT EXISTS(SELECT 1 FROM jobs WHERE state IN ('pending','running'))",
            [],
            |r| r.get(0),
        )?)
    }
    pub fn archive_analysis(&self, id: &str, analysis: &AnalysisResult) -> Result<()> {
        let folder = self.folder(id)?.join("results");
        fs::create_dir_all(&folder)?;
        atomic_json(
            &folder.join(format!("analysis-{}.json", uuid::Uuid::new_v4())),
            analysis,
        )
    }
    pub fn delete(&self, id: &str, media_only: bool) -> Result<()> {
        let folder = self.folder(id)?;
        if media_only {
            self.update(id, |m| {
                for entry in fs::read_dir(&folder)? {
                    let entry = entry?;
                    let p = entry.path();
                    if entry.file_type()?.is_file()
                        && matches!(
                            p.extension().and_then(|s| s.to_str()),
                            Some(
                                "wav"
                                    | "mp3"
                                    | "m4a"
                                    | "flac"
                                    | "ogg"
                                    | "opus"
                                    | "aac"
                                    | "webm"
                                    | "mp4"
                                    | "mkv"
                                    | "mov"
                                    | "jpg"
                                    | "png"
                            )
                        )
                    {
                        fs::remove_file(p)?;
                    }
                }
                m.media.clear();
                m.video_files.clear();
                m.playback_file = None;
                Ok(())
            })?;
        } else {
            if folder.exists() {
                fs::remove_dir_all(folder)?;
            }
            let db = self.db.lock().unwrap();
            db.execute("DELETE FROM meetings WHERE id=?1", [id])?;
            db.execute("DELETE FROM jobs WHERE meeting_id=?1", [id])?;
        }
        Ok(())
    }
    pub fn settings(&self) -> Settings {
        read_json(&self.root.join("settings.json")).unwrap_or_default()
    }
    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        let _guard = self.gate.lock().unwrap();
        atomic_json(&self.root.join("settings.json"), settings)
    }
}
fn job_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Job> {
    Ok(Job {
        id: row.get(0)?,
        meeting_id: row.get(1)?,
        kind: row.get(2)?,
        payload: row.get(3)?,
        state: row.get(4)?,
        attempts: row.get(5)?,
        error: row.get(6)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_one_store_can_own_a_library() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap();
        assert!(Store::open(dir.path().into()).is_err());
        drop(store);
        assert!(Store::open(dir.path().into()).is_ok());
    }
    #[test]
    fn media_deletion_removes_imports_but_preserves_notes() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap();
        let mut meeting = Meeting::new(MeetingConfig::default());
        meeting.notes = "Keep these notes".into();
        store.save(&meeting).unwrap();
        let folder = store.folder(&meeting.id).unwrap();
        let extensions = [
            "wav", "mp3", "m4a", "flac", "ogg", "opus", "aac", "webm", "mp4", "mkv", "mov", "jpg",
            "png",
        ];
        for extension in extensions {
            fs::write(folder.join(format!("original.{extension}")), b"media").unwrap();
        }
        store.delete(&meeting.id, true).unwrap();
        for extension in extensions {
            assert!(!folder.join(format!("original.{extension}")).exists());
        }
        assert_eq!(store.load(&meeting.id).unwrap().notes, meeting.notes);
    }
    #[test]
    fn paths_cannot_escape() {
        let d = tempfile::tempdir().unwrap();
        assert!(safe_child(d.path(), "../../key").is_err());
        assert!(safe_child(d.path(), "C:\\secrets").is_err() || !cfg!(windows));
    }
    #[test]
    fn queue_is_durable_and_idempotent() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(d.path().to_owned()).unwrap();
        let m = Meeting::new(MeetingConfig::default());
        store.save(&m).unwrap();
        let j = Job {
            id: "a".into(),
            meeting_id: m.id.clone(),
            kind: "transcribe".into(),
            payload: "0".into(),
            state: "pending".into(),
            attempts: 0,
            error: None,
        };
        store.enqueue(&j).unwrap();
        store.enqueue(&j).unwrap();
        assert_eq!(store.jobs(&m.id).unwrap().len(), 1);
        assert!(store.next_job().unwrap().is_some());
        assert!(store.next_job().unwrap().is_none());
        drop(store);
        let reopened = Store::open(d.path().to_owned()).unwrap();
        assert!(reopened.next_job().unwrap().is_some());
    }
    #[test]
    fn parallel_workers_prioritize_live_work_and_preserve_meeting_order() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap();
        for (id, meeting, kind) in [
            ("a", "first", "finalize"),
            ("b", "live", "transcribe"),
            ("c", "live", "finalize"),
            ("d", "live", "transcribe"),
        ] {
            store
                .enqueue(&Job {
                    id: id.into(),
                    meeting_id: meeting.into(),
                    kind: kind.into(),
                    payload: String::new(),
                    state: "pending".into(),
                    attempts: 0,
                    error: None,
                })
                .unwrap();
        }
        assert_eq!(store.next_job().unwrap().unwrap().id, "b");
        assert_eq!(store.next_job().unwrap().unwrap().id, "a");
        assert!(store.next_job().unwrap().is_none());
        store.finish_job("b", None, false).unwrap();
        assert_eq!(store.next_job().unwrap().unwrap().id, "d");
        store.finish_job("d", None, false).unwrap();
        assert_eq!(store.next_job().unwrap().unwrap().id, "c");
    }
    #[test]
    fn interrupted_recording_recovers_only_committed_segments() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap();
        let mut meeting = Meeting::new(MeetingConfig::default());
        meeting.status = "recording".into();
        store.save(&meeting).unwrap();
        let folder = store.folder(&meeting.id).unwrap();
        let segment = MediaSegment {
            id: "audio-000000".into(),
            start_ms: 0,
            end_ms: 5000,
            microphone: Some("mic.wav".into()),
            desktop: Some("desktop.wav".into()),
            mixed: "mix.wav".into(),
        };
        atomic_json(
            &folder.join("capture.json"),
            &crate::capture::CaptureManifest {
                segments: vec![segment],
                duration_ms: 5000,
                video_files: vec![],
            },
        )
        .unwrap();
        fs::write(folder.join("mixed-incomplete.wav"), b"incomplete").unwrap();
        drop(store);
        let reopened = Store::open(dir.path().to_owned()).unwrap();
        let recovered = reopened.load(&meeting.id).unwrap();
        assert_eq!(recovered.status, "recovered");
        assert_eq!(recovered.duration_ms, 5000);
        assert_eq!(recovered.media.len(), 1);
    }
    #[test]
    fn recovers_json_when_replacement_is_interrupted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("meeting.json");
        fs::write(path.with_extension("json.pending"), br#"{"answer":42}"#).unwrap();
        let result: serde_json::Value = read_json(&path).unwrap();
        assert_eq!(result["answer"], 42);
    }
    #[test]
    fn provider_failure_pauses_existing_and_new_work_until_retry() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap();
        let meeting = Meeting::new(MeetingConfig::default());
        store.save(&meeting).unwrap();
        let job = |id: &str| Job {
            id: id.into(),
            meeting_id: meeting.id.clone(),
            kind: "transcribe".into(),
            payload: String::new(),
            state: "pending".into(),
            attempts: 0,
            error: None,
        };
        store.enqueue(&job("a")).unwrap();
        store.enqueue(&job("b")).unwrap();
        store.next_job().unwrap().unwrap();
        store.finish_job("a", Some("invalid key"), false).unwrap();
        store.enqueue(&job("c")).unwrap();
        assert!(store.next_job().unwrap().is_none());
        assert_eq!(
            store
                .jobs(&meeting.id)
                .unwrap()
                .iter()
                .filter(|j| j.state == "paused")
                .count(),
            2
        );
        store.retry_jobs(&meeting.id).unwrap();
        assert!(store.next_job().unwrap().is_some());
    }
}
