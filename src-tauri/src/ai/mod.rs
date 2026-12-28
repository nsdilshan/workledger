use crate::config::secrets;
use crate::models::{AiSuggestionRequest, AiSuggestionResult};
use serde_json::json;

pub async fn suggest(
    base_url: &str,
    model: &str,
    req: AiSuggestionRequest,
) -> Result<AiSuggestionResult, String> {
    let api_key = secrets::get_ai_api_key().ok_or_else(|| {
        "AI API key not configured. Add it in Settings before enabling suggestions.".to_string()
    })?;

    let system = match req.kind.as_str() {
        "parse_worklog" => {
            "You help interpret loosely formatted work logs into structured tasks. Never invent hours. If hours are missing, leave them blank. Return plain text suggestions only."
        }
        "meeting_summary" => {
            "You write short timesheet descriptions from meeting titles. Do not invent attendance or hours. Keep under 200 characters."
        }
        "activity_type" => {
            "You suggest a Redmine time-entry activity name from a task description. Reply with one short activity name only."
        }
        "issue_match" => {
            "You suggest which issue reference might match a task description. Do not invent identifiers that are not present in the text."
        }
        _ => "You help with timesheet descriptions. Never invent working hours.",
    };

    let user = format!(
        "Kind: {}\nContext: {}\nText:\n{}",
        req.kind,
        req.context.unwrap_or_default(),
        req.text
    );

    let preview_prompt = format!("SYSTEM:\n{system}\n\nUSER:\n{user}");

    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let client = reqwest::Client::new();
    let resp = client
        .post(&url)
        .bearer_auth(api_key)
        .json(&json!({
            "model": model,
            "temperature": 0.2,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user}
            ]
        }))
        .send()
        .await
        .map_err(|e| format!("AI request failed: {e}"))?;

    if !resp.status().is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("AI provider error: {text}"));
    }
    let v: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let suggestion = v["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_string();
    if suggestion.is_empty() {
        return Err("AI returned an empty suggestion".into());
    }
    Ok(AiSuggestionResult {
        suggestion,
        preview_prompt,
    })
}

pub fn preview_prompt_only(req: &AiSuggestionRequest) -> String {
    format!(
        "Kind: {}\nContext: {}\nText:\n{}",
        req.kind,
        req.context.clone().unwrap_or_default(),
        req.text
    )
}
