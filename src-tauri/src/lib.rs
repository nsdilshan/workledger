pub mod ai;
pub mod commands;
pub mod config;
pub mod db;
pub mod matching;
pub mod models;
pub mod redmine;
pub mod sources;
pub mod state;
pub mod submission;
pub mod timesheet;

use state::AppState;
use tracing_subscriber::EnvFilter;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            use tauri::Manager;
            let app_data_dir = app
                .path()
                .app_data_dir()
                .expect("Failed to resolve app data directory");
            let app_state = AppState::new(app_data_dir).expect("Failed to initialize app state");
            app.manage(app_state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::get_connection,
            commands::save_connection,
            commands::has_redmine_api_key,
            commands::test_redmine_connection,
            commands::list_projects,
            commands::search_issues,
            commands::list_activities,
            commands::open_week,
            commands::get_week,
            commands::list_weeks,
            commands::refresh_week,
            commands::set_day_type,
            commands::add_manual_entry,
            commands::update_entry,
            commands::delete_entry,
            commands::clear_drafts,
            commands::delete_recurring_occurrence,
            commands::accept_suggestion,
            commands::approve_entries,
            commands::list_templates,
            commands::save_template,
            commands::delete_template,
            commands::generate_recurring,
            commands::save_week_override,
            commands::preview_worklog,
            commands::import_worklog,
            commands::pick_worklog_file,
            commands::export_worklog_template,
            commands::match_entry_issue,
            commands::match_all_issues,
            commands::list_favourites,
            commands::add_favourite,
            commands::remove_favourite,
            commands::list_recent_issues,
            commands::preview_submission,
            commands::submit_timesheet,
            commands::resolve_unknown_entry,
            commands::get_weekly_report,
            commands::import_inbox,
            commands::get_inbox_path,
            commands::import_ics,
            commands::start_outlook_login,
            commands::complete_outlook_login,
            commands::has_outlook_token,
            commands::import_outlook,
            commands::save_ai_api_key,
            commands::has_ai_api_key,
            commands::preview_ai_prompt,
            commands::request_ai_suggestion,
            commands::parse_hours_input,
            commands::app_data_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error while running WorkLedger");
}
