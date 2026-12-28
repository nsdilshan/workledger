use crate::config::{self, secrets};
use crate::db::Database;
use crate::models::AppSettings;
use crate::redmine::RedmineClient;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct AppState {
    pub db: Database,
    pub app_data_dir: PathBuf,
    pub settings: Mutex<AppSettings>,
}

impl AppState {
    pub fn new(app_data_dir: PathBuf) -> Result<Self, String> {
        let db = Database::open(&app_data_dir)?;
        let settings = db.get_settings().unwrap_or_else(|_| {
            let cfg = config::load_config(&app_data_dir);
            cfg.settings
        });
        let _ = config::ensure_inbox(&app_data_dir, settings.inbox_path.as_deref());
        Ok(Self {
            db,
            app_data_dir,
            settings: Mutex::new(settings),
        })
    }

    pub fn settings(&self) -> AppSettings {
        self.settings.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn save_settings(&self, settings: AppSettings) -> Result<(), String> {
        self.db.save_settings(&settings)?;
        let _ = config::ensure_inbox(&self.app_data_dir, settings.inbox_path.as_deref());
        if let Ok(mut guard) = self.settings.lock() {
            *guard = settings;
        }
        Ok(())
    }

    pub fn require_client(&self) -> Result<(i64, RedmineClient), String> {
        let conn = self
            .db
            .get_default_connection()?
            .ok_or_else(|| "No Redmine connection configured".to_string())?;
        let key = secrets::get_redmine_api_key(conn.id)
            .ok_or_else(|| "Redmine API key not saved in OS keychain".to_string())?;
        let client = RedmineClient::new(&conn.base_url, &key)?;
        Ok((conn.id, client))
    }
}
