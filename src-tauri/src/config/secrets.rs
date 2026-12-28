use keyring::Entry;

const SERVICE_NAME: &str = "dev.workledger.app";

fn entry(username: &str) -> Result<Entry, String> {
    Entry::new(SERVICE_NAME, username)
        .map_err(|e| format!("Failed to initialize OS keychain entry: {e}"))
}

pub fn save_redmine_api_key(connection_id: i64, api_key: &str) -> Result<(), String> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        return delete_redmine_api_key(connection_id);
    }
    let e = entry(&format!("redmine_api_key_{connection_id}"))?;
    e.set_password(trimmed)
        .map_err(|err| format!("Failed to save Redmine API key: {err}"))
}

pub fn get_redmine_api_key(connection_id: i64) -> Option<String> {
    let e = entry(&format!("redmine_api_key_{connection_id}")).ok()?;
    match e.get_password() {
        Ok(val) if !val.trim().is_empty() => Some(val),
        _ => None,
    }
}

pub fn has_redmine_api_key(connection_id: i64) -> bool {
    get_redmine_api_key(connection_id).is_some()
}

pub fn delete_redmine_api_key(connection_id: i64) -> Result<(), String> {
    let e = entry(&format!("redmine_api_key_{connection_id}"))?;
    match e.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(err) => Err(format!("Failed to delete Redmine API key: {err}")),
    }
}

pub fn save_ai_api_key(api_key: &str) -> Result<(), String> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        return delete_ai_api_key();
    }
    let e = entry("ai_api_key")?;
    e.set_password(trimmed)
        .map_err(|err| format!("Failed to save AI API key: {err}"))
}

pub fn get_ai_api_key() -> Option<String> {
    let e = entry("ai_api_key").ok()?;
    match e.get_password() {
        Ok(val) if !val.trim().is_empty() => Some(val),
        _ => None,
    }
}

pub fn has_ai_api_key() -> bool {
    get_ai_api_key().is_some()
}

pub fn delete_ai_api_key() -> Result<(), String> {
    let e = entry("ai_api_key")?;
    match e.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(err) => Err(format!("Failed to delete AI API key: {err}")),
    }
}

pub fn save_outlook_refresh_token(token: &str) -> Result<(), String> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return delete_outlook_refresh_token();
    }
    let e = entry("outlook_refresh_token")?;
    e.set_password(trimmed)
        .map_err(|err| format!("Failed to save Outlook token: {err}"))
}

pub fn get_outlook_refresh_token() -> Option<String> {
    let e = entry("outlook_refresh_token").ok()?;
    match e.get_password() {
        Ok(val) if !val.trim().is_empty() => Some(val),
        _ => None,
    }
}

pub fn has_outlook_token() -> bool {
    get_outlook_refresh_token().is_some()
}

pub fn delete_outlook_refresh_token() -> Result<(), String> {
    let e = entry("outlook_refresh_token")?;
    match e.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(err) => Err(format!("Failed to delete Outlook token: {err}")),
    }
}
