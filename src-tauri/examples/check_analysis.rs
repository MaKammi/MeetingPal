//! Explicit integration check with installed runtimes and synthetic meeting content.
//! cargo run --example check_analysis -- <models-directory> [gemini-model-id]
use anyhow::{ensure, Result};
use meetingpal_lib::{
    analyses::{self, RunOptions},
    domain::*,
    models::Models,
    storage::Store,
    templates, AppState,
};
use serde_json::json;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let root = tempfile::tempdir()?;
    let state = AppState {
        store: Store::open(if args.get(3).is_some() {
            args.get(4)
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| {
                    std::path::PathBuf::from(format!(
                        "runtime-data/report-validation-{}",
                        env!("CARGO_PKG_VERSION")
                    ))
                })
        } else {
            root.path().join("library")
        })?,
        models: Models::new(
            args.get(1)
                .ok_or_else(|| anyhow::anyhow!("Pass the installed models directory"))?
                .into(),
        ),
        secrets: Default::default(),
        runtimes: meetingpal_lib::media::Runtimes {
            directory: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries"),
        },
        ai: meetingpal_lib::providers::Ai::new()?,
        recording: tokio::sync::Mutex::new(None),
        updates: Default::default(),
    };
    let result = if args.get(2).map(String::as_str) == Some("--list-models") {
        state
            .ai
            .cloud_models(&state.secrets, &Provider::Gemini)
            .await
            .map(|models| json!(models))
    } else if let (Some(model), Some(path)) = (args.get(2), args.get(3)) {
        check_long(&state, model, std::path::Path::new(path)).await
    } else {
        check(&state, args.get(2).map(String::as_str)).await
    };
    state.ai.shutdown().await;
    println!(
        "{}",
        serde_json::to_string_pretty(&result.as_ref().map_err(|e| format!("{e:#}")))?
    );
    result.map(|_| ())
}

