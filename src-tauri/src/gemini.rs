use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

#[derive(Debug, thiserror::Error)]
#[error("Gemini reached its output limit before finishing its response.")]
pub struct OutputLimit;

/// Thinking shares the output allowance. Keep extraction tasks from spending it
/// all on reasoning, using only parameters supported by the selected model.
pub fn json_config(model: &str, max_output_tokens: u32) -> Value {
    let model = model.trim_start_matches("models/");
    let mut config = json!({
        "responseMimeType": "application/json",
        "maxOutputTokens": max_output_tokens
    });
    if model.split('-').any(|part| part == "transcribe") {
        return config;
    }
    if ["gemini-3-", "gemini-3.", "gemini-4-", "gemini-4."]
        .iter()
        .any(|prefix| model.starts_with(prefix))
    {
        config["thinkingConfig"] = json!({"thinkingLevel":"LOW"});
    } else if model.starts_with("gemini-2.5-") {
        config["thinkingConfig"] = json!({"thinkingBudget":1024});
    }
    config
}

pub fn response_parts(raw: &Value) -> Result<&[Value]> {
    let candidate = &raw["candidates"][0];
    let reason = candidate["finishReason"]
        .as_str()
        .or_else(|| raw["promptFeedback"]["blockReason"].as_str())
        .unwrap_or("MISSING");
    match reason {
        "STOP" => {}
        "MAX_TOKENS" => return Err(OutputLimit.into()),
        _ => bail!("Gemini did not return a complete response (finish reason: {reason})."),
    }
    candidate["content"]["parts"]
        .as_array()
        .map(Vec::as_slice)
        .context("Missing Gemini response content")
}

pub fn response_text(parts: &[Value]) -> String {
    parts
        .iter()
        .filter(|part| part["thought"] != true)
        .filter_map(|part| part["text"].as_str())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thinking_parameters_match_the_model_family() {
        for model in ["gemini-4-neon", "models/gemini-3.1-pro-preview"] {
            let config = json_config(model, 8192);
            assert_eq!(config["thinkingConfig"], json!({"thinkingLevel":"LOW"}));
            assert_eq!(config["maxOutputTokens"], 8192);
        }
        assert_eq!(
            json_config("gemini-2.5-pro", 8192)["thinkingConfig"],
            json!({"thinkingBudget":1024})
        );
        for model in ["gemini-2.0-flash", "gemini-3.5-transcribe", "custom-model"] {
            assert!(json_config(model, 8192).get("thinkingConfig").is_none());
        }
    }

    #[test]
    fn incomplete_and_blocked_responses_are_never_accepted_as_transcripts() {
        for reason in ["MAX_TOKENS", "SAFETY", "RECITATION", "OTHER"] {
            let raw = json!({"candidates":[{"finishReason":reason,
                "content":{"parts":[{"text":"{\"segments\":[]}"}]}}]});
            let error = response_parts(&raw).unwrap_err();
            assert_eq!(error.is::<OutputLimit>(), reason == "MAX_TOKENS");
        }
        let blocked = json!({"promptFeedback":{"blockReason":"SAFETY"}});
        assert!(response_parts(&blocked)
            .unwrap_err()
            .to_string()
            .contains("SAFETY"));
        assert!(response_parts(&json!({}))
            .unwrap_err()
            .to_string()
            .contains("MISSING"));
    }

    #[test]
    fn completed_text_joins_all_parts_and_excludes_thoughts() {
        let raw = json!({"candidates":[{"finishReason":"STOP","content":{"parts":[
            {"thought":true,"text":"private reasoning"},
            {"text":"{\"segments\":"},{"text":"[]}"}
        ]}}]});
        assert_eq!(
            response_text(response_parts(&raw).unwrap()),
            "{\"segments\":[]}"
        );
    }
}
