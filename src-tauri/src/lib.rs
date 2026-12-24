mod audio;
mod commands;
mod db;
mod downloader;
mod engine;
mod error;
mod expression;
mod harness;
mod hf_access;
mod keep_awake;
mod keychain;
mod numbers;
mod script_text;
mod runtime;
mod state;
mod system;
mod tamil_text;
mod tanglish;

use std::sync::Arc;

use tauri::Manager;

use engine::sidecar::SidecarEngine;
use engine::JobControl;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_shell::init())
        .setup(|app| {
            let app_data = app.path().app_data_dir()?;
            prepare_app_data(&app_data)?;
            let database = db::Database::open(app_data.join("kuralstudio.db"))?;
            let jobs = Arc::new(JobControl::new());
            let engine = Arc::new(SidecarEngine::start(app.handle().clone()));
            app.manage(state::AppState::create(
                database,
                app_data,
                engine,
                jobs,
            ));
            engine::spawn_idle_watchdog(app.handle().clone());
            engine::spawn_preload(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::settings_cmds::get_settings,
            commands::settings_cmds::update_settings,
            commands::settings_cmds::accept_consent,
            commands::settings_cmds::get_provider_secrets,
            commands::settings_cmds::save_hf_token,
            commands::settings_cmds::clear_hf_token,
            commands::settings_cmds::save_openai_key,
            commands::settings_cmds::clear_openai_key,
            commands::settings_cmds::save_gemini_key,
            commands::settings_cmds::clear_gemini_key,
            commands::model_cmds::get_model_status,
            commands::model_cmds::download_indicf5_model,
            commands::model_cmds::cancel_model_download,
            commands::model_cmds::check_hf_access,
            commands::model_cmds::import_custom_model,
            commands::model_cmds::open_model_page,
            commands::voice_cmds::list_voice_profiles,
            commands::voice_cmds::preview_validate_audio,
            commands::voice_cmds::create_voice_profile,
            commands::voice_cmds::upsert_voice_style_ref,
            commands::voice_cmds::clear_voice_style_ref,
            commands::voice_cmds::delete_voice_profile,
            commands::tts_cmds::generate_speech,
            commands::tts_cmds::cancel_generation,
            commands::tts_cmds::list_generations,
            commands::tts_cmds::delete_generation,
            commands::tts_cmds::export_audio,
            commands::tts_cmds::unload_model_now,
            commands::dictation_cmds::get_dictation_status,
            commands::dictation_cmds::download_dictation_model,
            commands::dictation_cmds::transcribe_dictation,
            commands::setup_cmds::get_preflight,
            commands::setup_cmds::get_runtime_status,
            commands::setup_cmds::install_engine_runtime,
            commands::setup_cmds::cancel_engine_runtime,
            commands::setup_cmds::is_first_engine_load,
            commands::setup_cmds::get_diagnostics,
        ])
        .build(tauri::generate_context!())
        .expect("KuralStudio failed to start")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(state) = app.try_state::<state::AppState>() {
                    let engine = std::sync::Arc::clone(&state.engine);
                    // Wait for the engine process to be killed. Spawning this and
                    // returning let the app finish first and left the engine behind.
                    tauri::async_runtime::block_on(async move {
                        let _ = tokio::time::timeout(
                            std::time::Duration::from_secs(5),
                            engine.shutdown(),
                        )
                        .await;
                    });
                }
            }
        });
}

fn prepare_app_data(root: &std::path::Path) -> std::io::Result<()> {
    for relative in [
        "",
        "models/indicf5",
        "models/custom",
        "voices",
        "outputs",
        "temp",
    ] {
        std::fs::create_dir_all(root.join(relative))?;
    }
    Ok(())
}
