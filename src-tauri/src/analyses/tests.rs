use super::*;
use crate::providers::reserve_cloud;

fn fixture(store: &Store) -> Meeting {
    let mut m = Meeting::new(MeetingConfig {
        title: "Security review".into(),
        consent: true,
        language: "de".into(),
        ..Default::default()
    });
    m.status = "complete".into();
    m.transcript.push(TranscriptSegment {
        id: "source-1".into(),
        start_ms: 0,
        end_ms: 5000,
        text: "Original corrected text".into(),
        speaker: Some("Alex".into()),
        provisional: false,
        edited: true,
    });
    m.analysis = Some(AnalysisResult {
        summary: vec![EvidenceItem {
            text: "Original result".into(),
            sources: vec!["source-1".into()],
            ..Default::default()
        }],
        generated_at: now(),
        ..Default::default()
    });
    store.save(&m).unwrap();
    m
}
#[test]
fn task_completion_survives_reload_migration_and_report_switches() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().into()).unwrap();
    let mut m = fixture(&store);
    m.analysis.as_mut().unwrap().tasks.push(EvidenceItem {
        text: "Run the backup test".into(),
        sources: vec!["source-1".into()],
        ..Default::default()
    });
    store.save(&m).unwrap();
    let generated = m.analysis.as_ref().unwrap().generated_at.clone();
    let key = task_key(None, &generated, "tasks", 0);
    set_task_done(&store, &m.id, None, &generated, "tasks", 0, true).unwrap();
    assert!(store
        .load(&m.id)
        .unwrap()
        .completed_report_tasks
        .contains(&key));
    assert!(set_task_done(&store, &m.id, None, "stale", "tasks", 0, true).is_err());
    assert!(set_task_done(&store, &m.id, None, &generated, "summary", 0, true).is_err());
    assert!(set_task_done(&store, &m.id, None, &generated, "tasks", 5, true).is_err());
    store
        .update(&m.id, |meeting| {
            migrate(meeting);
            let mut newer = meeting.runs[0].clone();
            newer.id = "another-run".into();
            meeting.runs.push(newer);
            Ok(())
        })
        .unwrap();
    assert_eq!(key, task_key(Some("legacy"), &generated, "tasks", 0));
    assert!(!store
        .load(&m.id)
        .unwrap()
        .completed_report_tasks
        .contains(&task_key(Some("another-run"), &generated, "tasks", 0)));
    select(&store, &m.id, "another-run").unwrap();
    set_task_done(
        &store,
        &m.id,
        Some("another-run"),
        &generated,
        "tasks",
        0,
        true,
    )
    .unwrap();
    set_task_done(&store, &m.id, Some("legacy"), &generated, "tasks", 0, false).unwrap();
    let saved = store.load(&m.id).unwrap();
    assert!(!saved.completed_report_tasks.contains(&key));
    assert!(saved.completed_report_tasks.contains(&task_key(
        Some("another-run"),
        &generated,
        "tasks",
        0
    )));
    assert_eq!(
        saved.runs[0].result.as_ref().unwrap().tasks[0].text,
        "Run the backup test"
    );
}
#[test]
fn model_switch_preserves_history_and_budget_resume_is_run_specific() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().into()).unwrap();
    let m = fixture(&store);
    let defaults = serde_json::to_value(store.settings()).unwrap();
    let mut options = RunOptions::from_meeting(&m);
    options.analysis = ModelSelection {
        provider: Provider::Gemini,
        model: "gemini-4-neon".into(),
    };
    options.language = "en".into();
    options.max_requests = 1;
    let started = start(&store, &m.id, options.clone()).unwrap();
    assert_eq!(serde_json::to_value(store.settings()).unwrap(), defaults);
    let run_id = started.runs.last().unwrap().id.clone();
    assert_eq!(started.runs.len(), 2);
    assert_eq!(started.selected_run_id.as_deref(), Some("legacy"));
    assert_eq!(started.config.language, "de");
    assert_eq!(
        started.recording_config.as_ref().unwrap().analysis.provider,
        Provider::Local
    );
    assert_eq!(
        started.analysis.as_ref().unwrap().summary[0].text,
        "Original result"
    );
    assert!(start(&store, &m.id, options).is_err());
    reserve_cloud(&store, &m.id, &Provider::Gemini).unwrap();
    assert!(reserve_cloud(&store, &m.id, &Provider::Gemini).is_err());
    store
        .update(&m.id, |m| {
            add_tokens(m, 123);
            Ok(())
        })
        .unwrap();
    let j = store.next_job().unwrap().unwrap();
    store.finish_job(&j.id, Some("interrupted"), false).unwrap();
    fail(&store, &m.id, &run_id, "interrupted", false).unwrap();
    let resumed = resume(&store, &m.id, &run_id, 2).unwrap();
    assert_eq!(resumed.runs.last().unwrap().cloud_requests, 1);
    assert_eq!(resumed.runs.last().unwrap().tokens, 123);
    reserve_cloud(&store, &m.id, &Provider::Gemini).unwrap();
    cancel(&store, &m.id, &run_id).unwrap();
    assert!(reserve_cloud(&store, &m.id, &Provider::Gemini).is_err());
    let projected = projected(store.load(&m.id).unwrap(), Some("legacy")).unwrap();
    assert_eq!(projected.transcript[0].text, "Original corrected text");
    assert_eq!(projected.config.analysis.provider, Provider::Local);
    assert_eq!(projected.runs.len(), 1);
}
#[test]
fn failed_jobs_can_be_replaced_and_template_snapshot_survives_edits() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().into()).unwrap();
    let m = fixture(&store);
    store
        .enqueue(&Job {
            id: "failed-final".into(),
            meeting_id: m.id.clone(),
            kind: "finalize".into(),
            payload: String::new(),
            state: "pending".into(),
            attempts: 0,
            error: None,
        })
        .unwrap();
    store
        .finish_job("failed-final", Some("old error"), false)
        .unwrap();
    let mut t = templates::builtins().remove(0);
    t.id.clear();
    t.builtin = false;
    let mut custom = templates::save(&store, t).unwrap();
    let mut options = RunOptions::from_meeting(&m);
    options.template_id = custom.id.clone();
    let run = start(&store, &m.id, options).unwrap();
    let id = run.runs.last().unwrap().id.clone();
    assert_eq!(store.next_job().unwrap().unwrap().payload, id);
    custom.instructions = "Changed instructions".into();
    templates::save(&store, custom.clone()).unwrap();
    templates::delete(&store, &custom.id).unwrap();
    let persisted = store.load(&m.id).unwrap();
    assert_eq!(persisted.runs.last().unwrap().template.version, 1);
    assert_ne!(
        persisted.runs.last().unwrap().template.instructions,
        custom.instructions
    );
    assert!(store
        .jobs(&m.id)
        .unwrap()
        .iter()
        .any(|j| j.id == "failed-final" && j.state == "cancelled"));
    drop(store);
    let reopened = Store::open(dir.path().into()).unwrap();
    assert_eq!(reopened.next_job().unwrap().unwrap().payload, id);
}
#[test]
fn old_result_keeps_its_sources_after_a_new_transcript() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().into()).unwrap();
    let m = fixture(&store);
    store
        .update(&m.id, |m| {
            m.transcript[0].text = "New wording".into();
            m.transcript[0].start_ms = 9000;
            Ok(())
        })
        .unwrap();
    let original = projected(store.load(&m.id).unwrap(), Some("legacy")).unwrap();
    assert_eq!(original.transcript[0].start_ms, 0);
    assert_eq!(original.transcript[0].text, "Original corrected text");
    assert_eq!(store.load(&m.id).unwrap().transcript[0].text, "New wording");
}

