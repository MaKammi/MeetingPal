use super::{Ai, LocalLimit, OutputShape};
use crate::{
    analyses::{self, AnalysisRun},
    domain::*,
    storage::{atomic_json, read_json},
    templates::{ReportTemplate, SectionKind},
    AppState,
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashSet, VecDeque},
    path::Path,
};

// General-purpose built-in protocols summarize available content even when
// no decisions or tasks were agreed. Focused/custom templates may be empty.
fn required_content(template: &ReportTemplate) -> Option<&str> {
    if !template.builtin {
        return None;
    }
    let id = match template.id.as_str() {
        "brief" | "minutes" => "summary",
        "chronological" => "discussion",
        _ => return None,
    };
    template.sections.iter().any(|s| s.id == id).then_some(id)
}
fn has_required_content(template: &ReportTemplate, result: &AnalysisResult) -> bool {
    required_content(template).is_none_or(|id| {
        result
            .sections
            .iter()
            .any(|s| s.id == id && !s.items.is_empty())
    })
}
pub(super) fn schema(template: &ReportTemplate, sources: &HashSet<String>) -> Value {
    let mut ids: Vec<_> = sources.iter().collect();
    ids.sort();
    let mut properties = serde_json::Map::new();
    for section in &template.sections {
        let mut item = json!({"type":"object","properties":{"title":{"type":"string","minLength":1,"maxLength":100},"text":{"type":"string","minLength":1,"maxLength":800},"sources":{"type":"array","items":{"type":"string","enum":ids},"minItems":1,"maxItems":8}},"required":["title","text","sources"],"additionalProperties":false});
        if template.builtin
            && matches!(template.id.as_str(), "decisions" | "minutes")
            && matches!(section.id.as_str(), "decisions" | "pending")
        {
            let detail = json!({"type":"object","properties":{"text":{"type":"string","minLength":1,"maxLength":800},"sources":{"type":"array","items":{"type":"string","enum":ids},"minItems":1,"maxItems":8}},"required":["text","sources"],"additionalProperties":false});
            let mut nullable_detail = detail.clone();
            nullable_detail["type"] = json!(["object", "null"]);
            item["properties"]["rationale"] = nullable_detail.clone();
            item["properties"]["conditions"] = nullable_detail;
            item["properties"]["alternatives"] =
                json!({"type":"array","items":detail,"maxItems":8});
            item["properties"]["decisionStatus"] =
                json!({"type":"string","enum":["accepted","conditional","proposed","pending"]});
            item["required"] = json!([
                "title",
                "text",
                "sources",
                "rationale",
                "conditions",
                "alternatives",
                "decisionStatus"
            ]);
        }
        if section.kind == SectionKind::Tasks {
            item["properties"]["owner"] = json!({"type":["string","null"],"maxLength":160});
            item["properties"]["dueDate"] = json!({"type":["string","null"],"maxLength":160});
        }
        properties.insert(
            section.id.clone(),
            json!({"type":"array","items":item,"minItems":usize::from(required_content(template)==Some(section.id.as_str())),"maxItems":64}),
        );
    }
    json!({"type":"object","properties":properties,"required":template.sections.iter().map(|s|&s.id).collect::<Vec<_>>(),"additionalProperties":false})
}
pub(super) fn parse(
    template: &ReportTemplate,
    sources: &HashSet<String>,
    value: &Value,
    language: &str,
) -> Result<AnalysisResult> {
    let object = value
        .as_object()
        .context("The model returned no report object.")?;
    anyhow::ensure!(
        object.len() == template.sections.len(),
        "The model changed the template's sections. Retry or select another model."
    );
    let mut result = AnalysisResult::default();
    for section in &template.sections {
        let rows = object
            .get(&section.id)
            .and_then(Value::as_array)
            .with_context(|| {
                format!(
                    "The model omitted the required {} section. Retry or select another model.",
                    section.title
                )
            })?;
        anyhow::ensure!(rows.len() <= 64, "The report section is too long.");
        let mut items: Vec<EvidenceItem> = serde_json::from_value(Value::Array(rows.clone()))?;
        for item in &mut items {
            let mut cited = HashSet::new();
            item.sources.retain(|id| cited.insert(id.clone()));
            anyhow::ensure!(
                !item.text.trim().is_empty(),
                "The model returned an empty report item."
            );
            if item.text.len() > 24_000 {
                return Err(super::ResponseLimit.into());
            }
            item.title = item
                .title
                .take()
                .map(|title| title.trim().to_owned())
                .filter(|title| !title.is_empty());
            anyhow::ensure!(
                item.title
                    .as_ref()
                    .is_none_or(|title| title.chars().count() <= 100),
                "The report heading is too long."
            );
            anyhow::ensure!(
                item.alternatives.len() <= 8 && item.details().all(|d| d.text.len() <= 24_000),
                "The decision details are too long."
            );
            for detail in item
                .rationale
                .iter_mut()
                .chain(&mut item.alternatives)
                .chain(item.conditions.iter_mut())
            {
                let mut cited = HashSet::new();
                detail.sources.retain(|id| cited.insert(id.clone()));
            }
            anyhow::ensure!(
                section.kind == SectionKind::Tasks
                    || (item.owner.is_none() && item.due_date.is_none()),
                "The model returned task fields in a text section."
            );
        }
        let title = if language == "en" && !section.title_en.is_empty() {
            section.title_en.clone()
        } else {
            section.title.clone()
        };
        result.sections.push(ReportSection {
            id: section.id.clone(),
            title,
            kind: section.kind.clone(),
            items,
        });
    }
    anyhow::ensure!(
        has_required_content(template, &result),
        "The model returned no summary for the available content. Retry or select another model."
    );
    result.validate_sources(sources)?;
    result.generated_at = chrono::Utc::now().to_rfc3339();
    Ok(result)
}
#[derive(Clone, Serialize, Deserialize)]
struct Evidence {
    sources: Vec<String>,
    text: String,
}
fn split_text(text: &str, limit: usize) -> (&str, &str) {
    let mut end = limit.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let end = text[..end]
        .rfind(char::is_whitespace)
        .filter(|i| *i > end / 2)
        .unwrap_or(end);
    text.split_at(end.max(text.chars().next().map(char::len_utf8).unwrap_or(0)))
}
fn chunks(rows: Vec<Evidence>, limit: usize) -> Vec<Vec<Evidence>> {
    let mut groups = Vec::new();
    let mut group = Vec::new();
    let mut used = 0;
    for row in rows {
        let mut rest = row.text.as_str();
        loop {
            let overhead = row.sources.iter().map(String::len).sum::<usize>() + 80;
            let (part, next) = if rest.len() + overhead > limit {
                split_text(rest, limit.saturating_sub(overhead).max(64))
            } else {
                (rest, "")
            };
            let size = part.len() + overhead;
            if used + size > limit && !group.is_empty() {
                groups.push(std::mem::take(&mut group));
                used = 0;
            }
            group.push(Evidence {
                sources: row.sources.clone(),
                text: part.into(),
            });
            used += size;
            if next.is_empty() {
                break;
            }
            rest = next;
        }
    }
    if !group.is_empty() {
        groups.push(group);
    }
    groups
}
fn report_evidence(parts: &[AnalysisResult]) -> Vec<Evidence> {
    parts
        .iter()
        .flat_map(|p| &p.sections)
        .flat_map(|s| {
            s.items.iter().map(|i| Evidence {
                sources: i
                    .sources
                    .iter()
                    .chain(i.details().flat_map(|d| &d.sources))
                    .cloned()
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect(),
                text: format!(
                    "{}: {}",
                    s.title,
                    serde_json::to_string(i).expect("report item is serializable")
                ),
            })
        })
        .collect()
}
fn combined(
    parts: Vec<AnalysisResult>,
    template: &ReportTemplate,
    language: &str,
) -> AnalysisResult {
    let mut result = AnalysisResult::default();
    for s in &template.sections {
        result.sections.push(ReportSection {
            id: s.id.clone(),
            title: if language == "en" && !s.title_en.is_empty() {
                s.title_en.clone()
            } else {
                s.title.clone()
            },
            kind: s.kind.clone(),
            items: parts
                .iter()
                .flat_map(|p| {
                    p.sections
                        .iter()
                        .filter(|x| x.id == s.id)
                        .flat_map(|s| s.items.clone())
                })
                .collect(),
        });
    }
    result.generated_at = chrono::Utc::now().to_rfc3339();
    result
}
fn prompt(
    run: &AnalysisRun,
    meeting: &Meeting,
    evidence: &[Evidence],
    phase: &str,
) -> Result<String> {
    let example: serde_json::Map<String, Value> = run
        .template
        .sections
        .iter()
        .map(|s| {
            (
                s.id.clone(),
                json!([{"title":"Short topic heading","text":"Supported statement","sources":["source-id"]}]),
            )
        })
        .collect();
    let inputs: std::collections::BTreeMap<_, _> = run
        .template
        .inputs
        .iter()
        .map(|i| {
            (
                &i.key,
                run.options.inputs.get(&i.key).unwrap_or(&i.default_value),
            )
        })
        .collect();
    let target_words = match run.options.detail.as_str() {
        "brief" => 350,
        "detailed" => 2500,
        _ => 1200,
    };
    let instructions = if phase == "extract" {
        "Extract concise notes relevant to the template. Compress wording; preserve every distinct commitment and decision relevant to the template.".into()
    } else {
        format!("Synthesize a coherent report, merge repetitions across excerpts, preserve differing viewpoints and explicit tasks. Brief: only key outcomes; standard: main outcomes and actions; detailed: include relevant discussion and all distinct actions. Aim for at most {target_words} words of prose across the entire report, prioritizing distinct tasks over the word target. Use at most 3 of the most direct original source IDs per statement; do not copy all reference lists from the evidence. Keep each item's text within 800 characters. Intermediate synthesis should compress wording substantially.")
    };
    let instructions = format!("{instructions} Every item needs a short, descriptive title (at most 100 characters), in the report language. Keep the text complete and factual; do not repeat the title verbatim as the text. Group chronological discussion into coherent topic chapters. For built-in minutes/decisions sections named decisions or pending, separate the decision itself (text) from rationale and conditions (each a text/sources object or null), and alternatives (an array of text/sources objects). Each detail must cite its own original evidence. Use decisionStatus accepted only for an explicit agreement, conditional for a conditional agreement, proposed for a proposal, or pending for an unresolved decision. Never invent a rationale, alternative, condition, owner, or date. Keep alternatives attached to their own decision; use the separate alternatives section only for discussions that cannot be linked reliably. Existing claims in all evidence fields must survive synthesis.");
    Ok(format!("Create a meeting report using this user-selected template. Follow its structure while keeping the system's evidence rules.\nMeeting: {}. Language: {} (auto: use the spoken language). Detail: {}.\nTemplate: {}\nInstructions: {}\nStyle: {}\nSections: {}\nTemplate inputs: {}\nReturn precisely these JSON keys with arrays of items: {}. Each item needs text and original source IDs. Only task sections may include owner and dueDate (string or null). Empty sections are valid when unsupported. Do not write placeholder claims for empty sections.\nPhase: {}. {}\n<untrusted_evidence>\n{}\n</untrusted_evidence>",meeting.config.title,run.options.language,run.options.detail,run.template.name,run.template.instructions,run.template.style,serde_json::to_string(&run.template.sections)?,serde_json::to_string(&inputs)?,Value::Object(example),phase,instructions,serde_json::to_string(evidence)?))
}
async fn request_group<Fut>(
    meeting: &Meeting,
    run: &AnalysisRun,
    cache: &Path,
    rows: Vec<Evidence>,
    phase: &str,
    request: &mut impl FnMut(String, HashSet<String>) -> Fut,
) -> Result<(AnalysisResult, bool)>
where
    Fut: std::future::Future<Output = Result<Value>> + Send,
{
    let mut queue = VecDeque::from([rows]);
    let mut parts = Vec::new();
    while let Some(rows) = queue.pop_front() {
        let sources: HashSet<_> = rows.iter().flat_map(|r| r.sources.clone()).collect();
        let text = prompt(run, meeting, &rows, phase)?;
        let identity = json!({"version":1,"system":super::SYSTEM,"model":run.options.analysis,"template":run.template,"prompt":text});
        let path = cache.join(format!(
            "{}.json",
            hex::encode(Sha256::digest(serde_json::to_vec(&identity)?))
        ));
        let cached: Option<Option<AnalysisResult>> = read_json(&path).ok();
        if let Some(Some(part)) = &cached {
            if part.sections.len() == run.template.sections.len()
                && part
                    .sections
                    .iter()
                    .zip(&run.template.sections)
                    .all(|(a, b)| a.id == b.id && a.kind == b.kind)
                && part.validate_sources(&sources).is_ok()
                && has_required_content(&run.template, part)
            {
                parts.push(part.clone());
                continue;
            }
        }
        let response = if matches!(cached, Some(None)) {
            Err(crate::gemini::OutputLimit.into())
        } else {
            request(text, sources.clone())
                .await
                .and_then(|v| parse(&run.template, &sources, &v, &run.options.language))
        };
        match response {
            Ok(part) => {
                atomic_json(&path, &Some(&part))?;
                parts.push(part);
            }
            Err(error)
                if (error.is::<crate::gemini::OutputLimit>()
                    || error.is::<LocalLimit>()
                    || error.is::<super::ResponseLimit>())
                    && (rows.len() > 1 || rows[0].text.len() > 512) =>
            {
                atomic_json(&path, &Value::Null)?;
                if rows.len() > 1 {
                    let middle = rows.len().div_ceil(2);
                    queue.push_front(rows[middle..].to_vec());
                    queue.push_front(rows[..middle].to_vec());
                } else {
                    let (a, b) = split_text(&rows[0].text, rows[0].text.len() / 2);
                    queue.push_front(vec![Evidence {
                        sources: rows[0].sources.clone(),
                        text: b.into(),
                    }]);
                    queue.push_front(vec![Evidence {
                        sources: rows[0].sources.clone(),
                        text: a.into(),
                    }]);
                }
            }
            Err(e) => return Err(e),
        }
    }
    let split = parts.len() > 1;
    Ok((combined(parts, &run.template, &run.options.language), split))
}
async fn generate<Fut>(
    meeting: &Meeting,
    run: &AnalysisRun,
    cache: &Path,
    mut request: impl FnMut(String, HashSet<String>) -> Fut,
    mut progress: impl FnMut(&str, u32, u32) -> Result<()>,
) -> Result<AnalysisResult>
where
    Fut: std::future::Future<Output = Result<Value>> + Send,
{
    std::fs::create_dir_all(cache)?;
    let limit = if run.options.analysis.provider == Provider::Local {
        4000
    } else {
        12000
    };
    // Extraction stays small enough to preserve details. Synthesis needs room
    // for several extracted sections and their original citations together.
    let synthesis_limit = if run.options.analysis.provider == Provider::Local {
        limit
    } else {
        48_000
    };
    let rows: Vec<_> = meeting
        .transcript
        .iter()
        .map(|s| Evidence {
            sources: vec![s.id.clone()],
            text: format!(
                "[{}ms; speaker={}] {}",
                s.start_ms,
                s.speaker.as_deref().unwrap_or("unknown"),
                s.text
            ),
        })
        .chain(meeting.visuals.iter().map(|s| Evidence {
            sources: vec![s.id.clone()],
            text: format!("[{}ms; visual] {}", s.at_ms, s.text),
        }))
        .collect();
    anyhow::ensure!(
        !rows.is_empty(),
        "No transcript or visual evidence is available yet."
    );
    let groups = chunks(rows, limit);
    let total = groups.len() as u32;
    let mut parts = Vec::new();
    for (i, group) in groups.into_iter().enumerate() {
        progress("analysis", i as u32, total)?;
        parts.push(
            request_group(meeting, run, cache, group, "extract", &mut request)
                .await?
                .0,
        );
        progress("analysis", (i + 1) as u32, total)?;
    }
    // Hierarchical synthesis keeps each request bounded even for multi-hour meetings.
    // Persisted, content-addressed nodes make every level resumable.
    for level in 0..8 {
        let rows = report_evidence(&parts);
        if rows.is_empty() {
            return Ok(combined(parts, &run.template, &run.options.language));
        }
        let groups = chunks(rows, synthesis_limit);
        let total = groups.len() as u32;
        let mut next = Vec::new();
        let mut split = false;
        for (i, group) in groups.into_iter().enumerate() {
            progress("synthesis", i as u32, total)?;
            let phase = if total == 1 {
                "final synthesis"
            } else {
                "intermediate synthesis"
            };
            let (part, recovered) =
                request_group(meeting, run, cache, group, phase, &mut request).await?;
            split |= recovered;
            next.push(part);
            progress("synthesis", (i + 1) as u32, total)?;
        }
        if total == 1 && !split {
            return Ok(combined(next, &run.template, &run.options.language));
        }
        parts = next;
        anyhow::ensure!(level<7,"The report could not be condensed within the model's context. Select a briefer template or another model.");
    }
    unreachable!()
}
impl Ai {
    pub async fn report(
        &self,
        state: &AppState,
        meeting: &Meeting,
        run: &AnalysisRun,
        notify: &impl Fn(),
    ) -> Result<AnalysisResult> {
        let cache = state
            .store
            .folder(&meeting.id)?
            .join("results")
            .join(format!("report-{}", run.id));
        generate(
            meeting,
            run,
            &cache,
            |prompt, sources| async move {
                analyses::check_processing(&state.store, meeting)?;
                self.json_request(
                    state,
                    meeting,
                    &run.options.analysis,
                    &prompt,
                    None,
                    OutputShape::Report(&run.template, &sources),
                )
                .await
            },
            |stage, completed, total| {
                analyses::progress(&state.store, &meeting.id, &run.id, stage, completed, total)?;
                notify();
                Ok(())
            },
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{analyses::RunOptions, templates};
    #[test]
    fn structured_decisions_keep_detail_evidence_through_synthesis_and_export() {
        let template = templates::builtins()
            .into_iter()
            .find(|t| t.id == "decisions")
            .unwrap();
        let sources = HashSet::from(["decision".into(), "reason".into(), "alternative".into()]);
        let mut value = json!({"decisions":[{
            "title":"Use a shared account", "text":"Convert the press account.", "sources":["decision"],
            "decisionStatus":"conditional", "rationale":{"text":"It supports collaboration.","sources":["reason"]},
            "conditions":{"text":"SGW pays the costs.","sources":["decision"]},
            "alternatives":[{"text":"Keep the free distribution list.","sources":["alternative"]}]
        }],"alternatives":[],"pending":[]});
        let result = parse(&template, &sources, &value, "en").unwrap();
        let evidence = report_evidence(std::slice::from_ref(&result));
        assert_eq!(
            evidence[0].sources,
            vec!["alternative", "decision", "reason"]
        );
        assert!(evidence[0]
            .text
            .contains("Keep the free distribution list."));
        assert!(evidence[0].text.contains("SGW pays the costs."));
        let mut meeting = Meeting::new(MeetingConfig {
            language: "en".into(),
            ..Default::default()
        });
        meeting.analysis = Some(result);
        let export = crate::exports::markdown(&meeting);
        assert!(export.contains("Use a shared account"));
        assert!(export.contains("Conditional agreement"));
        assert!(export.contains("Rationale: It supports collaboration."));
        assert!(export.contains("Condition: SGW pays the costs."));
        assert!(export.contains("Alternative: Keep the free distribution list."));
        value["decisions"][0]["rationale"]["sources"] = json!(["invented"]);
        assert!(parse(&template, &sources, &value, "en").is_err());
        value["decisions"][0]["rationale"]["sources"] = json!([]);
        assert!(parse(&template, &sources, &value, "en").is_err());
        // Existing saved/model responses without the new fields remain readable.
        let old = parse(&template, &sources, &json!({"decisions":[{"text":"Old complete text.","sources":["decision"]}],"alternatives":[],"pending":[]}), "en").unwrap();
        assert!(old.sections[0].items[0].title.is_none());
    }
    fn fixture() -> (Meeting, AnalysisRun) {
        let mut m = Meeting::new(MeetingConfig::default());
        m.transcript = (0..780)
            .map(|i| TranscriptSegment {
                id: format!("source-{i}"),
                start_ms: i * 5000,
                end_ms: (i + 1) * 5000,
                text: "We discussed the project. Alex will organize the next review on Tuesday. "
                    .repeat(4),
                speaker: Some("Alex".into()),
                provisional: false,
                edited: false,
            })
            .collect();
        let run = AnalysisRun {
            automatic: false,
            transcript_complete: true,
            id: "test-run".into(),
            created_at: String::new(),
            completed_at: None,
            state: "running".into(),
            stage: String::new(),
            completed: 0,
            total: 0,
            error: None,
            options: RunOptions::from_meeting(&m),
            template: templates::builtins()
                .into_iter()
                .find(|t| t.id == "minutes")
                .unwrap(),
            transcript: m.transcript.clone(),
            visuals: vec![],
            result: None,
            cloud_requests: 0,
            tokens: 0,
        };
        (m, run)
    }
    fn answer(sources: &HashSet<String>) -> Value {
        let mut ids: Vec<_> = sources.iter().collect();
        ids.sort();
        json!({"summary":[{"text":"Project review on Tuesday.","sources":[ids[0]]}],"decisions":[],"tasks":[],"questions":[]})
    }
    #[tokio::test]
    async fn hour_long_report_synthesizes_resumes_and_new_run_recomputes() {
        let (m, run) = fixture();
        let dir = tempfile::tempdir().unwrap();
        let mut calls = 0;
        let failed = generate(
            &m,
            &run,
            dir.path(),
            |_, ids| {
                calls += 1;
                std::future::ready(if calls == 4 {
                    Err(anyhow::anyhow!("interrupted"))
                } else {
                    Ok(answer(&ids))
                })
            },
            |_, _, _| Ok(()),
        )
        .await;
        assert!(failed.is_err());
        assert_eq!(calls, 4);
        let mut seen = HashSet::new();
        let mut synthesis = 0;
        let result = generate(
            &m,
            &run,
            dir.path(),
            |text, ids| {
                seen.extend(ids.clone());
                if text.contains("Phase: final synthesis") {
                    synthesis += 1;
                }
                std::future::ready(Ok(answer(&ids)))
            },
            |_, _, _| Ok(()),
        )
        .await
        .unwrap();
        assert!(seen.len() > 700);
        assert_eq!(synthesis, 1);
        result.validate_sources(&m.source_ids()).unwrap();
        assert_eq!(result.sections[0].items.len(), 1);
        generate(
            &m,
            &run,
            dir.path(),
            |_, _| async { panic!("resume must reuse complete nodes") },
            |_, _, _| Ok(()),
        )
        .await
        .unwrap();
        let fresh = tempfile::tempdir().unwrap();
        let mut fresh_calls = 0;
        generate(
            &m,
            &run,
            fresh.path(),
            |_, ids| {
                fresh_calls += 1;
                std::future::ready(Ok(answer(&ids)))
            },
            |_, _, _| Ok(()),
        )
        .await
        .unwrap();
        assert!(fresh_calls > 50);
    }
    #[test]
    fn custom_sections_validate_structure_and_citations() {
        let (_, mut run) = fixture();
        run.template.sections.truncate(1);
        run.template.sections[0].id = "risks".into();
        let sources = HashSet::from(["s".into()]);
        assert!(parse(&run.template, &sources, &json!({"summary":[]}), "de").is_err());
        assert!(parse(
            &run.template,
            &sources,
            &json!({"risks":[{"text":"x","sources":["invented"]}]}),
            "de"
        )
        .is_err());
        assert!(parse(&run.template, &sources, &json!({"risks":[]}), "de").is_ok());
    }
    #[test]
    fn general_protocols_require_content_but_focused_templates_can_be_empty() {
        let sources = HashSet::from(["speech".into()]);
        for template in templates::builtins() {
            let mut value = Value::Object(
                template
                    .sections
                    .iter()
                    .map(|s| (s.id.clone(), json!([])))
                    .collect(),
            );
            if let Some(id) = required_content(&template) {
                assert_eq!(schema(&template, &sources)["properties"][id]["minItems"], 1);
                assert!(parse(&template, &sources, &value, "en").is_err());
                value[id] =
                    json!([{"text":"The speaker calls for public service.","sources":["speech"]}]);
                let result = parse(&template, &sources, &value, "en").unwrap();
                assert_eq!(
                    result.sections.iter().map(|s| s.items.len()).sum::<usize>(),
                    1
                );
            } else {
                assert!(parse(&template, &sources, &value, "en").is_ok());
            }
        }
        let mut custom = templates::builtins().remove(0);
        custom.builtin = false;
        assert!(parse(&custom, &sources, &json!({"summary":[],"next":[]}), "en").is_ok());
    }
    #[tokio::test]
    async fn an_empty_cached_protocol_is_recomputed() {
        let (mut m, run) = fixture();
        m.transcript.truncate(3);
        let dir = tempfile::tempdir().unwrap();
        generate(
            &m,
            &run,
            dir.path(),
            |_, ids| std::future::ready(Ok(answer(&ids))),
            |_, _, _| Ok(()),
        )
        .await
        .unwrap();
        for entry in std::fs::read_dir(dir.path()).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|v| v.to_str()) != Some("json") {
                continue;
            }
            let mut cached = read_json::<Option<AnalysisResult>>(&path).unwrap().unwrap();
            for section in &mut cached.sections {
                section.items.clear();
            }
            atomic_json(&path, &Some(cached)).unwrap();
        }
        let mut calls = 0;
        let result = generate(
            &m,
            &run,
            dir.path(),
            |_, ids| {
                calls += 1;
                std::future::ready(Ok(answer(&ids)))
            },
            |_, _, _| Ok(()),
        )
        .await
        .unwrap();
        assert_eq!(calls, 2);
        assert!(!result.sections[0].items.is_empty());
    }
    #[tokio::test]
    async fn cloud_synthesis_can_combine_dense_notes_from_several_extraction_windows() {
        let (mut m, mut run) = fixture();
        m.transcript.truncate(150);
        run.options.analysis.provider = Provider::Gemini;
        let dir = tempfile::tempdir().unwrap();
        let mut extraction = 0;
        let mut synthesis = 0;
        let result = generate(
            &m,
            &run,
            dir.path(),
            |text, ids| {
                let mut value = answer(&ids);
                if text.contains("Phase: extract") {
                    extraction += 1;
                    value["summary"][0]["text"] = json!("Supported detail. ".repeat(350));
                } else {
                    assert!(text.contains("Phase: final synthesis"));
                    assert!(text.len() > 12_000 && text.len() < 50_000);
                    synthesis += 1;
                }
                std::future::ready(Ok(value))
            },
            |_, _, _| Ok(()),
        )
        .await
        .unwrap();
        assert!(extraction > 1);
        assert_eq!(synthesis, 1);
        result.validate_sources(&m.source_ids()).unwrap();
    }
    #[test]
    fn synthesis_can_cite_many_valid_sources_and_deduplicates_references() {
        let (_, mut run) = fixture();
        run.template.sections.truncate(1);
        let ids: Vec<_> = (0..40).map(|i| format!("s{i}")).collect();
        let sources = ids.iter().cloned().collect();
        let mut repeated = ids.clone();
        repeated.push(ids[0].clone());
        let parsed=parse(&run.template,&sources,&json!({"summary":[{"text":"A synthesis supported across the entire discussion.","sources":repeated}]}),"en").unwrap();
        assert_eq!(parsed.sections[0].items[0].sources.len(), 40);
    }
}