/// Explicit opt-in: read a transcript from a copy, send it to the selected Gemini
/// model, and keep resumable test work in an isolated validation library. Never modify the source.
async fn check_long(
    state: &AppState,
    model: &str,
    path: &std::path::Path,
) -> Result<serde_json::Value> {
    let original: Meeting = meetingpal_lib::storage::read_json(path)?;
    ensure!(
        original.config.consent && !original.config.offline,
        "The source meeting has not enabled cloud processing"
    );
    let m = if let Some(saved) = state.store.list("")?.first() {
        let m = state.store.load(&saved.id)?;
        ensure!(
            serde_json::to_value(&m.transcript)? == serde_json::to_value(&original.transcript)?,
            "Choose a separate validation directory for a different transcript"
        );
        m
    } else {
        let mut m = Meeting::new(original.config.clone());
        m.transcript = original.transcript.clone();
        m.transcript_complete = original.transcript_complete || original.status == "complete";
        m.duration_ms = original.duration_ms;
        m.status = "recorded".into();
        state.store.save(&m)?;
        m
    };
    let mut options = RunOptions::from_meeting(&m);
    options.analysis = ModelSelection {
        provider: Provider::Gemini,
        model: model.into(),
    };
    options.max_requests = 100;
    let started = if let Some(run) = m.runs.last() {
        ensure!(
            run.options.analysis.model == model,
            "Choose a separate validation directory for a different model"
        );
        if run.state == "failed" {
            analyses::resume(&state.store, &m.id, &run.id, 100)?
        } else {
            m.clone()
        }
    } else {
        analyses::start(&state.store, &m.id, options)?
    };
    let id = started.runs.last().unwrap().id.clone();
    let job = state.store.next_job()?;
    // Progress is persisted; log only counts, never meeting text.
    let result = analyses::process(state, &m.id, &id, || {
        if let Ok(current) = state.store.load(&m.id) {
            if let Some(r) = current.runs.last() {
                eprintln!(
                    "{} {}/{}; {} requests",
                    r.stage, r.completed, r.total, r.cloud_requests
                );
            }
        }
    })
    .await;
    if let Some(job) = job {
        state.store.finish_job(
            &job.id,
            result.as_ref().err().map(|e| e.to_string()).as_deref(),
            false,
        )?;
    }
    if let Err(e) = &result {
        analyses::fail(&state.store, &m.id, &id, &e.to_string(), false)?;
    }
    result?;
    let current = state.store.load(&m.id)?;
    let run = current.runs.last().unwrap();
    let result = run.result.as_ref().unwrap();
    result.validate_sources(&current.source_ids())?;
    ensure!(
        serde_json::to_value(&current.transcript)? == serde_json::to_value(&original.transcript)?,
        "Transcript changed"
    );
    let view = analyses::projected(current.clone(), Some(&id))?;
    for format in ["md", "pdf", "json"] {
        meetingpal_lib::exports::export_options(
            &view,
            &state.store.root.join(format!("report.{format}")),
            format,
            false,
        )?;
    }
    Ok(
        json!({"version":env!("CARGO_PKG_VERSION"),"state":"complete","durationMs":m.duration_ms,"transcriptSegments":m.transcript.len(),"model":model,"requests":run.cloud_requests,"tokens":run.tokens,"sections":result.sections.iter().map(|s|json!({"id":s.id,"items":s.items.len()})).collect::<Vec<_>>(),"transcriptUnchanged":true,"allSourceIdsValid":true}),
    )
}
async fn check(state: &AppState, cloud: Option<&str>) -> Result<serde_json::Value> {
    let mut m = Meeting::new(MeetingConfig {
        title: "Synthetic security review".into(),
        consent: true,
        language: "en".into(),
        ..Default::default()
    });
    m.status = "recorded".into();
    m.transcript_complete = true;
    for (i, text) in [
        "The team decided to enable two-factor authentication for all accounts.",
        "Alex will prepare the security review by Friday.",
        "The rollout date has not been decided yet.",
    ]
    .into_iter()
    .enumerate()
    {
        m.transcript.push(TranscriptSegment {
            id: format!("source-{i}"),
            start_ms: i as u64 * 5000,
            end_ms: (i + 1) as u64 * 5000,
            text: text.into(),
            speaker: Some("Alex".into()),
            provisional: false,
            edited: i == 1,
        });
    }
    state.store.save(&m)?;
    let mut custom = templates::builtins()
        .into_iter()
        .find(|t| t.id == "brief")
        .unwrap();
    custom.id.clear();
    custom.builtin = false;
    custom.name = "Security review".into();
    custom.instructions="Record agreed security outcomes, explicit tasks and unresolved questions. Use concise English.".into();
    let custom = templates::save(&state.store, custom)?;
    let mut receipts = Vec::new();
    for (index, template_id) in [
        "minutes",
        custom.id.as_str(),
        "brief",
        "chronological",
        "actions",
        "decisions",
    ]
    .into_iter()
    .enumerate()
    {
        let current = state.store.load(&m.id)?;
        let mut options = RunOptions::from_meeting(&current);
        options.template_id = template_id.into();
        options.language = "en".into();
        options.max_requests = 20;
        if index == 1 {
            if let Some(model) = cloud {
                options.analysis = ModelSelection {
                    provider: Provider::Gemini,
                    model: model.into(),
                };
            }
        }
        let started = if index == 0 {
            analyses::start_automatic(&state.store, &m.id)?
        } else {
            analyses::start(&state.store, &m.id, options)?
        };
        let run_id = started.runs.last().unwrap().id.clone();
        let job = state.store.next_job()?.unwrap();
        eprintln!(
            "Testing report {} with {}",
            index + 1,
            started.config.analysis.model
        );
        analyses::process(state, &m.id, &run_id, || {}).await?;
        state.store.finish_job(&job.id, None, false)?;
        let current = state.store.load(&m.id)?;
        let run = current.runs.last().unwrap();
        let result = run.result.as_ref().unwrap();
        result.validate_sources(&current.source_ids())?;
        ensure!(
            result
                .sections
                .iter()
                .flat_map(|s| &s.items)
                .all(|item| item
                    .title
                    .as_ref()
                    .is_some_and(|title| !title.trim().is_empty())),
            "Missing report item headings"
        );
        ensure!(
            result.sections.iter().any(|s| !s.items.is_empty()),
            "No report content"
        );
        ensure!(
            current.transcript[1].edited && current.transcript[1].text == m.transcript[1].text,
            "Manual correction changed"
        );
        let view = analyses::projected(current.clone(), Some(&run_id))?;
        for format in ["md", "pdf", "json", "srt", "vtt"] {
            meetingpal_lib::exports::export_options(
                &view,
                &state.store.root.join(format!("report-{index}.{format}")),
                format,
                false,
            )?;
        }
        receipts.push(json!({"automatic":run.automatic,"template":run.template.name,"model":run.options.analysis.model,"sections":result.sections.len(),"items":result.sections.iter().map(|s|s.items.len()).sum::<usize>(),"requests":run.cloud_requests,"tokens":run.tokens}));
    }
    let current = state.store.load(&m.id)?;
    ensure!(current.runs.len() == 6, "Missing history");
    let first = analyses::select(&state.store, &m.id, &current.runs[0].id)?;
    ensure!(
        first.selected_run_id.as_deref() == Some(&current.runs[0].id),
        "Selection failed"
    );
    Ok(
        json!({"version":env!("CARGO_PKG_VERSION"),"runs":receipts,"history":current.runs.len(),"manualEditsPreserved":true,"exports":5}),
    )
}
