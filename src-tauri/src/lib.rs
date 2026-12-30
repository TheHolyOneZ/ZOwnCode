mod acp;
mod agent;
mod commands;
mod db;
mod desktop;
#[cfg(debug_assertions)]
mod devcopy;
mod domain;
mod error;
mod events;
mod git;
mod light;
mod local;
mod lsp;
mod mcp;
mod media;
mod planned;
mod player;
mod preview;
mod providers;
mod relay;
mod secrets;
mod shellenv;
mod skills;
mod speech;
mod state;
mod terminals;
mod tools;
mod usage;
mod util;
mod workflows;
mod worktrees;

use std::sync::Arc;

use tauri::Manager;

pub const TOOL_BRIDGE_FLAG: &str = providers::claude_code::BRIDGE_FLAG;

pub fn tool_bridge() {
    providers::claude_code::bridge_main();
}

pub fn before_start(args: &[String]) -> Option<i32> {
    desktop::open::before_start(args)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("internal crash: {info}");
        report(info);
    }));
    #[allow(unused_mut)]
    let mut context = tauri::generate_context!();
    #[cfg(debug_assertions)]
    devcopy::set_apart(&mut context);
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            desktop::open::handle(app, &args, std::path::Path::new(&cwd));
            let token = match desktop::open::parse(&args) {
                desktop::open::Parsed::Run(cli) => cli.token,
                _ => None,
            };
            desktop::show(app, token.as_deref());
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .level_for("zowncode_lib", log::LevelFilter::Debug)
                .build(),
        )
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_filter(|label| label == desktop::MAIN)
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(commands::attach::Dropped::default())
        .manage(desktop::Desktop::default())
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
                window.state::<commands::attach::Dropped>().record(paths);
            }
            tauri::WindowEvent::CloseRequested { api, .. } if window.label() == desktop::MAIN => {
                if desktop::others_open(window.app_handle())
                    || desktop::keeps_running(window.app_handle())
                {
                    api.prevent_close();
                }
            }
            tauri::WindowEvent::Destroyed if window.label() != desktop::MAIN => {
                desktop::one_less(window.app_handle(), window.label());
            }
            tauri::WindowEvent::Focused(true) => desktop::focused(window.app_handle()),
            _ => {}
        })
        .setup(|app| {
            shellenv::learn();
            let data_dir = app.path().app_data_dir()?;
            #[cfg(debug_assertions)]
            devcopy::fill(&data_dir);
            providers::claude_code::init(&data_dir);
            let state = Arc::new(state::AppState::new(data_dir).map_err(|e| e.message)?);
            match state.db.recover_runs() {
                Ok(0) => {}
                Ok(n) => log::warn!("{n} replies were interrupted by the last shutdown"),
                Err(e) => log::error!("could not check for interrupted replies: {}", e.message),
            }
            match state.db.recover_workflow_runs() {
                Ok(0) => {}
                Ok(n) => log::warn!("{n} workflows were interrupted by the last shutdown"),
                Err(e) => log::error!("could not check for interrupted workflows: {}", e.message),
            }
            commands::ollama::ensure_provider(&state).map_err(|e| e.message)?;
            commands::plans::ensure_models(&state).map_err(|e| e.message)?;
            tauri::async_runtime::spawn(commands::providers::refresh_stale(
                state.clone(),
                app.handle().clone(),
            ));
            local::init(&state);
            local::jobs::restore(&state, app.handle());
            let old = state.clone();
            std::thread::spawn(move || old.snapshots.sweep());
            app.manage(state.clone());
            mcp::track::start(state.clone(), app.handle().clone());
            desktop::start(app.handle(), &state);
            planned::start(state.clone(), app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app::app_info,
            commands::app::bootstrap,
            commands::attach::pick_attachments,
            commands::attach::read_dropped,
            commands::app::set_default_model,
            commands::providers::save_provider,
            commands::providers::delete_provider,
            commands::providers::refresh_models,
            commands::providers::list_models,
            commands::providers::set_model_favorite,
            commands::providers::set_model_override,
            commands::plans::plan_accounts,
            commands::plans::plan_account,
            commands::plans::plan_usage,
            commands::plans::plan_connect,
            commands::plans::plan_update_tool,
            commands::plans::plan_add,
            commands::plans::plan_found,
            commands::plans::plan_adopt,
            commands::plans::plan_login,
            commands::plans::plan_cancel_login,
            commands::plans::plan_remove,
            commands::plans::plan_rename,
            commands::plans::plan_pin,
            commands::plans::plan_rebind,
            commands::plans::provider_spend,
            commands::plans::usage_report,
            commands::plans::list_prices,
            commands::agents::agent_catalog,
            commands::agents::list_agents,
            commands::agents::add_agent,
            commands::agents::save_agent,
            commands::agents::check_agent,
            commands::agents::update_agent,
            commands::agents::agent_sign_in,
            commands::agents::agent_cancel_sign_in,
            commands::agents::agent_sign_out,
            commands::agents::agent_choices,
            commands::agents::choose_agent_option,
            commands::news::work_since,
            commands::planned::list_planned,
            commands::planned::save_planned,
            commands::planned::delete_planned,
            commands::planned::run_planned,
            commands::projects::add_project,
            commands::projects::add_projects,
            commands::projects::touch_project,
            commands::projects::look_for_projects,
            commands::projects::update_project,
            commands::projects::remove_projects,
            commands::projects::set_project_cover,
            commands::projects::get_project_cover,
            commands::projects::pick_image,
            commands::projects::reveal_path,
            commands::projects::project_overview,
            commands::chats::create_chat,
            commands::chats::list_cli_chats,
            commands::chats::bring_cli_chat,
            commands::chats::update_chat,
            commands::chats::delete_chat,
            commands::chats::archive_chat,
            commands::chats::archive_chats,
            commands::kits::list_kits,
            commands::kits::save_kit,
            commands::kits::delete_kit,
            commands::kits::project_kits,
            commands::kits::set_project_kits,
            commands::kits::chat_tools,
            commands::kits::set_chat_tools,
            commands::chats::unarchive_chats,
            commands::chats::delete_chats,
            commands::chats::empty_chat_ids,
            commands::chats::get_messages,
            commands::chats::catch_up,
            commands::chats::whole_call,
            commands::chats::message_picture,
            commands::chats::send_message,
            commands::chats::execute_plan,
            commands::chats::regenerate,
            commands::chats::edit_message,
            commands::chats::fork_chat,
            commands::chats::compact_chat,
            commands::chats::context_report,
            commands::chats::export_chat,
            commands::chats::cancel_run,
            commands::chats::carry_on,
            commands::preview::open_preview,
            commands::preview::close_preview,
            commands::preview::visit_page,
            commands::preview::running_pages,
            commands::preview::preview_typed,
            commands::chats::steer,
            commands::chats::call_back,
            commands::chats::watched_chats,
            commands::chats::stop_watching,
            commands::local::local_overview,
            commands::local::local_places,
            commands::local::local_pick_folder,
            commands::local::local_install,
            commands::local::local_pause,
            commands::local::local_resume,
            commands::local::local_cancel,
            commands::local::local_remove,
            commands::local::local_add_file,
            commands::local::local_find,
            commands::local::local_unload,
            commands::local::local_backend,
            commands::local::local_update_engine,
            commands::local::local_reveal,
            commands::local::store_search,
            commands::local::store_detail,
            commands::media::media_overview,
            commands::media::media_recent,
            commands::media::media_set_helper,
            commands::media::media_warm_helper,
            commands::media::media_skip_helper,
            commands::media::media_install,
            commands::media::media_remove,
            commands::media::media_model_reveal,
            commands::media::media_read,
            commands::media::media_reveal,
            commands::media::media_open,
            commands::media::media_save,
            commands::media::media_to_project,
            commands::ollama::ollama_status,
            commands::ollama::ollama_start,
            commands::ollama::ollama_pull,
            commands::ollama::ollama_delete,
            commands::files::file_places,
            commands::files::list_folder,
            commands::files::open_file,
            commands::files::file_stamps,
            commands::files::save_file,
            commands::files::make_entry,
            commands::files::move_entry,
            commands::files::trash_entry,
            commands::files::copy_file,
            commands::files::show_file,
            commands::files::find_paths,
            commands::files::search_text,
            commands::jump::find_symbol,
            commands::files::locate_files,
            commands::changes::list_changes,
            commands::changes::file_diff,
            commands::changes::search_changes,
            commands::changes::revert_file,
            commands::changes::undo_change,
            commands::changes::revert_all,
            commands::changes::resolve_approval,
            commands::commit::commit_state,
            commands::commit::commit_message,
            commands::commit::commit_changes,
            commands::publish::share_state,
            commands::publish::push_commits,
            commands::publish::pull_of,
            commands::publish::pull_text,
            commands::publish::open_pull,
            commands::rewind::rewind_preview,
            commands::rewind::rewind,
            commands::changes::search_files,
            commands::terminals::list_terminals,
            commands::terminals::open_terminal,
            commands::terminals::rerun_terminal,
            commands::terminals::attach_terminal,
            commands::terminals::detach_terminal,
            commands::terminals::terminal_seen,
            commands::terminals::write_terminal,
            commands::terminals::resize_terminal,
            commands::terminals::stop_terminal,
            commands::terminals::close_terminal,
            commands::memories::list_memories,
            commands::memories::create_memory,
            commands::memories::update_memory,
            commands::memories::delete_memory,
            commands::checks::code_checks,
            commands::checks::safe_box,
            commands::checks::set_safe_box,
            commands::checks::set_code_checks,
            commands::checks::allow_code_checks,
            commands::search::search_settings,
            commands::search::save_search_settings,
            commands::search::set_search_key,
            commands::search::test_search,
            commands::desktop::desktop_state,
            commands::desktop::save_desktop_settings,
            commands::desktop::set_later,
            commands::desktop::set_terminal_command,
            commands::desktop::set_folder_menu,
            commands::desktop::take_requests,
            commands::desktop::phone_state,
            commands::desktop::change_phone,
            commands::desktop::new_phone_code,
            commands::desktop::test_phone,
            commands::desktop::phone_here,
            commands::helpers::helper_model,
            commands::helpers::set_helper_model,
            commands::limits::limit_rules,
            commands::limits::set_limit_rules,
            commands::limits::stand_in,
            commands::memories::get_memory_suggest,
            commands::memories::set_memory_suggest,
            commands::skills::list_skills,
            commands::skills::own_commands,
            commands::skills::scan_skills,
            commands::skills::install_skills,
            commands::skills::set_skill_enabled,
            commands::skills::delete_skill,
            commands::skills::read_skill,
            commands::settings::list_approval_rules,
            commands::settings::delete_approval_rule,
            commands::settings::list_archived_chats,
            commands::settings::unarchive_chat,
            commands::settings::data_dir,
            commands::settings::open_data_dir,
            commands::settings::search_messages,
            commands::speech::speech_status,
            commands::speech::install_speech,
            commands::speech::stop_speech_install,
            commands::speech::remove_speech,
            commands::speech::start_speech,
            commands::speech::finish_speech,
            commands::speech::cancel_speech,
            commands::carry::place_entries,
            commands::carry::drag_out,
            commands::carry::play_file,
            commands::carry::stop_playing,
            commands::carry::about_media,
            commands::carry::convert_media,
            commands::mcp::list_mcp_servers,
            commands::mcp::save_mcp_servers,
            commands::mcp::test_mcp_server,
            commands::mcp::mcp_overview,
            commands::widgets::run_widget,
            commands::windows::open_window,
            commands::windows::focus_window,
            commands::windows::close_window,
            commands::windows::set_window_title,
            commands::mcp::mcp_access,
            commands::mcp::set_mcp_headers,
            commands::mcp::set_mcp_app_secret,
            commands::mcp::mcp_redirect_address,
            commands::mcp::sign_in_mcp_server,
            commands::mcp::cancel_mcp_sign_in,
            commands::mcp::sign_out_mcp_server,
            commands::mcp::forget_mcp_server,
            commands::workflows::list_workflows,
            commands::workflows::save_workflow,
            commands::workflows::delete_workflow,
            commands::workflows::list_workflow_runs,
            commands::workflows::start_workflow,
            commands::workflows::continue_workflow,
            commands::workflows::dismiss_workflow,
            commands::workflows::find_test_command,
            commands::worktrees::list_own_copies,
            commands::worktrees::own_copy_problem,
            commands::worktrees::start_own_copy,
            commands::worktrees::leave_own_copy,
            commands::worktrees::bring_changes,
            commands::worktrees::undo_bring_changes,
            commands::worktrees::update_own_copy,
            commands::worktrees::project_news,
        ])
        .build(context)
        .expect("error while running ZOwnCode")
        .run(|app, event| match event {
            tauri::RunEvent::Exit => {
                if let Some(state) = app.try_state::<Arc<state::AppState>>() {
                    state.db.settle_messages();
                    state.agents.shutdown();
                    state.terminals.shutdown();
                    state.lsp.stop(None);
                    state.mcp.stop();
                    player::shutdown();
                    speech::shutdown();
                }
                agent::native::shutdown();
                providers::claude_code::shutdown();
                providers::codex::shutdown();
                local::engine::shutdown();
            }
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => desktop::show(app, None),
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Opened { urls } => {
                for url in urls {
                    let args = ["zowncode".to_string(), url.to_string()];
                    desktop::open::handle(app, &args, std::path::Path::new("/"));
                }
                desktop::show(app, None);
            }
            _ => {}
        });
}
