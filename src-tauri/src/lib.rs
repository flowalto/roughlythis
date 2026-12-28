pub mod agent;
mod commands;
pub mod error;
pub mod frames;
pub mod pm;
mod process;
pub mod prompts;
pub mod repos;
pub mod scan;
pub mod store;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::Manager;

/// Lets a trial run use its own data instead of the founder's.
const DATA_DIR_VAR: &str = "ROUGHLY_THIS_DATA_DIR";

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let root = match std::env::var_os(DATA_DIR_VAR) {
                Some(dir) => PathBuf::from(dir),
                None => app.path().app_data_dir()?,
            };
            let store = Arc::new(store::Store::new(&root)?);
            // Copies of source left behind by a crash.
            let _ = std::fs::remove_dir_all(root.join("staging"));
            let preferences = store.clone();
            let claude = agent::ClaudeCli::new(root.join("workdir"), move || preferences.preference("claude_path").ok().flatten());
            let investigations = tokio::sync::Semaphore::new(commands::MAX_INVESTIGATIONS);
            let repos = repos::Repos::new(root, repos::GITHUB);
            app.manage(commands::App { store, claude, repos, jobs: Mutex::new(HashMap::new()), investigations });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::cancel_job,
            commands::list_products,
            commands::create_product,
            commands::get_strategy,
            commands::decide_priority,
            commands::add_priority,
            commands::propose_strategy,
            commands::list_sources,
            commands::preview_source,
            commands::add_source,
            commands::add_github_source,
            commands::github_account,
            commands::compare_source,
            commands::set_source,
            commands::scan_source,
            commands::get_knowledge,
            commands::correct_record,
            commands::undo_correction,
            commands::list_ideas,
            commands::add_idea,
            commands::investigate_idea,
            commands::list_investigations,
            commands::override_recommendation,
            commands::reopen_recommendation,
            commands::choose_option,
            commands::set_idea_problem,
            commands::move_idea,
            commands::reject_recommendation,
            commands::add_to_roadmap,
            commands::list_roadmap,
            commands::move_roadmap_item,
            commands::plan_roadmap_item,
            commands::edit_prompt,
            commands::mark_copied,
            commands::clear_review,
            commands::list_messages,
            commands::send_message,
            commands::claude_status,
            commands::get_claude_path,
            commands::set_claude_path,
            commands::list_prompts,
            commands::set_prompt,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Roughly This");
}
