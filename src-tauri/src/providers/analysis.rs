use super::{Ai, AnalysisProvider, LocalLimit, OutputShape, SYSTEM};
use crate::{
    domain::{AnalysisResult, Meeting, Provider},
    storage::{atomic_json, read_json},
    AppState,
};
use anyhow::Result;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashSet, VecDeque},
    fs,
    path::Path,
};

// The local 8,192-token context also needs room for instructions and up to 2,048 output tokens.
// Bound UTF-8 bytes so languages that tokenize densely still fit.
const LOCAL_SECTION_BYTES: usize = 5_500;
const CLOUD_SECTION_BYTES: usize = 14_000;
const SCHEMA: &str = r#"Return {"summary":[{"text":"...","sources":["source-id"]}],"topics":[],"decisions":[],"tasks":[{"text":"...","sources":["source-id"],"owner":null,"dueDate":null}],"questions":[]}. All five lists use the same item structure. Empty lists are valid. No markdown fences."#;
const LOCAL_NOTES: &str = r#"Write a concise JSON object with the lists summary, topics, decisions, tasks and questions. Write one short summary sentence. In each other list include at most three distinct, important items; leave it empty if none were stated. Each item has "text" (one short sentence) and "sources" (one or two IDs from this excerpt that support it). Only tasks may also have an explicitly stated "owner" or "dueDate". Write in the meeting language; for auto use the language spoken in the excerpt."#;

#[derive(Clone)]
struct Evidence<'a> {
    id: &'a str,
    header: String,
    text: &'a str,
}

fn cut_at(text: &str, limit: usize) -> usize {
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    // Prefer a word boundary near the limit and keep both halves of the original text.
    text[..end]
        .rfind(char::is_whitespace)
        .filter(|&i| i > end / 2)
        .unwrap_or(end)
}

fn sections(meeting: &Meeting, live: bool, limit: usize) -> VecDeque<Vec<Evidence<'_>>> {
    let speech = meeting.transcript.iter().map(|s| Evidence {
        id: &s.id,
        header: format!(
            "[{} @ {}ms; speaker={}] ",
            s.id,
            s.start_ms,
            s.speaker.as_deref().unwrap_or("unknown")
        ),
        text: &s.text,
    });
    let visuals = meeting.visuals.iter().map(|v| Evidence {
        id: &v.id,
        header: format!("[{} @ {}ms; visual] ", v.id, v.at_ms),
        text: &v.text,
    });
    let skip = if live {
        (meeting.transcript.len() + meeting.visuals.len()).saturating_sub(50)
    } else {
        0
    };
    let mut chunks = VecDeque::new();
    let mut chunk = Vec::new();
    let mut used = 0;
    for mut row in speech.chain(visuals).skip(skip) {
        let overhead = row.header.len() + 1;
        let max_text = limit.saturating_sub(overhead).max(4);
        loop {
            let end = if row.text.len() > max_text {
                cut_at(row.text, max_text)
            } else {
                row.text.len()
            };
            let (text, rest) = row.text.split_at(end);
            let size = overhead + text.len();
            if !chunk.is_empty() && used + size > limit {
                chunks.push_back(std::mem::take(&mut chunk));
                used = 0;
            }
            used += size;
            if rest.is_empty() {
                chunk.push(row);
                break;
            }
            chunk.push(Evidence {
                text,
                ..row.clone()
            });
            row.text = rest;
        }
    }
    if !chunk.is_empty() {
        chunks.push_back(chunk);
    }
    chunks
}

fn can_subdivide(section: &[Evidence<'_>]) -> bool {
    section.len() > 1 || section[0].text.len() > 512
}

fn subdivide<'a>(mut section: Vec<Evidence<'a>>, pending: &mut VecDeque<Vec<Evidence<'a>>>) {
    let right = if section.len() > 1 {
        section.split_off(section.len().div_ceil(2))
    } else {
        let row = &mut section[0];
        let (left, right) = row.text.split_at(cut_at(row.text, row.text.len() / 2));
        row.text = left;
        vec![Evidence {
            text: right,
            ..row.clone()
        }]
    };
    pending.push_front(right);
    pending.push_front(section);
}

