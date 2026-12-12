#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::PathBuf, sync::Mutex};
use tauri::Manager;
mod sources;
mod artwork;
mod archive;
mod relations;
mod media;
mod usb_inventory;
mod usb_layout;
mod inventory_route;
mod transfer_plan;
mod dependency_review;
mod version_match;
mod staging;
mod transaction;
mod transaction_journal;
mod publication;
mod install_transaction;
mod prepared_install;
mod destination;
mod recovery_store;
mod owned_stage;
mod limits;
mod collections;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
struct Settings { schema_version: u32, theme: String, display_mode: String, catalog_sort: String, locked_version_policy: transfer_plan::LockedPolicy, #[serde(default, skip_serializing)] release_preference: Option<String> }
impl Default for Settings {
    fn default() -> Self { Self { schema_version: 1, theme: "kia".into(), display_mode: "icons".into(), catalog_sort: "alphabetical".into(), locked_version_policy: transfer_plan::LockedPolicy::Ask, release_preference: None } }
}
impl Settings {
    fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 || !["kia","hyundai_light","hyundai_dark","genesis"].contains(&self.theme.as_str())
            || !["icons","list"].contains(&self.display_mode.as_str())
            || !["updated","alphabetical","release_date"].contains(&self.catalog_sort.as_str()) {
            return Err("Unsupported settings values or schema".into());
        }
        Ok(())
    }
}
struct Store(Mutex<PathBuf>);
fn read_settings(path: &std::path::Path) -> Result<Settings, String> {
    match fs::read(path) {
        Ok(bytes) => { let mut s: Settings = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?; if s.display_mode=="previews"{s.display_mode="icons".into();} s.release_preference=None; s.validate()?; Ok(s) },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(e.to_string())
    }
}
fn write_settings(path: &std::path::Path, settings: &Settings) -> Result<(), String> {
    settings.validate()?;
    // Never overwrite unreadable or unsupported existing state.
    read_settings(path)?;
    let dir = path.parent().ok_or("Missing settings parent")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
    file.write_all(&bytes).and_then(|_| file.as_file().sync_all()).map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
#[tauri::command]
fn load_settings(store: tauri::State<'_, Store>) -> Result<Settings, String> {
    read_settings(&store.0.lock().map_err(|e| e.to_string())?)
}
#[tauri::command]
fn save_settings(store: tauri::State<'_, Store>, settings: Settings) -> Result<(), String> {
    write_settings(&store.0.lock().map_err(|e| e.to_string())?, &settings)
}
// Only the local SPARK window is controlled; no arbitrary window labels or commands.
#[tauri::command]
fn window_control(window: tauri::WebviewWindow, action: &str) -> Result<(), String> {
    match action {
        "minimize" => window.minimize(),
        "close" => window.close(),
        "drag" => window.start_dragging(),
        _ => return Err("Unsupported window action".into()),
    }.map_err(|e| e.to_string())
}
#[tauri::command]
async fn paste_url_text() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let mut clipboard = arboard::Clipboard::new().map_err(|_| "Clipboard unavailable".to_string())?;
        let text = clipboard.get_text().map_err(|_| "Clipboard does not contain readable text".to_string())?;
        let text = text.trim();
        if text.is_empty() || text.len() > 8192 || text.chars().any(char::is_control) {
            return Err("Clipboard does not contain a single usable URL".into());
        }
        Ok(text.to_owned())
    }).await.map_err(|_| "Clipboard operation failed".to_string())?
}
#[tauri::command]
async fn copy_log_text(text:String)->Result<(),String>{
 if text.len()>32*1024*1024{return Err("Log exceeds clipboard limit".into())}
 tauri::async_runtime::spawn_blocking(move||{let mut c=arboard::Clipboard::new().map_err(|e|e.to_string())?;c.set_text(text).map_err(|e|e.to_string())}).await.map_err(|e|e.to_string())?
}
fn main() {
    tauri::Builder::default().setup(|app| {
        let path = app.path().app_config_dir()?.join("settings.json");
        app.manage(sources::SourceStore(Mutex::new(path.with_file_name("sources.json"))));
        app.manage(collections::CollectionStore(Mutex::new(path.with_file_name("collections.json"))));
        app.manage(Store(Mutex::new(path)));
        app.manage(std::sync::Arc::new(recovery_store::AppRecovery::new(app.path().app_local_data_dir()?)));
        app.manage(std::sync::Arc::new(media::InstallSession::default()));
        Ok(())
    }).invoke_handler(tauri::generate_handler![collections::load_collections, collections::save_collections, copy_log_text, paste_url_text, window_control, load_settings, save_settings, sources::list_sources, sources::add_source, sources::refresh_source, sources::change_source, sources::export_manifest_data, sources::save_manifest_file, sources::open_manifest_file, sources::fetch_manifest_url, sources::preview_manifest, sources::import_manifest, sources::refresh_linked_manifest, sources::link_community_snapshots, sources::preview_community_migration, sources::apply_community_migration, sources::apply_manifest_metadata, artwork::load_artwork, artwork::sync_repository_manifest, artwork::open_repository_folder, archive::inspect_local_archive, sources::inspect_release_assets, media::list_usb_volumes, media::inspect_usb_tree, media::open_usb_folder, media::read_usb_log, media::export_usb_log, media::export_usb_logs, media::inspect_usb_volume, media::inspect_usb_metadata, media::set_usb_package_lock, media::delete_usb_package, media::delete_usb_packages, media::recover_usb_edit, media::preview_usb_transfer, media::prepare_usb_recovery, media::review_usb_install, media::usb_install_status, media::pause_usb_install, media::execute_usb_install, media::list_usb_recovery, media::review_usb_recovery])
      .run(tauri::generate_context!()).expect("SPARK startup failed");
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn round_trip() {
        let dir = tempfile::tempdir().unwrap(); let p = dir.path().join("settings.json");
        assert_eq!(read_settings(&p).unwrap(), Settings::default());
        let mut s = Settings::default(); s.theme = "genesis".into(); s.locked_version_policy=transfer_plan::LockedPolicy::Skip;
        write_settings(&p, &s).unwrap(); assert_eq!(read_settings(&p).unwrap(), s);
        s.theme = "kia".into(); write_settings(&p, &s).unwrap(); assert_eq!(read_settings(&p).unwrap(), s);
    }
    #[test] fn corrupt_state_preserved() {
        let dir = tempfile::tempdir().unwrap(); let p = dir.path().join("settings.json");
        fs::write(&p, b"invalid").unwrap();
        assert!(write_settings(&p, &Settings::default()).is_err());
        assert_eq!(fs::read(&p).unwrap(), b"invalid");
    }
    #[test] fn sort_settings_migrate() {
        let s: Settings = serde_json::from_str(r#"{"schema_version":1,"theme":"kia","display_mode":"icons","release_preference":"stable"}"#).unwrap();
        assert_eq!(s.catalog_sort,"alphabetical"); assert!(s.validate().is_ok());
        let dir=tempfile::tempdir().unwrap();let path=dir.path().join("settings.json");fs::write(&path,r#"{"schema_version":1,"theme":"genesis","display_mode":"list","release_preference":"commit"}"#).unwrap();let migrated=read_settings(&path).unwrap();assert_eq!(migrated.theme,"genesis");assert_eq!(migrated.display_mode,"list");assert!(migrated.release_preference.is_none());write_settings(&path,&migrated).unwrap();assert!(!fs::read_to_string(path).unwrap().contains("release_preference"));
        let mut s=s; s.catalog_sort="updated".into();assert!(s.validate().is_ok());
        s.catalog_sort="unknown".into();assert!(s.validate().is_err());
    }
    #[test] fn invalid_settings_rejected() {
        let mut s = Settings::default(); s.schema_version = 99; assert!(s.validate().is_err());
    }
}
