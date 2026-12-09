use crate::{
    domain::*,
    providers::VisionProvider,
    storage::Store,
    templates::{self, ReportTemplate},
    AppState,
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunOptions {
    pub template_id: String,
    pub language: String,
    pub detail: String,
    pub analysis: ModelSelection,
    pub transcription: Option<ModelSelection>,
    pub video_mode: String,
    pub vision: ModelSelection,
    pub max_requests: u32,
    #[serde(default)]
    pub inputs: BTreeMap<String, String>,
}
impl RunOptions {
    pub fn from_meeting(m: &Meeting) -> Self {
        Self {
            template_id: "minutes".into(),
            language: m.config.language.clone(),
            detail: "standard".into(),
            analysis: m.config.analysis.clone(),
            transcription: None,
            video_mode: "reuse".into(),
            vision: m.config.vision.clone(),
            max_requests: 2000,
            inputs: BTreeMap::new(),
        }
    }
    pub fn offline(&self) -> bool {
        self.analysis.provider == Provider::Local
            && self
                .transcription
                .as_ref()
                .is_none_or(|s| s.provider == Provider::Local)
            && (!matches!(self.video_mode.as_str(), "frames" | "native")
                || self.vision.provider == Provider::Local)
    }
    fn validate(&self, m: &Meeting, template: &ReportTemplate) -> Result<()> {
        anyhow::ensure!(
            (1..=100_000).contains(&self.max_requests),
            "Request budget must be between 1 and 100000."
        );
        anyhow::ensure!(
            matches!(
                self.language.as_str(),
                "auto" | "de" | "en" | "fr" | "es" | "it" | "pt" | "nl" | "ja" | "zh"
            ),
            "Unsupported language"
        );
        anyhow::ensure!(
            matches!(self.detail.as_str(), "brief" | "standard" | "detailed"),
            "Invalid detail level."
        );
        anyhow::ensure!(
            matches!(
                self.video_mode.as_str(),
                "reuse" | "none" | "frames" | "native"
            ),
            "Invalid video analysis mode."
        );
        for selection in std::iter::once(&self.analysis)
            .chain(self.transcription.iter())
            .chain(matches!(self.video_mode.as_str(), "frames" | "native").then_some(&self.vision))
        {
            anyhow::ensure!(
                !selection.model.is_empty() && selection.model.len() <= 200,
                "Select a model for each enabled task."
            );
            crate::providers::validate_model_id(&selection.model)?;
        }
        if self.analysis.provider == Provider::Local {
            anyhow::ensure!(
                ["qwen-text", "qwen-vision"].contains(&self.analysis.model.as_str()),
                "Select a language model for analysis."
            );
        }
        if let Some(s) = &self.transcription {
            anyhow::ensure!(
                !m.media.is_empty(),
                "The original audio is no longer available for transcription."
            );
            anyhow::ensure!(
                matches!(
                    s.provider,
                    Provider::Local | Provider::Openai | Provider::Gemini
                ),
                "Transcription requires local Whisper, OpenAI or Gemini."
            );
            if s.provider == Provider::Local {
                anyhow::ensure!(
                    ["whisper-small", "whisper-turbo"].contains(&s.model.as_str()),
                    "Select a Whisper model for speech recognition."
                );
            }
        }
        if matches!(self.video_mode.as_str(), "frames" | "native") {
            anyhow::ensure!(
                !m.video_files.is_empty(),
                "The original video is no longer available."
            );
            if self.vision.provider == Provider::Local {
                anyhow::ensure!(
                    self.vision.model == "qwen-vision",
                    "Image analysis requires the local vision model."
                );
            }
        }
        if self.video_mode == "native" {
            anyhow::ensure!(
                self.vision.provider == Provider::Gemini,
                "Native video analysis requires Google Gemini."
            );
        }
        anyhow::ensure!(
            self.transcription.is_some()
                || !m.transcript.is_empty()
                || (self.video_mode == "reuse" && !m.visuals.is_empty())
                || matches!(self.video_mode.as_str(), "frames" | "native"),
            "No transcript or visual evidence is available yet. Enable transcription first."
        );
        anyhow::ensure!(
            self.inputs.len() <= 8
                && self
                    .inputs
                    .iter()
                    .all(|(k, v)| v.len() <= 1000 && template.inputs.iter().any(|i| i.key == *k)),
            "Invalid template input."
        );
        anyhow::ensure!(
            self.offline() || m.config.consent,
            "Cloud access is disabled or consent is missing for this meeting."
        );
        Ok(())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisRun {
    #[serde(default)]
    pub automatic: bool,
    #[serde(default)]
    pub transcript_complete: bool,
    pub id: String,
    pub created_at: String,
    pub completed_at: Option<String>,
    pub state: String,
    pub stage: String,
    pub completed: u32,
    pub total: u32,
    pub error: Option<String>,
    pub options: RunOptions,
    pub template: ReportTemplate,
    pub transcript: Vec<TranscriptSegment>,
    pub visuals: Vec<VisualEvidence>,
    pub result: Option<AnalysisResult>,
    pub cloud_requests: u32,
    pub tokens: u64,
}
fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}
/// Old results become a selectable snapshot without altering their content.
pub fn migrate(m: &mut Meeting) {
    if m.runs.is_empty() {
        if m.status == "complete" {
            m.transcript_complete = true;
        }
        if let Some(result) = m.analysis.as_ref().filter(|_| {
            matches!(
                m.status.as_str(),
                "complete" | "needs_attention" | "recorded" | "recovered"
            )
        }) {
            let options = RunOptions::from_meeting(m);
            m.runs.push(AnalysisRun {
                automatic: false,
                transcript_complete: m.transcript_complete,
                id: "legacy".into(),
                created_at: result.generated_at.clone(),
                completed_at: Some(result.generated_at.clone()),
                state: "complete".into(),
                stage: "complete".into(),
                completed: 1,
                total: 1,
                error: None,
                options,
                template: templates::builtins()
                    .into_iter()
                    .find(|t| t.id == "minutes")
                    .unwrap(),
                transcript: m.transcript.clone(),
                visuals: m.visuals.clone(),
                result: Some(result.clone()),
                cloud_requests: 0,
                tokens: 0,
            });
            m.selected_run_id = Some("legacy".into());
        }
    }
}
pub fn job(meeting_id: &str, run_id: &str) -> Job {
    Job {
        id: format!("{meeting_id}:report:{run_id}"),
        meeting_id: meeting_id.into(),
        kind: "report".into(),
        payload: run_id.into(),
        state: "pending".into(),
        attempts: 0,
        error: None,
    }
}
pub fn start(store: &Store, id: &str, options: RunOptions) -> Result<Meeting> {
    start_inner(store, id, options, false)
}
pub fn start_automatic(store: &Store, id: &str) -> Result<Meeting> {
    let m = store.load(id)?;
    if m.runs.iter().any(|r| r.automatic) {
        return Ok(m);
    }
    let mut options = RunOptions::from_meeting(&m);
    let remaining = m.config.max_requests.saturating_sub(m.cloud_requests);
    anyhow::ensure!(
        remaining > 0 || options.offline(),
        "Request budget reached. Recording continues; increase the budget to retry analysis."
    );
    options.max_requests = remaining.max(1);
    start_inner(store, id, options, true)
}
fn start_inner(store: &Store, id: &str, options: RunOptions, automatic: bool) -> Result<Meeting> {
    let template = templates::get(store, &options.template_id)?;
    anyhow::ensure!(
        automatic
            || !store
                .jobs(id)?
                .iter()
                .any(|j| matches!(j.state.as_str(), "pending" | "running")),
        "Processing is still running. Wait for it to finish before starting another analysis."
    );
    let run_id = uuid::Uuid::new_v4().to_string();
    let m = store.update(id, |m| {
        anyhow::ensure!(
            (automatic && m.status == "processing" && m.processing_run_id.is_none())
                || !matches!(
                    m.status.as_str(),
                    "starting" | "recording" | "paused" | "processing"
                ),
            "Stop recording or wait for processing before starting another analysis."
        );
        options.validate(m, &template)?;
        migrate(m);
        if m.recording_config.is_none() {
            m.recording_config = Some(m.config.clone());
        }
        m.config.analysis = options.analysis.clone();
        m.config.offline = options.offline();
        if let Some(s) = &options.transcription {
            m.config.transcription = s.clone();
            m.config.final_transcription = None;
            m.transcript_complete = false;
        }
        m.config.vision = options.vision.clone();
        m.config.video_analysis = match options.video_mode.as_str() {
            "frames" => VideoAnalysis::Frames,
            "native" => VideoAnalysis::Native,
            _ => VideoAnalysis::None,
        };
        if matches!(options.video_mode.as_str(), "frames" | "native") {
            m.visuals.clear();
        }
        m.runs.push(AnalysisRun {
            automatic,
            transcript_complete: m.transcript_complete,
            id: run_id.clone(),
            created_at: now(),
            completed_at: None,
            state: "queued".into(),
            stage: "queued".into(),
            completed: 0,
            total: 0,
            error: None,
            options: options.clone(),
            template: template.clone(),
            transcript: m.transcript.clone(),
            visuals: m.visuals.clone(),
            result: None,
            cloud_requests: 0,
            tokens: 0,
        });
        m.processing_run_id = Some(run_id.clone());
        m.status = "processing".into();
        Ok(())
    })?;
    store.supersede_failed_jobs(id)?;
    store.ensure_report_job(&job(id, &run_id))?;
    Ok(m)
}
pub fn active_mut(m: &mut Meeting) -> Option<&mut AnalysisRun> {
    let id = m.processing_run_id.as_ref()?;
    m.runs.iter_mut().find(|r| &r.id == id)
}
pub fn add_tokens(m: &mut Meeting, tokens: u64) {
    m.tokens = m.tokens.saturating_add(tokens);
    if let Some(r) = active_mut(m) {
        r.tokens = r.tokens.saturating_add(tokens);
    }
}
pub fn check_processing(store: &Store, meeting: &Meeting) -> Result<()> {
    if let Some(id) = &meeting.processing_run_id {
        check(store, &meeting.id, id)?;
    }
    Ok(())
}
fn check(store: &Store, id: &str, run_id: &str) -> Result<()> {
    let m = store.load(id)?;
    anyhow::ensure!(
        m.processing_run_id.as_deref() == Some(run_id)
            && m.runs
                .iter()
                .any(|r| r.id == run_id && matches!(r.state.as_str(), "queued" | "running")),
        "Analysis cancelled."
    );
    Ok(())
}
pub fn progress(
    store: &Store,
    id: &str,
    run_id: &str,
    stage: &str,
    completed: u32,
    total: u32,
) -> Result<()> {
    store.update(id, |m| {
        let r = active_mut(m)
            .filter(|r| r.id == run_id && matches!(r.state.as_str(), "queued" | "running"))
            .context("Analysis cancelled.")?;
        r.state = "running".into();
        r.stage = stage.into();
        r.completed = completed;
        r.total = total;
        Ok(())
    })?;
    Ok(())
}
pub fn resume(store: &Store, id: &str, run_id: &str, budget: u32) -> Result<Meeting> {
    anyhow::ensure!(
        (1..=100_000).contains(&budget),
        "Request budget must be between 1 and 100000."
    );
    anyhow::ensure!(
        !store
            .jobs(id)?
            .iter()
            .any(|j| matches!(j.state.as_str(), "pending" | "running")),
        "Processing is still running."
    );
    let m = store.update(id, |m| {
        anyhow::ensure!(
            m.runs.last().is_some_and(|r| r.id == run_id),
            "A newer analysis exists. Start a new analysis with the desired settings."
        );
        let r = m
            .runs
            .iter_mut()
            .find(|r| r.id == run_id)
            .context("Analysis not found.")?;
        anyhow::ensure!(
            r.state == "failed",
            "Only an interrupted analysis can be resumed."
        );
        r.options.max_requests = budget;
        r.state = "queued".into();
        r.error = None;
        m.processing_run_id = Some(run_id.into());
        m.status = "processing".into();
        Ok(())
    })?;
    store.retry_report_job(&job(id, run_id).id)?;
    Ok(m)
}
pub fn cancel(store: &Store, id: &str, run_id: &str) -> Result<Meeting> {
    store.update(id, |m| {
        let r = active_mut(m)
            .filter(|r| r.id == run_id)
            .context("Analysis is not running.")?;
        anyhow::ensure!(
            matches!(r.state.as_str(), "queued" | "running"),
            "Analysis is not running."
        );
        r.state = "cancelled".into();
        r.completed_at = Some(now());
        Ok(())
    })
}
pub fn fail(store: &Store, id: &str, run_id: &str, error: &str, retry: bool) -> Result<()> {
    store.update(id, |m| {
        if let Some(r) = m.runs.iter_mut().find(|r| r.id == run_id) {
            if matches!(r.state.as_str(), "complete" | "cancelled") {
                return Ok(());
            }
            r.state = if retry { "queued" } else { "failed" }.into();
            r.error = Some(error.into());
            r.transcript = m.transcript.clone();
            r.visuals = m.visuals.clone();
            r.transcript_complete = m.transcript_complete;
        }
        if !retry {
            m.processing_run_id = None;
            m.status = "needs_attention".into();
        }
        Ok(())
    })?;
    Ok(())
}
pub fn task_key(
    run_id: Option<&str>,
    generated_at: &str,
    section_id: &str,
    item_index: usize,
) -> String {
    serde_json::to_string(&(
        run_id.unwrap_or("legacy"),
        generated_at,
        section_id,
        item_index,
    ))
    .expect("task reference is serializable")
}

pub fn set_task_done(
    store: &Store,
    id: &str,
    run_id: Option<&str>,
    generated_at: &str,
    section_id: &str,
    item_index: usize,
    done: bool,
) -> Result<Meeting> {
    store.update(id, |m| {
        let result = if let Some(run_id) = run_id {
            m.runs
                .iter()
                .find(|r| r.id == run_id && r.state == "complete")
                .and_then(|r| r.result.as_ref())
        } else {
            anyhow::ensure!(
                m.selected_run_id.as_deref().is_none_or(|id| id == "legacy"),
                "The selected report changed. Reopen it and try again."
            );
            m.analysis.as_ref()
        }
        .context("This report is no longer available.")?;
        anyhow::ensure!(
            result.generated_at == generated_at,
            "The report changed. Reopen it and try again."
        );
        let items = if result.sections.is_empty() && section_id == "tasks" {
            &result.tasks
        } else {
            &result
                .sections
                .iter()
                .find(|s| s.id == section_id && s.kind == templates::SectionKind::Tasks)
                .context("This is not a task section.")?
                .items
        };
        anyhow::ensure!(
            item_index < items.len(),
            "This task is no longer available."
        );
        let key = task_key(run_id, generated_at, section_id, item_index);
        if done {
            m.completed_report_tasks.insert(key);
        } else {
            m.completed_report_tasks.remove(&key);
        }
        Ok(())
    })
}

pub fn select(store: &Store, id: &str, run_id: &str) -> Result<Meeting> {
    store.update(id, |m| {
        let r = m
            .runs
            .iter()
            .find(|r| r.id == run_id)
            .context("Analysis not found.")?;
        m.analysis = Some(
            r.result
                .clone()
                .context("This analysis has no completed result.")?,
        );
        m.selected_run_id = Some(run_id.into());
        Ok(())
    })
}
/// Questions use the selected evidence snapshot and the meeting's current model.
/// Selecting an older result must not re-enable a previously used cloud model.
pub fn question_context(m: Meeting) -> Result<Meeting> {
    let analysis = m.config.analysis.clone();
    let mut view = projected(m, None)?;
    view.config.analysis = analysis;
    Ok(view)
}
pub fn projected(mut m: Meeting, run_id: Option<&str>) -> Result<Meeting> {
    let run_id = run_id.or(m.selected_run_id.as_deref());
    if let Some(id) = run_id {
        let r = m
            .runs
            .iter()
            .find(|r| r.id == id)
            .context("Analysis not found.")?
            .clone();
        m.analysis = Some(
            r.result
                .clone()
                .context("This analysis has no completed result.")?,
        );
        m.transcript = r.transcript.clone();
        m.transcript_complete = r.transcript_complete;
        m.visuals = r.visuals.clone();
        m.config.language = r.options.language.clone();
        m.config.analysis = r.options.analysis.clone();
        m.selected_run_id = Some(r.id.clone());
        m.processing_run_id = None;
        m.runs = vec![r];
    }
    Ok(m)
}
pub async fn process(state: &AppState, id: &str, run_id: &str, notify: impl Fn()) -> Result<()> {
    if state
        .store
        .load(id)?
        .runs
        .iter()
        .any(|r| r.id == run_id && r.state == "complete")
    {
        return Ok(());
    }
    let result = process_inner(state, id, run_id, &notify).await;
    let m = state.store.load(id)?;
    if m.runs
        .iter()
        .any(|r| r.id == run_id && r.state == "cancelled")
    {
        state.store.update(id, |m| {
            m.processing_run_id = None;
            m.status = if m.analysis.is_some() {
                "complete"
            } else {
                "recorded"
            }
            .into();
            Ok(())
        })?;
        return Ok(());
    }
    result
}
async fn process_inner(state: &AppState, id: &str, run_id: &str, notify: &impl Fn()) -> Result<()> {
    check(&state.store, id, run_id)?;
    let m = state.store.load(id)?;
    let run = m
        .runs
        .iter()
        .find(|r| r.id == run_id)
        .context("Analysis not found.")?
        .clone();
    if run.options.transcription.is_some() {
        progress(
            &state.store,
            id,
            run_id,
            "transcription",
            0,
            m.media.len() as u32,
        )?;
        notify();
        crate::jobs::refine_transcript(state, &m, notify).await?;
    }
    if matches!(run.options.video_mode.as_str(), "frames" | "native") {
        progress(&state.store, id, run_id, "video", 0, 0)?;
        notify();
        let native = run.options.video_mode == "native";
        let frames = if native {
            crate::media::native_clips(&state.store, &state.runtimes, &m).await?
        } else {
            crate::media::extract_frames(&state.store, &state.runtimes, &m).await?
        };
        for (index, (file, at_ms)) in frames.iter().enumerate() {
            check(&state.store, id, run_id)?;
            let source_id = format!("visual-{run_id}-{index:06}");
            if state
                .store
                .load(id)?
                .visuals
                .iter()
                .any(|v| v.id == source_id)
            {
                continue;
            }
            let text = state.ai.describe(state, &m, file, *at_ms, native).await?;
            check(&state.store, id, run_id)?;
            state.store.update(id, |m| {
                m.visuals.push(VisualEvidence {
                    id: source_id,
                    at_ms: *at_ms,
                    text,
                    file: file.clone(),
                });
                Ok(())
            })?;
            progress(
                &state.store,
                id,
                run_id,
                "video",
                (index + 1) as u32,
                frames.len() as u32,
            )?;
            notify();
        }
    }
    check(&state.store, id, run_id)?;
    let mut current = state.store.update(id, |m| {
        let transcript = m.transcript.clone();
        let transcript_complete = m.transcript_complete;
        let visuals = if run.options.video_mode == "none" {
            Vec::new()
        } else {
            m.visuals.clone()
        };
        let r = active_mut(m).context("Analysis cancelled.")?;
        r.transcript = transcript;
        r.transcript_complete = transcript_complete;
        r.visuals = visuals;
        Ok(())
    })?;
    if run.options.video_mode == "none" {
        current.visuals.clear();
    }
    let report = state.ai.report(state, &current, &run, notify).await?;
    state.store.update(id, |m| {
        let r = active_mut(m)
            .filter(|r| r.id == run_id && r.state == "running")
            .context("Analysis cancelled.")?;
        r.result = Some(report.clone());
        r.state = "complete".into();
        r.stage = "complete".into();
        r.completed = r.total;
        r.completed_at = Some(now());
        r.error = None;
        m.analysis = Some(report);
        m.selected_run_id = Some(run_id.into());
        m.processing_run_id = None;
        m.status = "complete".into();
        Ok(())
    })?;
    notify();
    Ok(())
}