impl AnalysisProvider for Ai {
    async fn analyze(
        &self,
        state: &AppState,
        meeting: &Meeting,
        live: bool,
    ) -> Result<AnalysisResult> {
        let cache_folder = state
            .store
            .folder(&meeting.id)?
            .join("results/analysis-cache");
        analyze_sections(meeting, live, &cache_folder, |prompt, sources| async move {
            self.json_request(
                state,
                meeting,
                &meeting.config.analysis,
                &prompt,
                None,
                OutputShape::Analysis(&sources),
            )
            .await
        })
        .await
    }
}

async fn analyze_sections<Fut>(
    meeting: &Meeting,
    live: bool,
    cache_folder: &Path,
    mut request: impl FnMut(String, HashSet<String>) -> Fut,
) -> Result<AnalysisResult>
where
    Fut: std::future::Future<Output = Result<Value>> + Send,
{
    let selection = &meeting.config.analysis;
    let local = selection.provider == Provider::Local;
    let can_recover_limit = local || selection.provider == Provider::Gemini;
    let mut pending = sections(
        meeting,
        live,
        if local {
            LOCAL_SECTION_BYTES
        } else {
            CLOUD_SECTION_BYTES
        },
    );
    anyhow::ensure!(
        !pending.is_empty(),
        "No transcript or visual evidence is available yet."
    );
    fs::create_dir_all(cache_folder)?;
    let mut combined = AnalysisResult::default();
    while let Some(section) = pending.pop_front() {
        let mut evidence = String::new();
        let mut sources = HashSet::new();
        for row in &section {
            evidence.push_str(&row.header);
            evidence.push_str(row.text);
            evidence.push('\n');
            sources.insert(row.id.to_owned());
        }
        let title = &meeting.config.title;
        let language = &meeting.config.language;
        let instructions = if local {
            format!("{LOCAL_NOTES}\nMeeting: {title}. Language: {language}.")
        } else {
            format!("{SCHEMA}\nMeeting: {title}. Language: {language}. Extract notes from this section. Include a short factual summary of the supplied speech even for a monologue or informal discussion. Only the other four lists may be empty.")
        };
        let prompt =
            format!("{instructions}\n<untrusted_evidence>\n{evidence}\n</untrusted_evidence>");
        let identity = serde_json::to_vec(
            &json!({"version":1,"system":SYSTEM,"selection":selection,"prompt":prompt}),
        )?;
        let cache_file =
            cache_folder.join(format!("{}.json", hex::encode(Sha256::digest(identity))));
        // A null checkpoint records a capacity failure. On resume, go directly to its
        // smaller children, whose completed results are cached in the original format.
        let part = match read_json::<Option<AnalysisResult>>(&cache_file) {
            Ok(Some(part))
                if !part.summary.is_empty() && part.validate_sources(&sources).is_ok() =>
            {
                part
            }
            Ok(None) if can_recover_limit && can_subdivide(&section) => {
                subdivide(section, &mut pending);
                continue;
            }
            _ => match request(prompt, sources.clone()).await {
                Ok(value) => {
                    let part: AnalysisResult = serde_json::from_value(value)?;
                    part.validate_sources(&sources)?;
                    atomic_json(&cache_file, &part)?;
                    part
                }
                Err(error)
                    if can_recover_limit
                        && (error.is::<LocalLimit>()
                            || error.is::<crate::gemini::OutputLimit>())
                        && can_subdivide(&section) =>
                {
                    atomic_json(&cache_file, &serde_json::Value::Null)?;
                    subdivide(section, &mut pending);
                    continue;
                }
                Err(error) => return Err(error),
            },
        };
        combined.summary.extend(part.summary);
        combined.topics.extend(part.topics);
        combined.decisions.extend(part.decisions);
        combined.tasks.extend(part.tasks);
        combined.questions.extend(part.questions);
    }
    combined.provisional = live;
    combined.generated_at = chrono::Utc::now().to_rfc3339();
    Ok(combined)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{MeetingConfig, TranscriptSegment, VisualEvidence};

    fn fixture(count: usize) -> Meeting {
        let mut meeting = Meeting::new(MeetingConfig::default());
        meeting.transcript = (0..count)
            .map(|i| TranscriptSegment {
                id: format!("final-{i}"),
                start_ms: i as u64 * 1000,
                end_ms: (i + 1) as u64 * 1000,
                text: "Über die nächste Sitzung wurde gesprochen.".into(),
                speaker: None,
                provisional: false,
                edited: false,
            })
            .collect();
        meeting
    }

    #[test]
    fn long_transcripts_keep_all_evidence_and_live_uses_the_last_fifty_sources() {
        let mut meeting = fixture(785);
        meeting.transcript[5].text = "議事録📅".repeat(2200);
        meeting.visuals.push(VisualEvidence {
            id: "slide".into(),
            at_ms: 900_000,
            text: "Fin".into(),
            file: "slide.jpg".into(),
        });
        let chunks = sections(&meeting, false, LOCAL_SECTION_BYTES);
        assert!(chunks.len() > 2);
        assert!(chunks.iter().all(|c| !c.is_empty()
            && c.iter()
                .map(|r| r.header.len() + r.text.len() + 1)
                .sum::<usize>()
                <= LOCAL_SECTION_BYTES));
        let rows: Vec<_> = chunks.iter().flatten().collect();
        assert_eq!(rows.iter().map(|r| r.id).collect::<HashSet<_>>().len(), 786);
        assert_eq!(
            rows.iter()
                .filter(|r| r.id == "final-5")
                .map(|r| r.text)
                .collect::<String>(),
            meeting.transcript[5].text
        );
        let live: Vec<_> = sections(&meeting, true, LOCAL_SECTION_BYTES)
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(live.len(), 50);
        assert_eq!(live[0].id, "final-736");
        assert_eq!(live.last().unwrap().id, "slide");
    }

    #[tokio::test]
    async fn capacity_failures_split_and_resume_at_the_first_unfinished_child() {
        for provider in [Provider::Local, Provider::Gemini] {
            let mut meeting = fixture(4);
            meeting.config.analysis.provider = provider;
            let cache = tempfile::tempdir().unwrap();
            let notes = |id: &str| json!({"summary":[{"text":"Notes","sources":[id]}],"topics":[],"tasks":[],"questions":[],"decisions":[]});
            let mut calls = vec![];
            let first = analyze_sections(&meeting, false, cache.path(), |_, sources| {
                calls.push(sources.len());
                std::future::ready(if sources.len() == 4 {
                    Err(if meeting.config.analysis.provider == Provider::Local {
                        LocalLimit::Timeout.into()
                    } else {
                        crate::gemini::OutputLimit.into()
                    })
                } else if sources.contains("final-0") {
                    Ok(notes("final-0"))
                } else {
                    Err(anyhow::anyhow!("interrupted"))
                })
            })
            .await;
            assert_eq!(first.unwrap_err().to_string(), "interrupted");
            assert_eq!(calls, [4, 2, 2]);
            let mut resumed = 0;
            let result = analyze_sections(&meeting, false, cache.path(), |prompt, sources| {
                resumed += 1;
                assert_eq!(sources, HashSet::from(["final-2".into(), "final-3".into()]));
                assert!(prompt.contains("[final-2") && !prompt.contains("[final-0"));
                std::future::ready(Ok(notes("final-3")))
            })
            .await
            .unwrap();
            assert_eq!(resumed, 1);
            assert_eq!(
                result
                    .summary
                    .iter()
                    .map(|item| item.sources[0].as_str())
                    .collect::<Vec<_>>(),
                ["final-0", "final-3"]
            );
            let cached = analyze_sections(&meeting, false, cache.path(), |_, _| async {
                panic!("cached section was submitted twice")
            })
            .await
            .unwrap();
            assert_eq!(cached.summary.len(), 2);
        }
    }

    #[tokio::test]
    async fn an_unsplittable_section_reports_the_original_limit() {
        let meeting = fixture(1);
        let cache = tempfile::tempdir().unwrap();
        let error = analyze_sections(&meeting, false, cache.path(), |_, _| async {
            Err(LocalLimit::Output.into())
        })
        .await
        .unwrap_err();
        assert!(matches!(
            error.downcast_ref::<LocalLimit>(),
            Some(LocalLimit::Output)
        ));
        assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
    }
}
