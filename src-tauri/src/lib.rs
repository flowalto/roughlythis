pub mod agent;
mod commands;
pub mod error;
pub mod frames;
pub mod inbox;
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
            let repos = repos::Repos::new(root, repos::GITHUB);
            app.manage(commands::App { store, claude, repos, jobs: Mutex::new(HashMap::new()) });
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
            commands::set_main_source,
            commands::send_to_inbox,
            commands::list_inbox,
            commands::scan_source,
            commands::get_knowledge,
            commands::correct_record,
            commands::undo_correction,
            commands::list_ideas,
            commands::add_idea,
            commands::move_idea,
            commands::like_idea,
            commands::set_idea_open,
            commands::merge_idea,
            commands::split_idea,
            commands::review_product,
            commands::get_board,
            commands::list_roadmap,
            commands::place,
            commands::unpin,
            commands::set_built,
            commands::check_done,
            commands::seen_done,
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
