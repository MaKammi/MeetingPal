use crate::domain::*;
use anyhow::Result;
use lopdf::{
    content::{Content, Operation},
    dictionary, Document, Object, Stream,
};
use std::{collections::BTreeMap, path::Path};

pub fn timestamp(ms: u64, separator: char) -> String {
    format!(
        "{:02}:{:02}:{:02}{separator}{:03}",
        ms / 3_600_000,
        (ms / 60_000) % 60,
        (ms / 1000) % 60,
        ms % 1000
    )
}
pub fn subtitles(meeting: &Meeting, vtt: bool) -> String {
    let mut out = if vtt {
        "WEBVTT\n\n".into()
    } else {
        String::new()
    };
    for (i, s) in meeting
        .transcript
        .iter()
        .filter(|s| s.end_ms > s.start_ms && !s.text.trim().is_empty())
        .enumerate()
    {
        let separator = if vtt { '.' } else { ',' };
        let text = s.text.replace("-->", "→").replace(['\r', '\n'], " ");
        out.push_str(&format!(
            "{}\n{} --> {}\n{}{}\n\n",
            i + 1,
            timestamp(s.start_ms, separator),
            timestamp(s.end_ms, separator),
            s.speaker
                .as_ref()
                .map(|s| format!("{s}: "))
                .unwrap_or_default(),
            text
        ));
    }
    out
}
pub fn markdown(meeting: &Meeting) -> String {
    report(meeting, true)
}
fn anchor(id: &str) -> String {
    format!("source-{}", hex::encode(id.as_bytes()))
}
fn source_label(meeting: &Meeting, id: &str) -> String {
    if let Some(s) = meeting.transcript.iter().find(|s| s.id == id) {
        timestamp(s.start_ms, '.')
    } else if let Some(v) = meeting.visuals.iter().find(|v| v.id == id) {
        format!("Video {}", timestamp(v.at_ms, '.'))
    } else {
        id.to_owned()
    }
}
fn report(meeting: &Meeting, links: bool) -> String {
    report_content(meeting, links, true)
}
fn report_content(meeting: &Meeting, markup: bool, include_sources: bool) -> String {
    let links = markup && include_sources;
    let de = meeting.config.language == "de";
    let created = chrono::DateTime::parse_from_rfc3339(&meeting.created_at)
        .map(|date| date.format("%Y-%m-%d %H:%M %:z").to_string())
        .unwrap_or_else(|_| meeting.created_at.clone());
    let mut out = format!(
        "# {}\n\n{} · {}\n\n",
        meeting.config.title,
        created,
        timestamp(meeting.duration_ms, '.')
    );
    if let Some(run) = meeting
        .runs
        .iter()
        .find(|r| Some(&r.id) == meeting.selected_run_id.as_ref())
    {
        out.push_str(&format!(
            "{} · v{} · {} / {} · {}\n\n",
            if de || run.template.name_en.is_empty() {
                &run.template.name
            } else {
                &run.template.name_en
            },
            run.template.version,
            run.options.analysis.provider.key(),
            run.options.analysis.model,
            run.created_at
        ));
    }
    if let Some(a) = &meeting.analysis {
        let legacy = [
            (if de { "Zusammenfassung" } else { "Summary" }, &a.summary),
            (if de { "Themen" } else { "Topics" }, &a.topics),
            (
                if de { "Entscheidungen" } else { "Decisions" },
                &a.decisions,
            ),
            (if de { "Aufgaben" } else { "Tasks" }, &a.tasks),
            (
                if de {
                    "Offene Fragen"
                } else {
                    "Open questions"
                },
                &a.questions,
            ),
        ];
        let sections: Vec<_> = if a.sections.is_empty() {
            legacy
                .iter()
                .map(|(title, items)| (*title, *items, crate::templates::SectionKind::Bullets))
                .collect()
        } else {
            a.sections
                .iter()
                .map(|s| (s.title.as_str(), &s.items, s.kind.clone()))
                .collect()
        };
        for (title, items, kind) in sections {
            if items.is_empty() {
                continue;
            }
            out.push_str(&format!("## {title}\n\n"));
            let table = markup && kind == crate::templates::SectionKind::Tasks;
            if table {
                out.push_str(if de {
                    "| Aufgabe | Verantwortlich | Termin | Quellen |\n| --- | --- | --- | --- |\n"
                } else {
                    "| Task | Owner | Due | Sources |\n| --- | --- | --- | --- |\n"
                });
            }
            for item in items {
                let references = item
                    .sources
                    .iter()
                    .map(|id| {
                        let label = source_label(meeting, id);
                        if links {
                            format!("[{label}](#{})", anchor(id))
                        } else {
                            label
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                if table {
                    let cell = |text: &str| text.replace('|', "\\|").replace(['\n', '\r'], " ");
                    out.push_str(&format!(
                        "| {} | {} | {} | {} |\n",
                        cell(&item.text),
                        cell(item.owner.as_deref().unwrap_or("—")),
                        cell(item.due_date.as_deref().unwrap_or("—")),
                        references
                    ));
                    continue;
                }
                if let Some(title) = &item.title {
                    out.push_str(&format!("{}{title}\n\n", if markup { "### " } else { "" }));
                }
                if let Some(status) = &item.decision_status {
                    let label = match (status, de) {
                        (DecisionStatus::Accepted, true) => "Beschlossen",
                        (DecisionStatus::Accepted, false) => "Agreed",
                        (DecisionStatus::Conditional, true) => "Bedingte Zustimmung",
                        (DecisionStatus::Conditional, false) => "Conditional agreement",
                        (DecisionStatus::Proposed, true) => "Vorschlag",
                        (DecisionStatus::Proposed, false) => "Proposed",
                        (DecisionStatus::Pending, true) => "Ausstehend",
                        (DecisionStatus::Pending, false) => "Pending",
                    };
                    out.push_str(&format!("Status: {label}\n\n"));
                }
                out.push_str(&format!(
                    "{}{}{}{} ({})\n\n",
                    if kind == crate::templates::SectionKind::Paragraphs {
                        ""
                    } else {
                        "- "
                    },
                    item.text,
                    item.owner
                        .as_ref()
                        .map(|s| format!(" — {s}"))
                        .unwrap_or_default(),
                    item.due_date
                        .as_ref()
                        .map(|s| format!(" · {s}"))
                        .unwrap_or_default(),
                    references
                ));
                for (label, detail) in item
                    .rationale
                    .iter()
                    .map(|d| (if de { "Begründung" } else { "Rationale" }, d))
                    .chain(
                        item.conditions
                            .iter()
                            .map(|d| (if de { "Bedingung" } else { "Condition" }, d)),
                    )
                    .chain(
                        item.alternatives
                            .iter()
                            .map(|d| (if de { "Alternative" } else { "Alternative" }, d)),
                    )
                {
                    let refs = detail
                        .sources
                        .iter()
                        .map(|id| {
                            let label = source_label(meeting, id);
                            if links {
                                format!("[{label}](#{})", anchor(id))
                            } else {
                                label
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    out.push_str(&format!("{label}: {} ({refs})\n\n", detail.text));
                }
            }
            out.push('\n');
        }
    }
    if !include_sources {
        return out;
    }
    out.push_str(&format!(
        "## {}\n\n{}\n\n## {}\n\n",
        if de { "Notizen" } else { "Notes" },
        meeting.notes,
        if de { "Transkript" } else { "Transcript" }
    ));
    for s in &meeting.transcript {
        if links {
            out.push_str(&format!("<a id=\"{}\"></a>\n\n", anchor(&s.id)));
        }
        out.push_str(&format!(
            "### {} · {}\n\n{}\n\nSource: {}\n\n",
            timestamp(s.start_ms, '.'),
            s.speaker.as_deref().unwrap_or("Speaker"),
            s.text,
            s.id
        ));
    }
    if !meeting.visuals.is_empty() {
        out.push_str(if de {
            "## Videobelege\n\n"
        } else {
            "## Visual evidence\n\n"
        });
        for v in &meeting.visuals {
            if links {
                out.push_str(&format!("<a id=\"{}\"></a>\n\n", anchor(&v.id)));
            }
            out.push_str(&format!(
                "### Video {}\n\n{}\n\nSource: {}\n\n",
                timestamp(v.at_ms, '.'),
                v.text,
                v.id
            ));
        }
    }
    if !meeting.markers.is_empty() {
        out.push_str(if de {
            "## Zeitmarken\n\n"
        } else {
            "## Bookmarks\n\n"
        });
        for marker in &meeting.markers {
            out.push_str(&format!(
                "- {} — {}\n",
                timestamp(marker.at_ms, '.'),
                marker.text
            ));
        }
    }
    out
}
pub fn export(meeting: &Meeting, path: &Path, format: &str) -> Result<()> {
    export_options(meeting, path, format, true)
}
pub fn export_options(
    meeting: &Meeting,
    path: &Path,
    format: &str,
    include_sources: bool,
) -> Result<()> {
    match format {
        "json" => std::fs::write(path, serde_json::to_vec_pretty(meeting)?)?,
        "md" => std::fs::write(path, report_content(meeting, true, include_sources))?,
        "srt" | "vtt" => std::fs::write(path, subtitles(meeting, format == "vtt"))?,
        "pdf" => pdf_content(meeting, path, include_sources)?,
        _ => anyhow::bail!("Unsupported export format"),
    }
    Ok(())
}
#[cfg(test)]
fn pdf(meeting: &Meeting, path: &Path) -> Result<()> {
    pdf_content(meeting, path, true)
}
fn pdf_content(meeting: &Meeting, path: &Path, include_sources: bool) -> Result<()> {
    let bytes = include_bytes!("../../resources/NotoSans-Regular.ttf");
    let face =
        ttf_parser::Face::parse(bytes, 0).map_err(|_| anyhow::anyhow!("Invalid PDF font"))?;
    let text = report_content(meeting, false, include_sources);
    let mut chars = BTreeMap::<u16, char>::new();
    let mut lines = vec![];
    for raw in text.lines() {
        let size = if raw.starts_with("# ") {
            17.0
        } else if raw.starts_with("## ") {
            12.0
        } else if raw.starts_with("### ") {
            10.5
        } else {
            10.0
        };
        let original = raw.trim_start_matches('#').trim();
        let mut line = String::new();
        let mut width = 0.0f32;
        for word in original.split_whitespace() {
            let w: f32 = word
                .chars()
                .map(|c| {
                    face.glyph_index(c)
                        .and_then(|g| face.glyph_hor_advance(g))
                        .unwrap_or(500) as f32
                        / face.units_per_em() as f32
                        * size
                })
                .sum::<f32>()
                + 3.0;
            if w > 490.0 {
                if !line.is_empty() {
                    lines.push((line, size));
                    line = String::new();
                    width = 0.0;
                }
                for c in word.chars() {
                    let advance = face
                        .glyph_index(c)
                        .and_then(|g| face.glyph_hor_advance(g))
                        .unwrap_or(500) as f32
                        / face.units_per_em() as f32
                        * size;
                    if width + advance > 490.0 && !line.is_empty() {
                        lines.push((line, size));
                        line = String::new();
                        width = 0.0;
                    }
                    line.push(c);
                    width += advance;
                }
                continue;
            }
            if width + w > 490.0 && !line.is_empty() {
                lines.push((line, size));
                line = String::new();
                width = 0.0;
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
            width += w;
        }
        lines.push((line, size));
    }
    for (line, _) in &lines {
        for c in line.chars() {
            if let Some(g) = face.glyph_index(c) {
                chars.entry(g.0).or_insert(c);
            }
        }
    }
    for c in "MeetingPal | 0123456789/".chars() {
        if let Some(g) = face.glyph_index(c) {
            chars.entry(g.0).or_insert(c);
        }
    }
    let mut paginated = vec![Vec::<(String, f32)>::new()];
    let mut used = 0.0f32;
    for (line, size) in lines {
        let height = if line.is_empty() { 7.0 } else { size + 5.0 };
        let keep = if size > 10.0 { 70.0 } else { 0.0 };
        if used + height + keep > 730.0 && !paginated.last().unwrap().is_empty() {
            paginated.push(vec![]);
            used = 0.0;
        }
        if used == 0.0 && line.is_empty() {
            continue;
        }
        used += height;
        paginated.last_mut().unwrap().push((line, size));
    }
    let mut doc = Document::with_version("1.7");
    let pages = doc.new_object_id();
    let font_file = doc.add_object(Stream::new(
        dictionary! {"Length1"=>bytes.len() as i64},
        bytes.to_vec(),
    ));
    let descriptor=doc.add_object(dictionary!{"Type"=>"FontDescriptor","FontName"=>"NotoSans","Flags"=>32,"FontBBox"=>vec![(-700).into(),(-400).into(),(2800).into(),(1200).into()],"ItalicAngle"=>0,"Ascent"=>1069,"Descent"=>-293,"CapHeight"=>714,"StemV"=>80,"FontFile2"=>font_file});
    let mut widths = vec![];
    for id in chars.keys() {
        widths.push(Object::Integer(*id as i64));
        widths.push(Object::Array(vec![Object::Integer(
            face.glyph_hor_advance(ttf_parser::GlyphId(*id))
                .unwrap_or(500) as i64
                * 1000
                / face.units_per_em() as i64,
        )]));
    }
    let cid=doc.add_object(dictionary!{"Type"=>"Font","Subtype"=>"CIDFontType2","BaseFont"=>"NotoSans","CIDSystemInfo"=>dictionary!{"Registry"=>Object::string_literal("Adobe"),"Ordering"=>Object::string_literal("Identity"),"Supplement"=>0},"FontDescriptor"=>descriptor,"DW"=>1000,"W"=>widths,"CIDToGIDMap"=>"Identity"});
    let mut cmap=String::from("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n");
    let mappings: Vec<_> = chars.iter().collect();
    for chunk in mappings.chunks(100) {
        cmap.push_str(&format!("{} beginbfchar\n", chunk.len()));
        for (id, c) in chunk {
            let mut units = [0u16; 2];
            let encoded = c.encode_utf16(&mut units);
            cmap.push_str(&format!(
                "<{id:04X}> <{}>\n",
                encoded
                    .iter()
                    .map(|v| format!("{v:04X}"))
                    .collect::<String>()
            ));
        }
        cmap.push_str("endbfchar\n");
    }
    cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend");
    let unicode = doc.add_object(Stream::new(dictionary! {}, cmap.into_bytes()));
    let font=doc.add_object(dictionary!{"Type"=>"Font","Subtype"=>"Type0","BaseFont"=>"NotoSans","Encoding"=>"Identity-H","DescendantFonts"=>vec![Object::Reference(cid)],"ToUnicode"=>unicode});
    let mut kids = vec![];
    let page_count = paginated.len();
    for (page_index, chunk) in paginated.iter().enumerate() {
        let mut operations = vec![Operation::new("BT", vec![])];
        let mut y = 790.0f32;
        for (line, size) in chunk {
            operations.push(Operation::new(
                "Tf",
                vec![Object::Name(b"F1".to_vec()), (*size).into()],
            ));
            operations.push(Operation::new(
                "Tm",
                vec![1.into(), 0.into(), 0.into(), 1.into(), 50.into(), y.into()],
            ));
            let glyphs: Vec<u8> = line
                .chars()
                .flat_map(|c| {
                    face.glyph_index(c)
                        .unwrap_or(ttf_parser::GlyphId(0))
                        .0
                        .to_be_bytes()
                })
                .collect();
            operations.push(Operation::new(
                "Tj",
                vec![Object::String(glyphs, lopdf::StringFormat::Hexadecimal)],
            ));
            y -= if line.is_empty() { 7.0 } else { size + 5.0 };
        }
        let footer = format!("MeetingPal | {} / {page_count}", page_index + 1);
        let glyphs: Vec<u8> = footer
            .chars()
            .flat_map(|c| {
                face.glyph_index(c)
                    .unwrap_or(ttf_parser::GlyphId(0))
                    .0
                    .to_be_bytes()
            })
            .collect();
        operations.push(Operation::new(
            "Tf",
            vec![Object::Name(b"F1".to_vec()), 8.into()],
        ));
        operations.push(Operation::new(
            "Tm",
            vec![1.into(), 0.into(), 0.into(), 1.into(), 50.into(), 35.into()],
        ));
        operations.push(Operation::new(
            "Tj",
            vec![Object::String(glyphs, lopdf::StringFormat::Hexadecimal)],
        ));
        operations.push(Operation::new("ET", vec![]));
        let content = doc.add_object(Stream::new(
            dictionary! {},
            Content { operations }.encode()?,
        ));
        let page=doc.add_object(dictionary!{"Type"=>"Page","Parent"=>pages,"MediaBox"=>vec![0.into(),0.into(),595.into(),842.into()],"Resources"=>dictionary!{"Font"=>dictionary!{"F1"=>font}},"Contents"=>content,"Tabs"=>"S"});
        kids.push(Object::Reference(page));
    }
    let count = kids.len() as i64;
    doc.objects.insert(
        pages,
        Object::Dictionary(dictionary! {"Type"=>"Pages","Kids"=>kids,"Count"=>count}),
    );
    let catalog = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
    doc.trailer.set("Root", catalog);
    doc.compress();
    doc.save(path)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_report_exports_keep_structure_and_optional_source_appendix() {
        let mut m = Meeting::new(MeetingConfig {
            language: "de".into(),
            ..Default::default()
        });
        m.transcript.push(TranscriptSegment {
            id: "s1".into(),
            start_ms: 60000,
            end_ms: 65000,
            text: "Original supporting words".into(),
            speaker: None,
            provisional: false,
            edited: false,
        });
        m.analysis = Some(AnalysisResult {
            sections: vec![
                ReportSection {
                    id: "risk".into(),
                    title: "Risiken".into(),
                    kind: crate::templates::SectionKind::Paragraphs,
                    items: vec![EvidenceItem {
                        text: "Supported risk".into(),
                        sources: vec!["s1".into()],
                        ..Default::default()
                    }],
                },
                ReportSection {
                    id: "tasks".into(),
                    title: "Maßnahmen".into(),
                    kind: crate::templates::SectionKind::Tasks,
                    items: vec![EvidenceItem {
                        text: "Review | security".into(),
                        sources: vec!["s1".into()],
                        owner: Some("Alex".into()),
                        due_date: None,
                        ..Default::default()
                    }],
                },
            ],
            ..Default::default()
        });
        let brief = report_content(&m, true, false);
        assert!(brief.contains("## Risiken"));
        assert!(brief.contains("| Review \\| security | Alex | — | 00:01:00.000 |"));
        assert!(!brief.contains("Original supporting words"));
        assert!(!brief.contains("(#source-"));
        let full = report_content(&m, true, true);
        assert!(full.contains("Original supporting words"));
        assert!(full.contains(&format!("id=\"{}\"", anchor("s1"))));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("report.pdf");
        export_options(&m, &path, "pdf", false).unwrap();
        assert_eq!(Document::load(path).unwrap().get_pages().len(), 1);
    }
    #[test]
    fn subtitle_timestamps_cover_long_meetings() {
        assert_eq!(timestamp(3_661_042, ','), "01:01:01,042");
    }
    #[test]
    fn exports_include_resolvable_visual_sources() {
        let mut m = Meeting::new(MeetingConfig::default());
        m.visuals.push(VisualEvidence {
            id: "frame-1".into(),
            at_ms: 15000,
            text: "Slide: next release in December".into(),
            file: "frame-1.jpg".into(),
        });
        m.analysis = Some(AnalysisResult {
            summary: vec![EvidenceItem {
                text: "Release planned".into(),
                sources: vec!["frame-1".into()],
                ..Default::default()
            }],
            ..Default::default()
        });
        let markdown = markdown(&m);
        assert!(markdown.contains(&format!("(#{}", anchor("frame-1"))));
        assert!(markdown.contains(&format!("id=\"{}\"", anchor("frame-1"))));
        assert!(markdown.contains("Slide: next release in December"));
        assert!(!report(&m, false).contains("<a id="));
    }
    #[test]
    fn pdf_is_valid_and_paginates() {
        let mut m = Meeting::new(MeetingConfig::default());
        m.config.title = "Prüfung – Übergabe".into();
        m.notes = "Überblick zur Qualität\n".repeat(120);
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("test.pdf");
        pdf(&m, &p).unwrap();
        let doc = Document::load(p).unwrap();
        assert!(doc.get_pages().len() >= 3);
    }
}