#[test]
fn questions_keep_the_current_model_when_viewing_older_sources() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().into()).unwrap();
    let original = fixture(&store);
    let mut m = store.load(&original.id).unwrap();
    m.transcript[0].text = "New transcript".into();
    m.config.analysis = ModelSelection {
        provider: Provider::Gemini,
        model: "gemini-4-neon".into(),
    };
    m.config.offline = false;
    let question = question_context(m.clone()).unwrap();
    assert_eq!(question.config.analysis.provider, Provider::Gemini);
    assert!(!question.config.offline);
    assert_eq!(question.transcript[0].text, "Original corrected text");
    assert_eq!(
        projected(m.clone(), None).unwrap().config.analysis.provider,
        Provider::Local
    );
    m.runs[0].options.analysis = m.config.analysis.clone();
    m.config.analysis = MeetingConfig::default().analysis;
    m.config.offline = true;
    let question = question_context(m).unwrap();
    assert_eq!(question.config.analysis.provider, Provider::Local);
    assert!(question.config.offline);
    assert_eq!(question.transcript[0].text, "Original corrected text");
}

#[test]
fn migration_preserves_results_marked_for_review_but_does_not_snapshot_live_updates() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().into()).unwrap();
    let mut m = fixture(&store);
    m.analysis.as_mut().unwrap().provisional = true;
    m.status = "recording".into();
    migrate(&mut m);
    assert!(m.runs.is_empty());
    m.status = "complete".into();
    migrate(&mut m);
    assert_eq!(m.runs.len(), 1);
    assert!(m.runs[0].result.as_ref().unwrap().provisional);
    assert!(m.transcript_complete);
}

#[test]
fn automatic_analysis_uses_the_same_runs_and_respects_the_remaining_recording_budget() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().into()).unwrap();
    let m = fixture(&store);
    store
        .update(&m.id, |m| {
            m.status = "processing".into();
            m.config.offline = false;
            m.config.analysis = ModelSelection {
                provider: Provider::Gemini,
                model: "gemini-4-neon".into(),
            };
            m.cloud_requests = 3;
            m.config.max_requests = 5;
            Ok(())
        })
        .unwrap();
    let first = start_automatic(&store, &m.id).unwrap();
    let run = first.runs.last().unwrap();
    assert!(run.automatic);
    assert_eq!(run.options.max_requests, 2);
    assert_eq!(
        start_automatic(&store, &m.id).unwrap().runs.len(),
        first.runs.len()
    );
    reserve_cloud(&store, &m.id, &Provider::Gemini).unwrap();
    reserve_cloud(&store, &m.id, &Provider::Gemini).unwrap();
    assert!(reserve_cloud(&store, &m.id, &Provider::Gemini).is_err());
    let second = fixture(&store);
    store
        .update(&second.id, |m| {
            m.status = "processing".into();
            m.config.analysis.provider = Provider::Gemini;
            m.cloud_requests = 5;
            m.config.max_requests = 5;
            Ok(())
        })
        .unwrap();
    assert!(start_automatic(&store, &second.id).is_err());
}
