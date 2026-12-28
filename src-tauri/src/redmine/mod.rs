use crate::models::*;
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

#[derive(Clone)]
pub struct RedmineClient {
    http: Client,
    base_url: String,
    api_key: String,
}

impl RedmineClient {
    pub fn new(base_url: &str, api_key: &str) -> Result<Self, String> {
        let http = Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| format!("Failed to create HTTP client: {e}"))?;
        Ok(Self {
            http,
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key: api_key.trim().to_string(),
        })
    }

    async fn get_json(&self, path: &str) -> Result<Value, String> {
        let url = format!("{}{}", self.base_url, path);
        let resp = self
            .http
            .get(&url)
            .header("X-Redmine-API-Key", &self.api_key)
            .header("Content-Type", "application/json")
            .send()
            .await
            .map_err(|e| format!("Redmine request failed: {e}"))?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(format!("Redmine HTTP {status}: {}", truncate(&text, 300)));
        }
        serde_json::from_str(&text).map_err(|e| format!("Invalid JSON from Redmine: {e}"))
    }

    async fn post_json(&self, path: &str, body: &Value) -> Result<(u16, Value), String> {
        let url = format!("{}{}", self.base_url, path);
        let resp = self
            .http
            .post(&url)
            .header("X-Redmine-API-Key", &self.api_key)
            .header("Content-Type", "application/json")
            .json(body)
            .send()
            .await
            .map_err(|e| format!("Redmine request failed: {e}"))?;
        let status = resp.status().as_u16();
        let text = resp.text().await.unwrap_or_default();
        // An empty body is only a success when the status says so.
        let value = if text.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(&text).unwrap_or(json!({ "raw": text }))
        };
        if !(200..300).contains(&status) {
            return Err(format_redmine_error(status, &value, &text));
        }
        Ok((status, value))
    }

    async fn put_json(&self, path: &str, body: &Value) -> Result<(u16, Value), String> {
        let url = format!("{}{}", self.base_url, path);
        let resp = self
            .http
            .put(&url)
            .header("X-Redmine-API-Key", &self.api_key)
            .header("Content-Type", "application/json")
            .json(body)
            .send()
            .await
            .map_err(|e| format!("Redmine request failed: {e}"))?;
        let status = resp.status().as_u16();
        let text = resp.text().await.unwrap_or_default();
        // An empty body is only a success when the status says so.
        let value = if text.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(&text).unwrap_or(json!({ "raw": text }))
        };
        if !(200..300).contains(&status) {
            return Err(format_redmine_error(status, &value, &text));
        }
        Ok((status, value))
    }

    pub async fn test_connection(&self) -> ConnectionTestResult {
        match self.get_json("/users/current.json").await {
            Ok(v) => ConnectionTestResult {
                ok: true,
                user_name: v["user"]["firstname"]
                    .as_str()
                    .zip(v["user"]["lastname"].as_str())
                    .map(|(f, l)| format!("{f} {l}")),
                user_login: v["user"]["login"].as_str().map(|s| s.to_string()),
                error: None,
            },
            Err(e) => ConnectionTestResult {
                ok: false,
                user_name: None,
                user_login: None,
                error: Some(e),
            },
        }
    }

    pub async fn list_projects(&self) -> Result<Vec<RedmineProject>, String> {
        let mut offset = 0;
        let limit = 100;
        let mut all = Vec::new();
        loop {
            let v = self
                .get_json(&format!("/projects.json?limit={limit}&offset={offset}"))
                .await?;
            let projects = v["projects"].as_array().cloned().unwrap_or_default();
            let count = projects.len();
            for p in projects {
                all.push(RedmineProject {
                    id: p["id"].as_i64().unwrap_or(0),
                    name: p["name"].as_str().unwrap_or("").to_string(),
                    identifier: p["identifier"].as_str().unwrap_or("").to_string(),
                });
            }
            let total = v["total_count"].as_u64().unwrap_or(all.len() as u64) as usize;
            offset += count;
            if offset >= total || count == 0 {
                break;
            }
        }
        Ok(all)
    }

    pub async fn search_issues(
        &self,
        project_id: Option<i64>,
        query: &str,
    ) -> Result<Vec<RedmineIssue>, String> {
        let mut params = vec![
            "status_id=*".to_string(),
            "limit=100".to_string(),
            "offset=0".to_string(),
            "sort=updated_on:desc".to_string(),
        ];
        if let Some(pid) = project_id {
            params.push(format!("project_id={pid}"));
        }
        let q = query.trim();
        if !q.is_empty() {
            // Subject contains filter: subject=~query
            params.push(format!("subject=~{}", urlencoding::encode(q)));
        }
        let path = format!("/issues.json?{}", params.join("&"));
        let v = self.get_json(&path).await?;
        let mut issues = Vec::new();
        for i in v["issues"].as_array().cloned().unwrap_or_default() {
            issues.push(map_issue(&i));
        }
        // Also try numeric ID lookup.
        if let Ok(id) = q.parse::<i64>() {
            if let Ok(issue) = self.get_issue(id).await {
                if !issues.iter().any(|x| x.id == issue.id) {
                    issues.insert(0, issue);
                }
            }
        }
        Ok(issues)
    }

    pub async fn get_issue(&self, id: i64) -> Result<RedmineIssue, String> {
        let v = self.get_json(&format!("/issues/{id}.json")).await?;
        Ok(map_issue(&v["issue"]))
    }

    /// Titles by issue id. Time entries from Redmine only carry the issue id.
    pub async fn issue_subjects(&self, ids: &[i64]) -> Result<HashMap<i64, String>, String> {
        let mut subjects = HashMap::new();
        for chunk in ids.chunks(100) {
            let list = chunk
                .iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(",");
            let v = self
                .get_json(&format!(
                    "/issues.json?issue_id={list}&status_id=*&limit=100"
                ))
                .await?;
            for i in v["issues"].as_array().into_iter().flatten() {
                let issue = map_issue(i);
                subjects.insert(issue.id, issue.subject);
            }
        }
        Ok(subjects)
    }

    pub async fn list_activities(&self) -> Result<Vec<RedmineActivity>, String> {
        let v = self
            .get_json("/enumerations/time_entry_activities.json")
            .await?;
        let mut activities = Vec::new();
        for a in v["time_entry_activities"]
            .as_array()
            .cloned()
            .unwrap_or_default()
        {
            activities.push(RedmineActivity {
                id: a["id"].as_i64().unwrap_or(0),
                name: a["name"].as_str().unwrap_or("").to_string(),
                is_default: a["is_default"].as_bool().unwrap_or(false),
            });
        }
        Ok(activities)
    }

    pub async fn list_time_entries(
        &self,
        from: &str,
        to: &str,
        user_id: Option<&str>,
    ) -> Result<Vec<RedmineTimeEntry>, String> {
        let mut offset = 0;
        let limit = 100;
        let user = user_id.unwrap_or("me");
        let mut all = Vec::new();
        loop {
            let path = format!(
                "/time_entries.json?user_id={user}&from={from}&to={to}&limit={limit}&offset={offset}"
            );
            let v = self.get_json(&path).await?;
            let entries = v["time_entries"].as_array().cloned().unwrap_or_default();
            let count = entries.len();
            for e in entries {
                all.push(RedmineTimeEntry {
                    id: e["id"].as_i64().unwrap_or(0),
                    project_id: e["project"]["id"].as_i64().unwrap_or(0),
                    project_name: e["project"]["name"].as_str().unwrap_or("").to_string(),
                    issue_id: e["issue"]["id"].as_i64(),
                    activity_id: e["activity"]["id"].as_i64(),
                    activity_name: e["activity"]["name"].as_str().map(|s| s.to_string()),
                    hours: e["hours"].as_f64().unwrap_or(0.0),
                    comments: e["comments"].as_str().map(|s| s.to_string()),
                    spent_on: e["spent_on"].as_str().unwrap_or("").to_string(),
                    updated_on: e["updated_on"].as_str().map(|s| s.to_string()),
                    user_id: e["user"]["id"].as_i64(),
                });
            }
            let total = v["total_count"].as_u64().unwrap_or(all.len() as u64) as usize;
            offset += count;
            if offset >= total || count == 0 {
                break;
            }
        }
        Ok(all)
    }

    pub async fn get_time_entry(&self, id: i64) -> Result<RedmineTimeEntry, String> {
        let v = self.get_json(&format!("/time_entries/{id}.json")).await?;
        let e = &v["time_entry"];
        Ok(RedmineTimeEntry {
            id: e["id"].as_i64().unwrap_or(0),
            project_id: e["project"]["id"].as_i64().unwrap_or(0),
            project_name: e["project"]["name"].as_str().unwrap_or("").to_string(),
            issue_id: e["issue"]["id"].as_i64(),
            activity_id: e["activity"]["id"].as_i64(),
            activity_name: e["activity"]["name"].as_str().map(|s| s.to_string()),
            hours: e["hours"].as_f64().unwrap_or(0.0),
            comments: e["comments"].as_str().map(|s| s.to_string()),
            spent_on: e["spent_on"].as_str().unwrap_or("").to_string(),
            updated_on: e["updated_on"].as_str().map(|s| s.to_string()),
            user_id: e["user"]["id"].as_i64(),
        })
    }

    pub async fn create_issue(
        &self,
        project_id: i64,
        subject: &str,
        description: Option<&str>,
    ) -> Result<RedmineIssue, String> {
        let body = json!({
            "issue": {
                "project_id": project_id,
                "subject": subject,
                "description": description.unwrap_or(""),
            }
        });
        let (_, v) = self.post_json("/issues.json", &body).await?;
        Ok(map_issue(&v["issue"]))
    }

    /// None when Redmine accepted the entry but its reply did not include it.
    pub async fn create_time_entry(
        &self,
        payload: &Value,
    ) -> Result<Option<RedmineTimeEntry>, String> {
        let (_, v) = self.post_json("/time_entries.json", payload).await?;
        let e = &v["time_entry"];
        let Some(id) = e["id"].as_i64().filter(|id| *id > 0) else {
            return Ok(None);
        };
        Ok(Some(RedmineTimeEntry {
            id,
            project_id: e["project"]["id"].as_i64().unwrap_or(0),
            project_name: e["project"]["name"].as_str().unwrap_or("").to_string(),
            issue_id: e["issue"]["id"].as_i64(),
            activity_id: e["activity"]["id"].as_i64(),
            activity_name: e["activity"]["name"].as_str().map(|s| s.to_string()),
            hours: e["hours"].as_f64().unwrap_or(0.0),
            comments: e["comments"].as_str().map(|s| s.to_string()),
            spent_on: e["spent_on"].as_str().unwrap_or("").to_string(),
            updated_on: e["updated_on"].as_str().map(|s| s.to_string()),
            user_id: e["user"]["id"].as_i64(),
        }))
    }

    pub async fn update_time_entry(&self, id: i64, payload: &Value) -> Result<(), String> {
        self.put_json(&format!("/time_entries/{id}.json"), payload)
            .await?;
        Ok(())
    }
}

fn map_issue(i: &Value) -> RedmineIssue {
    RedmineIssue {
        id: i["id"].as_i64().unwrap_or(0),
        project_id: i["project"]["id"].as_i64().unwrap_or(0),
        project_name: i["project"]["name"].as_str().unwrap_or("").to_string(),
        subject: i["subject"].as_str().unwrap_or("").to_string(),
        tracker_name: i["tracker"]["name"].as_str().map(|s| s.to_string()),
        status_name: i["status"]["name"].as_str().map(|s| s.to_string()),
    }
}

fn format_redmine_error(status: u16, value: &Value, text: &str) -> String {
    if let Some(errors) = value["errors"].as_array() {
        let joined = errors
            .iter()
            .filter_map(|e| e.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        if !joined.is_empty() {
            return format!("Redmine HTTP {status}: {joined}");
        }
    }
    format!("Redmine HTTP {status}: {}", truncate(text, 300))
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}...", s.chars().take(max).collect::<String>())
    }
}
