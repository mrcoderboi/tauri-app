use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::Datelike;
use keyring::Entry;
use rand::{Rng, distributions::Alphanumeric};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use sysinfo::System;
use tauri::{Emitter, Manager};
use tauri_plugin_dialog::DialogExt;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;
use wait_timeout::ChildExt;

const MOJANG_MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

const DEFAULT_USER_AGENT: &str = "Ruby Client/$LAUNCHER_VER";
const SECURE_SERVICE: &str = "BlockLauncher";
const MICROSOFT_CONSUMERS_AUTHORIZE: &str =
    "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize";
const MICROSOFT_CONSUMERS_TOKEN: &str =
    "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const MICROSOFT_OAUTH_SCOPE: &str = "XboxLive.SignIn offline_access";
const DEFAULT_MICROSOFT_CLIENT_ID: &str = "a666ee16-848c-4154-9918-d1fafbb537ca";
static MICROSOFT_AUTH_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
static ELY_AUTH_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

const ELY_AUTHORIZATION_URL: &str = "https://account.ely.by/oauth2/v1";
const ELY_TOKEN_URL: &str = "https://account.ely.by/api/oauth2/v1/token";
const ELY_ACCOUNT_INFO_URL: &str = "https://account.ely.by/api/account/v1/info";
const ELY_REDIRECT_URI: &str = "http://127.0.0.1:8787/callback";

#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[derive(Clone, Debug, Serialize)]
struct MinecraftVersion {
    id: String,
    kind: String,
    release_time: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct InstanceRecord {
    id: String,
    name: String,
    minecraft_version: String,
    loader: String,
    loader_version: String,
    icon: String,
    game_directory: String,
    created_at: u64,
    last_played: Option<u64>,
    #[serde(default)]
    play_time: u64,
    #[serde(default)]
    java_executable: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct MinecraftSessionRecord {
    id: String,
    instance_id: String,
    instance_name: String,
    minecraft_version: String,
    loader: String,
    start_time: u64,
    end_time: Option<u64>,
    duration_seconds: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct MinecraftServerSessionRecord {
    id: String,
    instance_id: String,
    server_address: String,
    start_time: u64,
    end_time: Option<u64>,
    duration_seconds: u64,
}

#[derive(Clone, Debug, Serialize)]
struct MinecraftAnalytics {
    total_play_time_seconds: u64,
    weekly_play_time: Vec<(String, u64)>,
    monthly_play_time: Vec<(String, u64)>,
    most_played_versions: Vec<(String, u64)>,
    recent_instances: Vec<String>,
    most_used_instances: Vec<(String, u64)>,
    most_used_loaders: Vec<(String, u64)>,
    sessions: Vec<MinecraftSessionRecord>,
    favorite_servers: Vec<String>,
    most_played_servers: Vec<(String, u64)>,
    recent_servers: Vec<(String, u64)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct LogEntry {
    timestamp: u64,
    source: String,
    instance_id: Option<String>,
    level: String,
    message: String,
}

#[derive(Clone, Debug, Serialize)]
struct CrashReportSummary {
    name: String,
    excerpt: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct AccountRecord {
    id: String,
    username: String,
    uuid: String,
    skin_url: Option<String>,
    status: String,
    status_detail: String,
    is_default: bool,
    last_refreshed: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ElyAccountRecord {
    id: String,
    username: String,
    uuid: String,
    last_verified: u64,
}

#[derive(Clone, Debug, Serialize)]
struct ElyAccountState {
    account: Option<ElyAccountRecord>,
    message: String,
}

#[derive(Clone, Debug, Serialize)]
struct ElyOAuthStatus {
    configured: bool,
    client_id: String,
    redirect_uri: String,
}

#[derive(Clone, Debug, Deserialize)]
struct ElyOAuthToken {
    access_token: String,
    #[serde(default)]
    refresh_token: String,
}

#[derive(Clone, Debug, Deserialize)]
struct ElyOAuthError {
    error: String,
    #[serde(default)]
    error_description: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct ElyAccountInfo {
    id: serde_json::Value,
    username: String,
    uuid: String,
}

#[derive(Clone, Debug)]
struct AuthenticatedAccount {
    record: AccountRecord,
    access_token: String,
}

#[derive(Clone, Debug, Serialize)]
struct MetadataTestResult {
    status: u16,
    versions: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ProxySettings {
    proxy_type: String,
    host: String,
    port: u16,
    authentication: bool,
    username: String,
}

#[derive(Clone, Debug, Serialize)]
struct ProxyTestResult {
    status: u16,
    active: String,
}

#[derive(Clone, Debug, Serialize)]
struct DownloadDirectorySettings {
    directory: String,
    is_custom: bool,
}

#[derive(Debug, Deserialize, Serialize)]
struct DownloadDirectoryConfig {
    directory: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct JavaConfiguration {
    min_ram_mb: u64,
    max_ram_mb: u64,
    executable: String,
    #[serde(default = "default_jvm_arguments")]
    jvm_args: String,
    #[serde(default)]
    skip_checks: bool,
    #[serde(default = "default_auto_select")]
    auto_select: bool,
    #[serde(default)]
    auto_download: bool,
}

fn default_auto_select() -> bool {
    true
}

fn default_jvm_arguments() -> String {
    "-XX:+UseG1GC".to_string()
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct ManagedJavaRuntime {
    id: String,
    name: String,
    version: String,
    vendor: String,
    architecture: String,
    executable: String,
    installation_location: String,
    status: String,
}

#[derive(Clone, Debug, Serialize)]
struct JavaCompatibilityResult {
    executable: String,
    version: String,
    vendor: String,
    architecture: String,
    required_major: u64,
    compatible: bool,
    message: String,
}

#[derive(Clone, Debug, Serialize)]
struct MojangRuntimeOption {
    runtime_name: String,
    major_version: u64,
    manifest_url: String,
}

#[derive(Clone, Debug, Serialize)]
struct JavaDownloadProgress {
    percent: u8,
    message: String,
}

#[derive(Clone, Debug, Serialize)]
struct ThemePackInfo {
    id: String,
    name: String,
    version: u64,
    tokens: std::collections::HashMap<String, String>,
}

#[derive(Clone, Debug, Serialize)]
struct IconThemeInfo {
    id: String,
    name: String,
    version: u64,
    icons: std::collections::HashMap<String, Vec<String>>,
}

#[derive(Clone, Debug, Serialize)]
struct SystemMemoryInfo {
    total_ram_mb: u64,
    available_ram_mb: u64,
    recommended_min_mb: u64,
    recommended_max_mb: u64,
}

#[derive(Clone, Debug, Serialize)]
struct JavaRuntimeInfo {
    version: String,
    vendor: String,
    architecture: String,
    executable: String,
}

#[derive(Clone, Debug, Serialize)]
struct LauncherFolderSettings {
    instances: String,
    templates: String,
    icons: String,
    mods: String,
    java: String,
    skins: String,
    downloads: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct LauncherFolderConfig {
    instances: Option<String>,
    templates: Option<String>,
    icons: Option<String>,
    mods: Option<String>,
    java: Option<String>,
    skins: Option<String>,
    downloads: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
struct InstanceDirectoryEntry {
    directory: String,
    accessible: bool,
}

#[derive(Clone, Debug, Serialize)]
struct UpdateCheckResult {
    current_version: String,
    available_version: String,
    release_name: String,
    release_notes: String,
    release_url: String,
    update_available: bool,
}

#[derive(Debug, Deserialize)]
struct CreateInstanceRequest {
    name: String,
    minecraft_version: String,
    loader: String,
    loader_version: String,
    icon: String,
}

fn app_instances_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let config = read_launcher_folder_config(app)?;
    if let Some(directory) = config.instances {
        return Ok(PathBuf::from(directory));
    }
    Ok(PathBuf::from(default_launcher_folders(app)?.instances))
}

fn safe_folder_name(name: &str) -> String {
    let mut result = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                character
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    if result.is_empty() {
        result = "instance".to_string();
    }
    result
}

fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn validate_secret_key(key: &str) -> Result<(), String> {
    if matches!(
        key,
        "services.microsoftClientId"
            | "services.curseforgeApiKey"
            | "proxy.password"
            | "ely.oauth.clientId"
            | "ely.oauth.clientSecret"
            | "ely.account.accessToken"
            | "ely.account.refreshToken"
    ) || key.starts_with("account.refresh.")
    {
        Ok(())
    } else {
        Err("This setting does not support secure storage.".to_string())
    }
}

fn proxy_config_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?;
    Ok(app_data
        .join("blocklauncher")
        .join("config")
        .join("proxy.json"))
}

fn launcher_folders_config_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?;
    Ok(app_data
        .join("blocklauncher")
        .join("config")
        .join("launcher-folders.json"))
}

fn instance_directories_config_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?;
    Ok(app_data
        .join("blocklauncher")
        .join("config")
        .join("instance-directories.json"))
}

fn default_launcher_folders(app: &tauri::AppHandle) -> Result<LauncherFolderSettings, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?;
    let root = app_data.join("blocklauncher");
    Ok(LauncherFolderSettings {
        instances: root.join("instances").to_string_lossy().to_string(),
        templates: root.join("templates").to_string_lossy().to_string(),
        icons: root.join("icons").to_string_lossy().to_string(),
        mods: root.join("mods").to_string_lossy().to_string(),
        java: root.join("java").to_string_lossy().to_string(),
        skins: root.join("skins").to_string_lossy().to_string(),
        downloads: root.join("downloads").to_string_lossy().to_string(),
    })
}

fn read_launcher_folder_config(app: &tauri::AppHandle) -> Result<LauncherFolderConfig, String> {
    let path = launcher_folders_config_path(app)?;
    if !path.exists() {
        return Ok(LauncherFolderConfig {
            instances: None,
            templates: None,
            icons: None,
            mods: None,
            java: None,
            skins: None,
            downloads: None,
        });
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("Unable to read launcher folder configuration: {error}"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Unable to parse launcher folder configuration: {error}"))
}

fn resolve_launcher_folders(app: &tauri::AppHandle) -> Result<LauncherFolderSettings, String> {
    let defaults = default_launcher_folders(app)?;
    let config = read_launcher_folder_config(app)?;
    Ok(LauncherFolderSettings {
        instances: config.instances.unwrap_or(defaults.instances),
        templates: config.templates.unwrap_or(defaults.templates),
        icons: config.icons.unwrap_or(defaults.icons),
        mods: config.mods.unwrap_or(defaults.mods),
        java: config.java.unwrap_or(defaults.java),
        skins: config.skins.unwrap_or(defaults.skins),
        downloads: config.downloads.unwrap_or(defaults.downloads),
    })
}

fn ensure_launcher_folders(app: &tauri::AppHandle) -> Result<LauncherFolderSettings, String> {
    let settings = resolve_launcher_folders(app)?;
    let config = read_launcher_folder_config(app)?;
    let directories = [
        (settings.instances.as_str(), config.instances.is_none()),
        (settings.templates.as_str(), config.templates.is_none()),
        (settings.icons.as_str(), config.icons.is_none()),
        (settings.mods.as_str(), config.mods.is_none()),
        (settings.java.as_str(), config.java.is_none()),
        (settings.skins.as_str(), config.skins.is_none()),
        (settings.downloads.as_str(), config.downloads.is_none()),
    ];
    for (directory, create_default) in directories {
        let path = Path::new(directory);
        if create_default {
            std::fs::create_dir_all(path)
                .map_err(|error| format!("Unable to create default folder: {error}"))?;
        }
        validate_directory(path)?;
    }
    Ok(settings)
}

fn validate_directory(path: &Path) -> Result<(), String> {
    let metadata =
        std::fs::metadata(path).map_err(|error| format!("Directory is not accessible: {error}"))?;
    if !metadata.is_dir() {
        return Err("Selected path must be a folder.".to_string());
    }
    let test_path = path.join(format!(".ruby-client-write-test-{}", Uuid::new_v4()));
    let mut test_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&test_path)
        .map_err(|error| format!("Directory is not writable: {error}"))?;
    test_file
        .write_all(b"ruby-client")
        .map_err(|error| format!("Directory is not writable: {error}"))?;
    drop(test_file);
    std::fs::remove_file(&test_path)
        .map_err(|error| format!("Unable to clean up directory test: {error}"))?;
    Ok(())
}

fn download_directory_config_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?;
    Ok(app_data
        .join("blocklauncher")
        .join("config")
        .join("download-directory.json"))
}

fn java_config_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?;
    Ok(app_data
        .join("blocklauncher")
        .join("config")
        .join("java.json"))
}

fn read_java_configuration(app: &tauri::AppHandle) -> Result<JavaConfiguration, String> {
    let path = java_config_path(app)?;
    if !path.exists() {
        return Ok(JavaConfiguration {
            min_ram_mb: 512,
            max_ram_mb: 2048,
            executable: String::new(),
            jvm_args: default_jvm_arguments(),
            skip_checks: false,
            auto_select: true,
            auto_download: false,
        });
    }

    let bytes = std::fs::read(&path)
        .map_err(|error| format!("Unable to read Java configuration: {error}"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Unable to parse Java configuration: {error}"))
}

fn write_java_configuration(
    app: &tauri::AppHandle,
    configuration: &JavaConfiguration,
) -> Result<(), String> {
    let path = java_config_path(app)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Unable to create Java settings directory: {error}"))?;
    }
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(configuration)
            .map_err(|error| format!("Unable to serialize Java configuration: {error}"))?,
    )
    .map_err(|error| format!("Unable to save Java configuration: {error}"))
}

fn managed_java_registry_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?;
    Ok(app_data
        .join("blocklauncher")
        .join("config")
        .join("managed-java-runtimes.json"))
}

fn read_managed_java_runtimes(app: &tauri::AppHandle) -> Result<Vec<ManagedJavaRuntime>, String> {
    let path = managed_java_registry_path(app)?;
    if !path.exists() {
        return Ok(vec![]);
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("Unable to read managed Java registry: {error}"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Unable to parse managed Java registry: {error}"))
}

fn write_managed_java_runtimes(
    app: &tauri::AppHandle,
    runtimes: &[ManagedJavaRuntime],
) -> Result<(), String> {
    let path = managed_java_registry_path(app)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Unable to create Java registry directory: {error}"))?;
    }
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(runtimes)
            .map_err(|error| format!("Unable to serialize managed Java registry: {error}"))?,
    )
    .map_err(|error| format!("Unable to save managed Java registry: {error}"))
}

fn default_download_directory(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?;
    Ok(app_data.join("blocklauncher").join("downloads"))
}

fn validate_download_directory(path: &Path) -> Result<(), String> {
    validate_directory(path).map_err(|error| format!("Download directory: {error}"))
}

fn read_download_directory(app: &tauri::AppHandle) -> Result<DownloadDirectorySettings, String> {
    let config_path = download_directory_config_path(app)?;
    if config_path.exists() {
        let bytes = std::fs::read(&config_path)
            .map_err(|error| format!("Unable to read download directory configuration: {error}"))?;
        let config: DownloadDirectoryConfig = serde_json::from_slice(&bytes).map_err(|error| {
            format!("Unable to parse download directory configuration: {error}")
        })?;
        let directory = PathBuf::from(config.directory);
        validate_download_directory(&directory)?;
        return Ok(DownloadDirectorySettings {
            directory: directory.to_string_lossy().to_string(),
            is_custom: true,
        });
    }

    let directory = default_download_directory(app)?;
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Unable to create the default download directory: {error}"))?;
    validate_download_directory(&directory)?;
    Ok(DownloadDirectorySettings {
        directory: directory.to_string_lossy().to_string(),
        is_custom: false,
    })
}

fn read_proxy_settings(app: &tauri::AppHandle) -> Result<ProxySettings, String> {
    let path = proxy_config_path(app)?;
    if !path.exists() {
        return Ok(ProxySettings {
            proxy_type: "none".to_string(),
            host: "127.0.0.1".to_string(),
            port: 8080,
            authentication: false,
            username: String::new(),
        });
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("Unable to read proxy configuration: {error}"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Unable to parse proxy configuration: {error}"))
}

fn validate_proxy_settings(settings: &ProxySettings) -> Result<(), String> {
    if !matches!(
        settings.proxy_type.as_str(),
        "system" | "none" | "http" | "socks5"
    ) {
        return Err("Unsupported proxy type.".to_string());
    }
    if settings.proxy_type == "http" || settings.proxy_type == "socks5" {
        if settings.host.trim().is_empty() {
            return Err("Proxy address is required.".to_string());
        }
        if settings.host.contains(['/', '@', ':']) {
            return Err("Enter a hostname or IP address without a scheme or port.".to_string());
        }
        if settings.port == 0 {
            return Err("Proxy port must be between 1 and 65535.".to_string());
        }
        if settings.authentication && settings.username.trim().is_empty() {
            return Err("Proxy username is required when authentication is enabled.".to_string());
        }
    }
    Ok(())
}

fn system_proxy_url() -> Result<Option<String>, String> {
    if !cfg!(target_os = "macos") {
        return Ok(None);
    }
    let output = Command::new("scutil")
        .arg("--proxy")
        .output()
        .map_err(|error| format!("Unable to read macOS system proxy settings: {error}"))?;
    if !output.status.success() {
        return Err("Unable to read macOS system proxy settings.".to_string());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let enabled = |key: &str| {
        text.lines()
            .find(|line| line.contains(key))
            .and_then(|line| line.split_once(':'))
            .and_then(|(_, value)| value.trim().parse::<u8>().ok())
            == Some(1)
    };
    let value = |key: &str| {
        text.lines()
            .find(|line| line.contains(key))
            .and_then(|line| line.split_once(':'))
            .map(|(_, value)| value.trim().to_string())
    };
    if enabled("HTTPEnable") {
        let host = value("HTTPProxy").unwrap_or_default();
        let port = value("HTTPPort").unwrap_or_default();
        if !host.is_empty() && !port.is_empty() {
            return Ok(Some(format!("http://{host}:{port}")));
        }
    }
    if enabled("HTTPSEnable") {
        let host = value("HTTPSProxy").unwrap_or_default();
        let port = value("HTTPSPort").unwrap_or_default();
        if !host.is_empty() && !port.is_empty() {
            return Ok(Some(format!("http://{host}:{port}")));
        }
    }
    if enabled("SOCKSEnable") {
        let host = value("SOCKSProxy").unwrap_or_default();
        let port = value("SOCKSPort").unwrap_or_default();
        if !host.is_empty() && !port.is_empty() {
            return Ok(Some(format!("socks5://{host}:{port}")));
        }
    }
    Ok(None)
}

fn build_network_client(app: &tauri::AppHandle) -> Result<(reqwest::Client, String), String> {
    let settings = read_proxy_settings(app)?;
    validate_proxy_settings(&settings)?;
    let mut builder = reqwest::Client::builder();
    let active = match settings.proxy_type.as_str() {
        "none" => {
            builder = builder.no_proxy();
            "No Proxy".to_string()
        }
        "system" => {
            if cfg!(target_os = "macos") {
                match system_proxy_url()? {
                    Some(url) => {
                        let proxy = reqwest::Proxy::all(&url)
                            .map_err(|error| format!("Invalid system proxy: {error}"))?;
                        builder = builder.proxy(proxy);
                        format!("System Default · {url}")
                    }
                    None => {
                        builder = builder.no_proxy();
                        "System Default · Direct".to_string()
                    }
                }
            } else {
                "System Default · Environment".to_string()
            }
        }
        "http" | "socks5" => {
            let scheme = if settings.proxy_type == "http" {
                "http"
            } else {
                "socks5"
            };
            let url = format!("{}://{}:{}", scheme, settings.host, settings.port);
            let mut proxy = reqwest::Proxy::all(&url)
                .map_err(|error| format!("Invalid proxy address: {error}"))?;
            if settings.authentication {
                let password = secure_entry("proxy.password")?
                    .get_password()
                    .map_err(|error| format!("Unable to read proxy password: {error}"))?;
                proxy = proxy.basic_auth(&settings.username, &password);
            }
            builder = builder.proxy(proxy);
            format!(
                "{} · {}:{}",
                if settings.proxy_type == "http" {
                    "HTTP"
                } else {
                    "SOCKS5"
                },
                settings.host,
                settings.port
            )
        }
        _ => unreachable!(),
    };
    let client = builder
        .build()
        .map_err(|error| format!("Unable to create network client: {error}"))?;
    Ok((client, active))
}

#[tauri::command]
async fn apply_proxy_settings(
    app: tauri::AppHandle,
    settings: ProxySettings,
) -> Result<String, String> {
    validate_proxy_settings(&settings)?;
    let path = proxy_config_path(&app)?;
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| format!("Unable to create proxy configuration directory: {error}"))?;
    }
    tokio::fs::write(
        &path,
        serde_json::to_vec_pretty(&settings)
            .map_err(|error| format!("Unable to serialize proxy configuration: {error}"))?,
    )
    .await
    .map_err(|error| format!("Unable to save proxy configuration: {error}"))?;
    Ok(build_network_client(&app)?.1)
}

#[tauri::command]
async fn test_proxy_connection(app: tauri::AppHandle) -> Result<ProxyTestResult, String> {
    let (client, active) = build_network_client(&app)?;
    let response = client
        .get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")
        .send()
        .await
        .map_err(|error| format!("Proxy connection failed: {error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "Proxy connection returned HTTP {}",
            status.as_u16()
        ));
    }
    Ok(ProxyTestResult {
        status: status.as_u16(),
        active,
    })
}

fn validate_metadata_url(url: &str) -> Result<reqwest::Url, String> {
    let parsed =
        reqwest::Url::parse(url).map_err(|_| "Enter a valid metadata server URL.".to_string())?;
    if parsed.scheme() != "https" && parsed.scheme() != "http" {
        return Err("Metadata server URLs must use HTTP or HTTPS.".to_string());
    }
    if parsed.host().is_none() {
        return Err("Metadata server URL is missing a host.".to_string());
    }
    Ok(parsed)
}

fn secure_entry(key: &str) -> Result<Entry, String> {
    validate_secret_key(key)?;
    Entry::new(SECURE_SERVICE, key)
        .map_err(|error| format!("Unable to access secure storage: {error}"))
}

fn accounts_config_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?;
    Ok(app_data
        .join("blocklauncher")
        .join("config")
        .join("accounts.json"))
}

fn read_accounts(app: &tauri::AppHandle) -> Result<Vec<AccountRecord>, String> {
    let path = accounts_config_path(app)?;
    if !path.exists() {
        return Ok(vec![]);
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("Unable to read account configuration: {error}"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Unable to parse account configuration: {error}"))
}

fn write_accounts(app: &tauri::AppHandle, accounts: &[AccountRecord]) -> Result<(), String> {
    let path = accounts_config_path(app)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            format!("Unable to create account configuration directory: {error}")
        })?;
    }
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(accounts)
            .map_err(|error| format!("Unable to serialize account configuration: {error}"))?,
    )
    .map_err(|error| format!("Unable to save account configuration: {error}"))
}

fn ely_account_config_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?;
    Ok(app_data
        .join("blocklauncher")
        .join("config")
        .join("ely-account.json"))
}

fn read_ely_account(app: &tauri::AppHandle) -> Result<Option<ElyAccountRecord>, String> {
    let path = ely_account_config_path(app)?;
    if !path.exists() {
        return Ok(None);
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("Unable to read Ely account configuration: {error}"))?;
    serde_json::from_slice(&bytes)
        .map(|account| Some(account))
        .map_err(|error| format!("Unable to parse Ely account configuration: {error}"))
}

fn write_ely_account(app: &tauri::AppHandle, account: &ElyAccountRecord) -> Result<(), String> {
    let path = ely_account_config_path(app)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Unable to create Ely account directory: {error}"))?;
    }
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(account)
            .map_err(|error| format!("Unable to serialize Ely account: {error}"))?,
    )
    .map_err(|error| format!("Unable to save Ely account: {error}"))
}

fn clear_ely_account(app: &tauri::AppHandle) -> Result<(), String> {
    let path = ely_account_config_path(app)?;
    if path.exists() {
        std::fs::remove_file(&path)
            .map_err(|error| format!("Unable to remove Ely account: {error}"))?;
    }
    for key in ["ely.account.accessToken", "ely.account.refreshToken"] {
        match secure_entry(key)?.delete_credential() {
            Ok(()) => {}
            Err(keyring::Error::NoEntry) => {}
            Err(error) => {
                return Err(format!("Unable to remove Ely credential: {error}"));
            }
        }
    }
    Ok(())
}

fn minecraft_analytics_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?;
    Ok(app_data
        .join("blocklauncher")
        .join("config")
        .join("minecraft-analytics.json"))
}

fn read_minecraft_sessions(app: &tauri::AppHandle) -> Result<Vec<MinecraftSessionRecord>, String> {
    let path = minecraft_analytics_path(app)?;
    if !path.exists() {
        return Ok(vec![]);
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("Unable to read Minecraft analytics: {error}"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Unable to parse Minecraft analytics: {error}"))
}

fn minecraft_server_activity_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?;
    Ok(app_data
        .join("blocklauncher")
        .join("config")
        .join("minecraft-server-sessions.json"))
}

fn read_minecraft_server_sessions(
    app: &tauri::AppHandle,
) -> Result<Vec<MinecraftServerSessionRecord>, String> {
    let path = minecraft_server_activity_path(app)?;
    if !path.exists() {
        return Ok(vec![]);
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("Unable to read Minecraft server activity: {error}"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Unable to parse Minecraft server activity: {error}"))
}

fn write_minecraft_server_sessions(
    app: &tauri::AppHandle,
    sessions: &[MinecraftServerSessionRecord],
) -> Result<(), String> {
    let path = minecraft_server_activity_path(app)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Unable to create server activity directory: {error}"))?;
    }
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(sessions)
            .map_err(|error| format!("Unable to serialize server activity: {error}"))?,
    )
    .map_err(|error| format!("Unable to save server activity: {error}"))
}

fn record_minecraft_server_start(
    app: &tauri::AppHandle,
    instance_id: &str,
    server_address: &str,
) -> Result<(), String> {
    let mut sessions = read_minecraft_server_sessions(app)?;
    if sessions
        .iter()
        .any(|session| session.instance_id == instance_id && session.end_time.is_none())
    {
        return Ok(());
    }
    sessions.push(MinecraftServerSessionRecord {
        id: Uuid::new_v4().to_string(),
        instance_id: instance_id.to_string(),
        server_address: server_address.to_string(),
        start_time: timestamp(),
        end_time: None,
        duration_seconds: 0,
    });
    write_minecraft_server_sessions(app, &sessions)
}

fn record_minecraft_server_end(app: &tauri::AppHandle, instance_id: &str) -> Result<(), String> {
    let mut sessions = read_minecraft_server_sessions(app)?;
    let Some(session) = sessions
        .iter_mut()
        .find(|session| session.instance_id == instance_id && session.end_time.is_none())
    else {
        return Ok(());
    };
    let end = timestamp();
    session.end_time = Some(end);
    session.duration_seconds = end.saturating_sub(session.start_time);
    write_minecraft_server_sessions(app, &sessions)
}

fn write_minecraft_sessions(
    app: &tauri::AppHandle,
    sessions: &[MinecraftSessionRecord],
) -> Result<(), String> {
    let path = minecraft_analytics_path(app)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Unable to create Minecraft analytics directory: {error}"))?;
    }
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(sessions)
            .map_err(|error| format!("Unable to serialize Minecraft analytics: {error}"))?,
    )
    .map_err(|error| format!("Unable to save Minecraft analytics: {error}"))
}

fn record_minecraft_session_start(
    app: &tauri::AppHandle,
    record: &InstanceRecord,
) -> Result<String, String> {
    let id = Uuid::new_v4().to_string();
    let mut sessions = read_minecraft_sessions(app)?;
    sessions.push(MinecraftSessionRecord {
        id: id.clone(),
        instance_id: record.id.clone(),
        instance_name: record.name.clone(),
        minecraft_version: record.minecraft_version.clone(),
        loader: record.loader.clone(),
        start_time: timestamp(),
        end_time: None,
        duration_seconds: 0,
    });
    write_minecraft_sessions(app, &sessions)?;
    Ok(id)
}

fn record_minecraft_session_end(app: &tauri::AppHandle, session_id: &str) -> Result<(), String> {
    let mut sessions = read_minecraft_sessions(app)?;
    let Some(session) = sessions.iter_mut().find(|item| item.id == session_id) else {
        return Ok(());
    };
    let end = timestamp();
    session.end_time = Some(end);
    session.duration_seconds = end.saturating_sub(session.start_time);
    write_minecraft_sessions(app, &sessions)
}

fn minecraft_server_config_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?;
    Ok(app_data
        .join("blocklauncher")
        .join("config")
        .join("minecraft-servers.json"))
}

fn read_minecraft_servers(app: &tauri::AppHandle) -> Result<Vec<String>, String> {
    let path = minecraft_server_config_path(app)?;
    if !path.exists() {
        return Ok(vec![]);
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("Unable to read Minecraft server configuration: {error}"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Unable to parse Minecraft server configuration: {error}"))
}

fn write_minecraft_servers(app: &tauri::AppHandle, servers: &[String]) -> Result<(), String> {
    let path = minecraft_server_config_path(app)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Unable to create server configuration directory: {error}"))?;
    }
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(servers)
            .map_err(|error| format!("Unable to serialize server configuration: {error}"))?,
    )
    .map_err(|error| format!("Unable to save server configuration: {error}"))
}

#[tauri::command]
async fn get_minecraft_analytics(app: tauri::AppHandle) -> Result<MinecraftAnalytics, String> {
    let sessions = read_minecraft_sessions(&app)?;
    let server_sessions = read_minecraft_server_sessions(&app)?;
    let instances = list_instances(app.clone()).await?;
    let total_play_time_seconds = sessions
        .iter()
        .map(|session| session.duration_seconds)
        .sum();
    let mut version_totals = std::collections::HashMap::<String, u64>::new();
    let mut loader_totals = std::collections::HashMap::<String, u64>::new();
    for session in &sessions {
        *version_totals
            .entry(session.minecraft_version.clone())
            .or_default() += session.duration_seconds;
        *loader_totals.entry(session.loader.clone()).or_default() += session.duration_seconds;
    }
    let mut most_played_versions = version_totals.into_iter().collect::<Vec<_>>();
    most_played_versions.sort_by(|left, right| right.1.cmp(&left.1));
    let mut most_used_loaders = loader_totals.into_iter().collect::<Vec<_>>();
    most_used_loaders.sort_by(|left, right| right.1.cmp(&left.1));
    let mut recent_instances = instances
        .iter()
        .filter_map(|instance| {
            instance
                .last_played
                .map(|time| (time, instance.name.clone()))
        })
        .collect::<Vec<_>>();
    recent_instances.sort_by(|left, right| right.0.cmp(&left.0));
    let recent_instances = recent_instances
        .into_iter()
        .take(5)
        .map(|(_, name)| name)
        .collect();
    let mut instance_totals = std::collections::HashMap::<String, u64>::new();
    for session in &sessions {
        *instance_totals
            .entry(session.instance_name.clone())
            .or_default() += session.duration_seconds;
    }
    let mut most_used_instances = instance_totals.into_iter().collect::<Vec<_>>();
    most_used_instances.sort_by(|left, right| right.1.cmp(&left.1));
    let now = timestamp();
    let mut weekly = vec![];
    for offset in (0..7).rev() {
        let day_start = now.saturating_sub(offset * 86400);
        let day = day_start / 86400 * 86400;
        let seconds = sessions
            .iter()
            .filter(|session| session.start_time / 86400 * 86400 == day)
            .map(|session| session.duration_seconds)
            .sum();
        let label = chrono_label(day);
        weekly.push((label, seconds));
    }
    let mut monthly = vec![];
    let today = chrono::Utc::now().date_naive();
    for offset in (0..6).rev() {
        let month = today
            .checked_sub_months(chrono::Months::new(offset))
            .unwrap_or(today);
        let month_key = format!("{}-{:02}", month.year(), month.month());
        monthly.push((
            month.format("%b").to_string(),
            sessions
                .iter()
                .filter(|session| {
                    chrono::DateTime::<chrono::Utc>::from_timestamp(session.start_time as i64, 0)
                        .map(|date| format!("{}-{:02}", date.year(), date.month()) == month_key)
                        .unwrap_or(false)
                })
                .map(|session| session.duration_seconds)
                .sum(),
        ));
    }
    let mut server_totals = std::collections::HashMap::<String, u64>::new();
    for session in &server_sessions {
        *server_totals
            .entry(session.server_address.clone())
            .or_default() += session.duration_seconds;
    }
    let mut most_played_servers = server_totals.into_iter().collect::<Vec<_>>();
    most_played_servers.sort_by(|left, right| right.1.cmp(&left.1));
    let mut recent_servers = server_sessions
        .iter()
        .filter_map(|session| {
            session
                .end_time
                .map(|time| (time, session.server_address.clone()))
        })
        .collect::<Vec<_>>();
    recent_servers.sort_by(|left, right| right.0.cmp(&left.0));
    let recent_servers = recent_servers
        .into_iter()
        .take(5)
        .map(|(time, address)| (address, time))
        .collect();
    let favorite_servers = read_minecraft_servers(&app)?;
    Ok(MinecraftAnalytics {
        total_play_time_seconds,
        weekly_play_time: weekly,
        monthly_play_time: monthly,
        most_played_versions,
        recent_instances,
        most_used_instances,
        most_used_loaders,
        sessions,
        favorite_servers,
        most_played_servers,
        recent_servers,
    })
}

fn chrono_label(timestamp: u64) -> String {
    let days = timestamp / 86400;
    let weekday = (days + 4) % 7;
    ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][weekday as usize].to_string()
}

#[tauri::command]
fn save_favorite_minecraft_server(
    app: tauri::AppHandle,
    server: String,
) -> Result<Vec<String>, String> {
    let server = server.trim();
    if server.is_empty() || server.contains(['\0', '\r', '\n']) {
        return Err("Enter a valid Minecraft server address.".to_string());
    }
    let mut servers = read_minecraft_servers(&app)?;
    if !servers.iter().any(|item| item.eq_ignore_ascii_case(server)) {
        servers.push(server.to_string());
        write_minecraft_servers(&app, &servers)?;
    }
    Ok(servers)
}

#[tauri::command]
fn remove_favorite_minecraft_server(
    app: tauri::AppHandle,
    server: String,
) -> Result<Vec<String>, String> {
    let mut servers = read_minecraft_servers(&app)?;
    servers.retain(|item| item != &server);
    write_minecraft_servers(&app, &servers)?;
    Ok(servers)
}

fn random_urlsafe(bytes: usize) -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(bytes)
        .map(char::from)
        .collect()
}

fn generate_oauth_challenge() -> String {
    let mut rng = rand::thread_rng();
    (0..64)
        .map(|_| format!("{:02x}", rng.r#gen::<u8>()))
        .collect()
}

fn pkce_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

struct MicrosoftAuthGuard;

impl MicrosoftAuthGuard {
    fn acquire() -> Result<Self, String> {
        if MICROSOFT_AUTH_IN_FLIGHT
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err("A Microsoft authentication attempt is already in progress.".to_string());
        }
        Ok(Self)
    }
}

impl Drop for MicrosoftAuthGuard {
    fn drop(&mut self) {
        MICROSOFT_AUTH_IN_FLIGHT.store(false, Ordering::Release);
    }
}

struct ElyAuthGuard;

impl ElyAuthGuard {
    fn acquire() -> Result<Self, String> {
        if ELY_AUTH_IN_FLIGHT
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err("An Ely.by authentication attempt is already in progress.".to_string());
        }
        Ok(Self)
    }
}

impl Drop for ElyAuthGuard {
    fn drop(&mut self) {
        ELY_AUTH_IN_FLIGHT.store(false, Ordering::Release);
    }
}

fn parse_ely_callback_url(
    callback_url: &reqwest::Url,
    expected_state: &str,
) -> Result<String, String> {
    let expected = reqwest::Url::parse(ELY_REDIRECT_URI)
        .map_err(|_| "Ely.by redirect URI was invalid.".to_string())?;
    if callback_url.scheme() != expected.scheme()
        || callback_url.host_str() != expected.host_str()
        || callback_url.port() != expected.port()
        || callback_url.path() != expected.path()
    {
        return Err("Ely.by returned an unexpected redirect URI.".to_string());
    }
    let query = callback_url
        .query_pairs()
        .collect::<std::collections::HashMap<_, _>>();
    let state = query
        .get("state")
        .map(|value| value.to_string())
        .ok_or_else(|| "Ely.by callback did not include state.".to_string())?;
    if state != expected_state {
        return Err("Ely.by callback state mismatch.".to_string());
    }
    if let Some(error) = query.get("error") {
        let description = query
            .get("error_message")
            .map(|value| value.to_string())
            .unwrap_or_else(|| "Authorization was cancelled.".to_string());
        return Err(format!(
            "Ely.by authorization failed: {error} · {description}"
        ));
    }
    query
        .get("code")
        .map(|value| value.to_string())
        .ok_or_else(|| "Ely.by callback did not include an authorization code.".to_string())
}

fn parse_ely_callback_request(request: &str, expected_state: &str) -> Result<String, String> {
    let target = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .ok_or_else(|| "Ely.by callback request target was missing.".to_string())?;
    let host = request
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("host").then_some(value.trim())
        })
        .ok_or_else(|| "Ely.by callback Host header was missing.".to_string())?;
    let callback_url = reqwest::Url::parse(&format!("http://{host}{target}"))
        .map_err(|_| "Ely.by callback URL was invalid.".to_string())?;
    parse_ely_callback_url(&callback_url, expected_state)
}

fn listen_for_ely_callback(
    listener: TcpListener,
    expected_state: &str,
    cancel: std::sync::mpsc::Receiver<()>,
) -> Result<String, String> {
    listener
        .set_nonblocking(true)
        .map_err(|error| format!("Unable to configure Ely.by callback listener: {error}"))?;
    let start = std::time::Instant::now();
    let (mut stream, _) = loop {
        match listener.accept() {
            Ok(connection) => break connection,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                if start.elapsed() > std::time::Duration::from_secs(300) {
                    return Err("Ely.by sign-in timed out.".to_string());
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(error) => {
                return Err(format!("Unable to accept Ely.by callback: {error}"));
            }
        }
        if cancel.try_recv().is_ok() {
            return Err("Ely.by sign-in was cancelled.".to_string());
        }
    };
    stream
        .set_nonblocking(false)
        .map_err(|error| format!("Unable to configure Ely.by callback connection: {error}"))?;
    let mut request = String::new();
    let mut buffer = [0_u8; 4096];
    loop {
        let read = std::io::Read::read(&mut stream, &mut buffer)
            .map_err(|error| format!("Unable to read Ely.by callback: {error}"))?;
        if read == 0 {
            break;
        }
        request.push_str(&String::from_utf8_lossy(&buffer[..read]));
        if request.contains("\r\n\r\n") {
            break;
        }
    }
    let code = parse_ely_callback_request(&request, expected_state);
    let response = if code.is_ok() {
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: 118\r\n\r\n<!doctype html><html><body><h1>Ruby Client authentication complete</h1><p>You can close this window.</p></body></html>"
    } else {
        "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: 112\r\n\r\n<!doctype html><html><body><h1>Ruby Client authentication failed</h1><p>Return to Ruby Client.</p></body></html>"
    };
    let _ = std::io::Write::write_all(&mut stream, response.as_bytes());
    code
}

fn build_ely_authorization_url(client_id: &str, state: &str) -> Result<String, String> {
    let mut url = reqwest::Url::parse(ELY_AUTHORIZATION_URL)
        .map_err(|_| "Ely.by authorization URL was invalid.".to_string())?;
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", ELY_REDIRECT_URI)
        .append_pair("response_type", "code")
        .append_pair("scope", "account_info offline_access")
        .append_pair("state", state)
        .append_pair("prompt", "select_account");
    Ok(url.to_string())
}

fn ely_oauth_credentials() -> Result<(String, String), String> {
    let client_id = match secure_entry("ely.oauth.clientId")?.get_password() {
        Ok(value) if !value.trim().is_empty() => value,
        Ok(_) | Err(keyring::Error::NoEntry) => {
            return Err("Ely.by OAuth Client ID is not configured.".to_string());
        }
        Err(error) => {
            return Err(format!("Unable to read Ely.by OAuth Client ID: {error}"));
        }
    };
    let client_secret = match secure_entry("ely.oauth.clientSecret")?.get_password() {
        Ok(value) if !value.trim().is_empty() => value,
        Ok(_) | Err(keyring::Error::NoEntry) => {
            return Err("Ely.by OAuth Client Secret is not configured.".to_string());
        }
        Err(error) => {
            return Err(format!(
                "Unable to read Ely.by OAuth Client Secret: {error}"
            ));
        }
    };
    Ok((client_id, client_secret))
}

fn parse_ely_oauth_response(
    text: &str,
    status: reqwest::StatusCode,
) -> Result<ElyOAuthToken, String> {
    if let Ok(error) = serde_json::from_str::<ElyOAuthError>(text) {
        let description = error.error_description.unwrap_or_default();
        return Err(format!(
            "Ely.by OAuth failed: {}{}",
            error.error,
            if description.is_empty() {
                String::new()
            } else {
                format!(" · {description}")
            }
        ));
    }
    if !status.is_success() {
        return Err(format!("Ely.by OAuth request failed with HTTP {status}."));
    }
    serde_json::from_str(text)
        .map_err(|error| format!("Unable to parse Ely.by OAuth response: {error}"))
}

async fn exchange_ely_code(
    client: &reqwest::Client,
    client_id: &str,
    client_secret: &str,
    code: &str,
) -> Result<ElyOAuthToken, String> {
    let response = client
        .post(ELY_TOKEN_URL)
        .form(&[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("redirect_uri", ELY_REDIRECT_URI),
            ("grant_type", "authorization_code"),
            ("code", code),
        ])
        .send()
        .await
        .map_err(|error| format!("Unable to exchange Ely.by authorization code: {error}"))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|error| format!("Unable to read Ely.by OAuth response: {error}"))?;
    parse_ely_oauth_response(&text, status)
}

async fn refresh_ely_token(
    client: &reqwest::Client,
    client_id: &str,
    client_secret: &str,
    refresh_token: &str,
) -> Result<ElyOAuthToken, String> {
    let response = client
        .post(ELY_TOKEN_URL)
        .form(&[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("scope", "account_info offline_access"),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ])
        .send()
        .await
        .map_err(|error| format!("Unable to refresh Ely.by authorization: {error}"))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|error| format!("Unable to read Ely.by refresh response: {error}"))?;
    parse_ely_oauth_response(&text, status)
}

async fn request_ely_account_info(
    client: &reqwest::Client,
    access_token: &str,
) -> Result<ElyAccountInfo, String> {
    let response = client
        .get(ELY_ACCOUNT_INFO_URL)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|error| format!("Unable to request Ely.by account information: {error}"))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|error| format!("Unable to read Ely.by account information: {error}"))?;
    if !status.is_success() {
        return Err(format!("Ely.by account request failed with HTTP {status}."));
    }
    serde_json::from_str(&text)
        .map_err(|error| format!("Unable to parse Ely.by account information: {error}"))
}

fn save_ely_tokens(access_token: &str, refresh_token: Option<&str>) -> Result<(), String> {
    secure_entry("ely.account.accessToken")?
        .set_password(access_token)
        .map_err(|error| format!("Unable to save Ely.by access token: {error}"))?;
    if let Some(refresh_token) = refresh_token {
        if !refresh_token.is_empty() {
            secure_entry("ely.account.refreshToken")?
                .set_password(refresh_token)
                .map_err(|error| format!("Unable to save Ely.by refresh token: {error}"))?;
        }
    }
    Ok(())
}

fn ely_account_id(value: &serde_json::Value) -> Result<String, String> {
    if let Some(id) = value.as_i64() {
        return Ok(id.to_string());
    }
    if let Some(id) = value.as_u64() {
        return Ok(id.to_string());
    }
    value
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "Ely.by account ID was invalid.".to_string())
}

async fn verify_ely_account(
    app: &tauri::AppHandle,
    account: ElyAccountRecord,
) -> Result<Option<ElyAccountRecord>, String> {
    let (client_id, client_secret) = ely_oauth_credentials()?;
    let client = build_network_client(app)?.0;
    let access_token = match secure_entry("ely.account.accessToken")?.get_password() {
        Ok(value) => value,
        Err(keyring::Error::NoEntry) => String::new(),
        Err(error) => return Err(format!("Unable to read Ely.by access token: {error}")),
    };
    let info = if access_token.is_empty() {
        Err("Missing access token".to_string())
    } else {
        request_ely_account_info(&client, &access_token).await
    };
    let info =
        match info {
            Ok(info) => info,
            Err(_) => {
                let refresh_token = match secure_entry("ely.account.refreshToken")?.get_password() {
                    Ok(value) => value,
                    Err(keyring::Error::NoEntry) => {
                        clear_ely_account(app)?;
                        return Ok(None);
                    }
                    Err(error) => {
                        return Err(format!("Unable to read Ely.by refresh token: {error}"));
                    }
                };
                let refreshed =
                    match refresh_ely_token(&client, &client_id, &client_secret, &refresh_token)
                        .await
                    {
                        Ok(token) => token,
                        Err(_) => {
                            clear_ely_account(app)?;
                            return Ok(None);
                        }
                    };
                save_ely_tokens(&refreshed.access_token, Some(&refresh_token))?;
                request_ely_account_info(&client, &refreshed.access_token).await?
            }
        };
    let id = ely_account_id(&info.id)?;
    if id != account.id || info.username != account.username || info.uuid != account.uuid {
        clear_ely_account(app)?;
        return Ok(None);
    }
    let mut verified = account;
    verified.last_verified = timestamp();
    write_ely_account(app, &verified)?;
    Ok(Some(verified))
}

#[tauri::command]
fn get_ely_oauth_status(_app: tauri::AppHandle) -> Result<ElyOAuthStatus, String> {
    let client_id = match secure_entry("ely.oauth.clientId")?.get_password() {
        Ok(value) => value,
        Err(keyring::Error::NoEntry) => String::new(),
        Err(error) => return Err(format!("Unable to read Ely.by OAuth Client ID: {error}")),
    };
    let secret_configured = match secure_entry("ely.oauth.clientSecret")?.get_password() {
        Ok(value) => !value.trim().is_empty(),
        Err(keyring::Error::NoEntry) => false,
        Err(error) => {
            return Err(format!(
                "Unable to read Ely.by OAuth Client Secret: {error}"
            ));
        }
    };
    Ok(ElyOAuthStatus {
        configured: !client_id.trim().is_empty() && secret_configured,
        client_id,
        redirect_uri: ELY_REDIRECT_URI.to_string(),
    })
}

#[tauri::command]
fn configure_ely_oauth(client_id: String, client_secret: String) -> Result<ElyOAuthStatus, String> {
    let client_id = client_id.trim();
    let client_secret = client_secret.trim();
    if client_id.is_empty() || client_secret.is_empty() {
        return Err("Ely.by OAuth Client ID and Client Secret are required.".to_string());
    }
    if !client_id
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
    {
        return Err("Ely.by OAuth Client ID contains unsupported characters.".to_string());
    }
    secure_entry("ely.oauth.clientId")?
        .set_password(client_id)
        .map_err(|error| format!("Unable to save Ely.by OAuth Client ID: {error}"))?;
    secure_entry("ely.oauth.clientSecret")?
        .set_password(client_secret)
        .map_err(|error| format!("Unable to save Ely.by OAuth Client Secret: {error}"))?;
    Ok(ElyOAuthStatus {
        configured: true,
        client_id: client_id.to_string(),
        redirect_uri: ELY_REDIRECT_URI.to_string(),
    })
}

#[tauri::command]
async fn start_ely_auth(app: tauri::AppHandle) -> Result<ElyAccountRecord, String> {
    let _auth_guard = ElyAuthGuard::acquire()?;
    let (client_id, client_secret) = ely_oauth_credentials()?;
    let state = random_urlsafe(32);
    let listener = TcpListener::bind("127.0.0.1:8787")
        .map_err(|error| format!("Unable to bind Ely.by callback listener: {error}"))?;
    let auth_url = build_ely_authorization_url(&client_id, &state)?;
    let callback_state = state.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    let (cancel_sender, cancel_receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = listen_for_ely_callback(listener, &callback_state, cancel_receiver);
        let _ = sender.send(result);
    });
    if let Err(error) = tauri_plugin_opener::open_url(&auth_url, None::<&str>) {
        let _ = cancel_sender.send(());
        return Err(format!("Unable to open Ely.by authorization: {error}"));
    }
    let callback = tauri::async_runtime::spawn_blocking(move || {
        receiver.recv_timeout(std::time::Duration::from_secs(300))
    })
    .await
    .map_err(|error| format!("Ely.by callback task failed: {error}"))?;
    let callback = callback.map_err(|_| {
        let _ = cancel_sender.send(());
        "Ely.by sign-in timed out or was cancelled.".to_string()
    })?;
    let code = callback?;
    let client = build_network_client(&app)?.0;
    let token = exchange_ely_code(&client, &client_id, &client_secret, &code).await?;
    let info = request_ely_account_info(&client, &token.access_token).await?;
    let account = ElyAccountRecord {
        id: ely_account_id(&info.id)?,
        username: info.username,
        uuid: info.uuid,
        last_verified: timestamp(),
    };
    save_ely_tokens(
        &token.access_token,
        (!token.refresh_token.is_empty()).then_some(token.refresh_token.as_str()),
    )?;
    write_ely_account(&app, &account)?;
    Ok(account)
}

#[tauri::command]
async fn get_ely_account_state(app: tauri::AppHandle) -> Result<ElyAccountState, String> {
    let Some(account) = read_ely_account(&app)? else {
        return Ok(ElyAccountState {
            account: None,
            message: "Ely.by account is not connected.".to_string(),
        });
    };
    match verify_ely_account(&app, account).await {
        Ok(account) => {
            let connected = account.is_some();
            Ok(ElyAccountState {
                account,
                message: if connected {
                    "Ely.by account is connected.".to_string()
                } else {
                    "Ely.by authorization has expired or was revoked.".to_string()
                },
            })
        }
        Err(error) => {
            clear_ely_account(&app).map_err(|clear_error| {
                format!("{error}; unable to clear invalid Ely.by account: {clear_error}")
            })?;
            Ok(ElyAccountState {
                account: None,
                message: error,
            })
        }
    }
}

#[tauri::command]
fn disconnect_ely_account(app: tauri::AppHandle) -> Result<ElyAccountState, String> {
    clear_ely_account(&app)?;
    Ok(ElyAccountState {
        account: None,
        message: "Ely.by account disconnected.".to_string(),
    })
}

fn parse_localhost_callback_url(
    callback_url: &reqwest::Url,
    expected_state: &str,
    redirect_uri: &str,
) -> Result<String, String> {
    let expected = reqwest::Url::parse(redirect_uri).map_err(|_| {
        stage_error(
            MicrosoftAuthStage::BrowserCallback,
            "Runtime redirect URI was invalid.",
        )
    })?;
    if callback_url.scheme() != expected.scheme()
        || callback_url.host_str() != expected.host_str()
        || callback_url.port() != expected.port()
        || callback_url.path() != expected.path()
    {
        return Err(stage_error(
            MicrosoftAuthStage::MicrosoftTokenExchange,
            "Microsoft returned an unexpected redirect URI.",
        ));
    }
    let query = callback_url
        .query_pairs()
        .collect::<std::collections::HashMap<_, _>>();
    let state = query
        .get("state")
        .map(|value| value.to_string())
        .ok_or_else(|| {
            stage_error(
                MicrosoftAuthStage::MicrosoftTokenExchange,
                "Microsoft callback did not include state.",
            )
        })?;
    if state != expected_state {
        return Err(stage_error(
            MicrosoftAuthStage::MicrosoftTokenExchange,
            "Microsoft callback state mismatch.",
        ));
    }
    if let Some(error) = query.get("error") {
        let description = query
            .get("error_description")
            .map(|value| value.to_string())
            .unwrap_or_else(|| "Authentication was cancelled.".to_string());
        return Err(stage_error(
            MicrosoftAuthStage::MicrosoftTokenExchange,
            format!("Microsoft authentication failed: {error} · {description}"),
        ));
    }
    let code = query
        .get("code")
        .map(|value| value.to_string())
        .ok_or_else(|| {
            stage_error(
                MicrosoftAuthStage::MicrosoftTokenExchange,
                "Microsoft callback did not include an authorization code.",
            )
        })?;
    Ok(code)
}

fn parse_callback_request(
    request: &str,
    expected_state: &str,
    redirect_uri: &str,
) -> Result<String, String> {
    let request_line = request.lines().next().ok_or_else(|| {
        stage_error(
            MicrosoftAuthStage::BrowserCallback,
            "Callback request was empty.",
        )
    })?;
    let target = request_line.split_whitespace().nth(1).ok_or_else(|| {
        stage_error(
            MicrosoftAuthStage::BrowserCallback,
            "Callback request target was missing.",
        )
    })?;
    let host = request
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("host").then_some(value.trim())
        })
        .ok_or_else(|| {
            stage_error(
                MicrosoftAuthStage::BrowserCallback,
                "Callback request Host header was missing.",
            )
        })?;
    let callback_url = reqwest::Url::parse(&format!("http://{host}{target}")).map_err(|_| {
        stage_error(
            MicrosoftAuthStage::BrowserCallback,
            "Callback URL was invalid.",
        )
    })?;
    parse_localhost_callback_url(&callback_url, expected_state, redirect_uri)
}

fn listen_for_callback(
    listener: TcpListener,
    expected_state: &str,
    redirect_uri: &str,
    cancel: std::sync::mpsc::Receiver<()>,
) -> Result<String, String> {
    listener.set_nonblocking(true).map_err(|error| {
        stage_error(
            MicrosoftAuthStage::BrowserCallback,
            format!("Unable to configure callback listener: {error}"),
        )
    })?;
    let start = std::time::Instant::now();
    let (mut stream, _) = loop {
        match listener.accept() {
            Ok(connection) => break connection,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                if start.elapsed() > std::time::Duration::from_secs(300) {
                    return Err(stage_error(
                        MicrosoftAuthStage::BrowserCallback,
                        "Microsoft sign-in timed out.",
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(error) => {
                return Err(stage_error(
                    MicrosoftAuthStage::BrowserCallback,
                    format!("Unable to accept callback connection: {error}"),
                ));
            }
        }
        if cancel.try_recv().is_ok() {
            return Err(stage_error(
                MicrosoftAuthStage::BrowserCallback,
                "Microsoft sign-in was cancelled.",
            ));
        }
    };
    stream.set_nonblocking(false).map_err(|error| {
        stage_error(
            MicrosoftAuthStage::BrowserCallback,
            format!("Unable to configure callback connection: {error}"),
        )
    })?;
    let mut request = String::new();
    let mut buffer = [0_u8; 4096];
    loop {
        let read = std::io::Read::read(&mut stream, &mut buffer).map_err(|error| {
            stage_error(
                MicrosoftAuthStage::BrowserCallback,
                format!("Unable to read callback request: {error}"),
            )
        })?;
        if read == 0 {
            break;
        }
        request.push_str(&String::from_utf8_lossy(&buffer[..read]));
        if request.contains("\r\n\r\n") {
            break;
        }
    }
    let code = parse_callback_request(&request, expected_state, redirect_uri);
    let response = if code.is_ok() {
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: 118\r\n\r\n<!doctype html><html><body><h1>Ruby Client authentication complete</h1><p>You can close this window.</p></body></html>"
    } else {
        "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: 112\r\n\r\n<!doctype html><html><body><h1>Ruby Client authentication failed</h1><p>Return to Ruby Client.</p></body></html>"
    };
    let _ = std::io::Write::write_all(&mut stream, response.as_bytes());
    code
}

fn microsoft_client_id() -> Result<String, String> {
    match secure_entry("services.microsoftClientId")?.get_password() {
        Ok(value) if !value.trim().is_empty() => Ok(value),
        Ok(_) => Ok(DEFAULT_MICROSOFT_CLIENT_ID.to_string()),
        Err(keyring::Error::NoEntry) => Ok(DEFAULT_MICROSOFT_CLIENT_ID.to_string()),
        Err(error) => Err(stage_error(
            MicrosoftAuthStage::ApplicationConfiguration,
            format!("Unable to read Microsoft Client ID: {error}"),
        )),
    }
}

#[derive(Clone, Copy, Debug)]
enum MicrosoftAuthStage {
    ApplicationConfiguration,
    BrowserCallback,
    MicrosoftAuthorization,
    MicrosoftTokenExchange,
    MicrosoftTokenRefresh,
    XboxAuthentication,
    XstsAuthentication,
    MinecraftToken,
    MinecraftEntitlement,
    MinecraftProfile,
}

impl MicrosoftAuthStage {
    fn label(self) -> &'static str {
        match self {
            Self::ApplicationConfiguration => "Microsoft application configuration",
            Self::BrowserCallback => "Browser callback listener",
            Self::MicrosoftAuthorization => "Microsoft authorization request",
            Self::MicrosoftTokenExchange => "Microsoft authorization-code exchange",
            Self::MicrosoftTokenRefresh => "Microsoft refresh token",
            Self::XboxAuthentication => "Xbox authentication",
            Self::XstsAuthentication => "XSTS authentication",
            Self::MinecraftToken => "Minecraft access token",
            Self::MinecraftEntitlement => "Minecraft entitlement",
            Self::MinecraftProfile => "Minecraft profile",
        }
    }
}

fn stage_error(stage: MicrosoftAuthStage, message: impl AsRef<str>) -> String {
    format!("{} stage failed: {}", stage.label(), message.as_ref())
}

#[derive(Clone, Debug, Deserialize)]
struct MicrosoftOAuthToken {
    access_token: String,
    refresh_token: String,
}

#[derive(Clone, Debug, Deserialize)]
struct MicrosoftOAuthError {
    error: String,
    error_description: Option<String>,
}

#[derive(Clone, Debug)]
struct MicrosoftRequest<T> {
    value: T,
}

fn parse_microsoft_oauth_response(
    text: &str,
    status: reqwest::StatusCode,
    stage: MicrosoftAuthStage,
) -> Result<MicrosoftOAuthToken, String> {
    if let Ok(error) = serde_json::from_str::<MicrosoftOAuthError>(text) {
        let description = error.error_description.unwrap_or_default();
        return Err(stage_error(
            stage,
            format!(
                "{}{}",
                error.error,
                if description.is_empty() {
                    String::new()
                } else {
                    format!(" · {description}")
                }
            ),
        ));
    }
    serde_json::from_str(text).map_err(|error| {
        stage_error(
            stage,
            format!("Invalid response (HTTP {}): {error}", status.as_u16()),
        )
    })
}

#[derive(Clone, Debug, Deserialize)]
struct MinecraftToken {
    access_token: String,
}

#[derive(Clone, Debug, Deserialize)]
struct MinecraftServiceError {
    #[serde(rename = "errorMessage")]
    error_message: Option<String>,
}

fn sanitized_minecraft_error_body(text: &str) -> String {
    let parsed = serde_json::from_str::<Value>(text);
    match parsed {
        Ok(Value::Object(mut object)) => {
            for key in [
                "access_token",
                "refresh_token",
                "identityToken",
                "authorization",
            ] {
                object.remove(key);
            }
            serde_json::to_string(&Value::Object(object))
                .unwrap_or_else(|_| "<invalid JSON>".to_string())
        }
        Ok(_) => text.chars().take(500).collect(),
        Err(_) => text.chars().take(500).collect(),
    }
}

fn minecraft_error_message(text: &str) -> Option<String> {
    serde_json::from_str::<MinecraftServiceError>(text)
        .ok()
        .and_then(|error| error.error_message)
}

#[derive(Clone, Debug, Deserialize)]
struct MinecraftEntitlements {
    items: Option<Vec<Value>>,
}

async fn exchange_microsoft_code(
    client: &reqwest::Client,
    client_id: &str,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<MicrosoftRequest<MicrosoftOAuthToken>, String> {
    let response = client
        .post(MICROSOFT_CONSUMERS_TOKEN)
        .header("Accept", "application/json")
        .form(&[
            ("client_id", client_id),
            ("code", code),
            ("code_verifier", verifier),
            ("grant_type", "authorization_code"),
            ("redirect_uri", redirect_uri),
            ("scope", MICROSOFT_OAUTH_SCOPE),
        ])
        .send()
        .await
        .map_err(|error| {
            stage_error(
                MicrosoftAuthStage::MicrosoftTokenExchange,
                format!("Network request failed: {error}"),
            )
        })?;
    let status = response.status();
    let text = response.text().await.map_err(|error| {
        stage_error(
            MicrosoftAuthStage::MicrosoftTokenExchange,
            format!("Unable to read response: {error}"),
        )
    })?;
    let value =
        parse_microsoft_oauth_response(&text, status, MicrosoftAuthStage::MicrosoftTokenExchange)?;
    Ok(MicrosoftRequest { value })
}

async fn refresh_microsoft_token(
    client: &reqwest::Client,
    client_id: &str,
    refresh_token: &str,
    redirect_uri: &str,
) -> Result<MicrosoftRequest<MicrosoftOAuthToken>, String> {
    let response = client
        .post(MICROSOFT_CONSUMERS_TOKEN)
        .header("Accept", "application/json")
        .form(&[
            ("client_id", client_id),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
            ("redirect_uri", redirect_uri),
            ("scope", MICROSOFT_OAUTH_SCOPE),
        ])
        .send()
        .await
        .map_err(|error| {
            stage_error(
                MicrosoftAuthStage::MicrosoftTokenRefresh,
                format!("Network request failed: {error}"),
            )
        })?;
    let status = response.status();
    let text = response.text().await.map_err(|error| {
        stage_error(
            MicrosoftAuthStage::MicrosoftTokenRefresh,
            format!("Unable to read response: {error}"),
        )
    })?;
    let value =
        parse_microsoft_oauth_response(&text, status, MicrosoftAuthStage::MicrosoftTokenRefresh)?;
    Ok(MicrosoftRequest { value })
}

fn build_microsoft_authorization_url(
    client_id: &str,
    redirect_uri: &str,
    challenge: &str,
    state: &str,
) -> Result<String, String> {
    let mut url = reqwest::Url::parse(MICROSOFT_CONSUMERS_AUTHORIZE).map_err(|_| {
        stage_error(
            MicrosoftAuthStage::MicrosoftAuthorization,
            "Unable to parse Microsoft authorization endpoint.",
        )
    })?;
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_mode", "query")
        .append_pair("scope", MICROSOFT_OAUTH_SCOPE)
        .append_pair("state", state)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("prompt", "select_account");
    Ok(url.to_string())
}

fn microsoft_authorization_diagnostics(authorization_url: &str) -> Result<String, String> {
    let url = reqwest::Url::parse(authorization_url).map_err(|_| {
        stage_error(
            MicrosoftAuthStage::MicrosoftAuthorization,
            "Unable to parse authorization URL for diagnostics.",
        )
    })?;
    let query = url
        .query_pairs()
        .collect::<std::collections::HashMap<_, _>>();
    let redirect_uri = query
        .get("redirect_uri")
        .map(|value| value.to_string())
        .unwrap_or_default();
    let scope = query
        .get("scope")
        .map(|value| value.to_string())
        .unwrap_or_default();
    let response_type = query
        .get("response_type")
        .map(|value| value.to_string())
        .unwrap_or_default();
    let pkce_method = query
        .get("code_challenge_method")
        .map(|value| value.to_string())
        .unwrap_or_default();
    let authority = url
        .path_segments()
        .and_then(|mut segments| segments.next())
        .unwrap_or_default();
    Ok(format!(
        "Microsoft OAuth authorization: hostname={}, path={}, authority={}, redirect_uri={}, scopes={}, response_type={}, pkce_method={}",
        url.host_str().unwrap_or_default(),
        url.path(),
        authority,
        redirect_uri,
        scope,
        response_type,
        pkce_method,
    ))
}

async fn authenticate_minecraft(
    client: &reqwest::Client,
    microsoft_access_token: &str,
) -> Result<(String, bool), String> {
    let xbl_response = client
        .post("https://user.auth.xboxlive.com/user/authenticate")
        .json(&serde_json::json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={microsoft_access_token}")
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }))
        .send()
        .await
        .map_err(|error| {
            stage_error(
                MicrosoftAuthStage::XboxAuthentication,
                format!("Network request failed: {error}"),
            )
        })?;
    if !xbl_response.status().is_success() {
        return Err(stage_error(
            MicrosoftAuthStage::XboxAuthentication,
            format!("HTTP {}", xbl_response.status().as_u16()),
        ));
    }
    let xbl: Value = xbl_response.json().await.map_err(|error| {
        stage_error(
            MicrosoftAuthStage::XboxAuthentication,
            format!("Invalid response: {error}"),
        )
    })?;
    let xbl_token = xbl["Token"].as_str().ok_or_else(|| {
        stage_error(
            MicrosoftAuthStage::XboxAuthentication,
            "Xbox response did not include a token.",
        )
    })?;
    let user_hash = xbl["DisplayClaims"]["xui"][0]["uhs"]
        .as_str()
        .ok_or_else(|| {
            stage_error(
                MicrosoftAuthStage::XboxAuthentication,
                "Xbox response did not include a user hash.",
            )
        })?;

    let xsts_response = client
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .json(&serde_json::json!({
            "Properties": {
                "SandboxId": "RETAIL",
                "UserTokens": [xbl_token]
            },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }))
        .send()
        .await
        .map_err(|error| {
            stage_error(
                MicrosoftAuthStage::XstsAuthentication,
                format!("Network request failed: {error}"),
            )
        })?;
    if !xsts_response.status().is_success() {
        return Err(stage_error(
            MicrosoftAuthStage::XstsAuthentication,
            format!("HTTP {}", xsts_response.status().as_u16()),
        ));
    }
    let xsts: Value = xsts_response.json().await.map_err(|error| {
        stage_error(
            MicrosoftAuthStage::XstsAuthentication,
            format!("Invalid response: {error}"),
        )
    })?;
    let xsts_token = xsts["Token"].as_str().ok_or_else(|| {
        stage_error(
            MicrosoftAuthStage::XstsAuthentication,
            "XSTS response did not include a token.",
        )
    })?;

    let minecraft_response = client
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&serde_json::json!({
            "identityToken": format!("XBL3.0 x={user_hash};{xsts_token}")
        }))
        .send()
        .await
        .map_err(|error| {
            stage_error(
                MicrosoftAuthStage::MinecraftToken,
                format!("Network request failed: {error}"),
            )
        })?;
    let status = minecraft_response.status();
    let response_text = minecraft_response.text().await.map_err(|error| {
        stage_error(
            MicrosoftAuthStage::MinecraftToken,
            format!("Unable to read response body: {error}"),
        )
    })?;
    if !status.is_success() {
        let error_message = minecraft_error_message(&response_text)
            .unwrap_or_else(|| "No errorMessage was returned.".to_string());
        let sanitized_body = sanitized_minecraft_error_body(&response_text);
        let invalid_app_registration = error_message
            .to_ascii_lowercase()
            .contains("invalid app registration");
        let diagnostic = format!(
            "Minecraft access token stage: HTTP {}, errorMessage={}, invalid_app_registration={}, sanitized_body={}",
            status.as_u16(),
            error_message,
            invalid_app_registration,
            sanitized_body,
        );
        if invalid_app_registration {
            return Err(stage_error(
                MicrosoftAuthStage::MinecraftToken,
                format!(
                    "{} The application requires Minecraft Services authorization.",
                    diagnostic
                ),
            ));
        }
        return Err(stage_error(MicrosoftAuthStage::MinecraftToken, diagnostic));
    }
    let minecraft: MinecraftToken = serde_json::from_str(&response_text).map_err(|error| {
        stage_error(
            MicrosoftAuthStage::MinecraftToken,
            format!("Invalid response: {error}"),
        )
    })?;
    let has_entitlement = minecraft_entitlements(client, &minecraft.access_token).await?;
    Ok((minecraft.access_token, has_entitlement))
}

async fn minecraft_entitlements(
    client: &reqwest::Client,
    access_token: &str,
) -> Result<bool, String> {
    let request_id = Uuid::new_v4();
    let response = client
        .get(format!(
            "https://api.minecraftservices.com/entitlements/license?requestId={request_id}"
        ))
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|error| {
            stage_error(
                MicrosoftAuthStage::MinecraftEntitlement,
                format!("Network request failed: {error}"),
            )
        })?;
    if !response.status().is_success() {
        return Err(stage_error(
            MicrosoftAuthStage::MinecraftEntitlement,
            format!("HTTP {}", response.status().as_u16()),
        ));
    }
    let entitlements: MinecraftEntitlements = response.json().await.map_err(|error| {
        stage_error(
            MicrosoftAuthStage::MinecraftEntitlement,
            format!("Invalid response: {error}"),
        )
    })?;
    Ok(entitlements.items.unwrap_or_default().iter().any(|item| {
        item["name"].as_str() == Some("product_minecraft")
            || item["name"].as_str() == Some("game_minecraft")
    }))
}

async fn read_minecraft_profile(
    client: &reqwest::Client,
    access_token: &str,
) -> Result<(String, String, Option<String>), String> {
    let response = client
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|error| {
            stage_error(
                MicrosoftAuthStage::MinecraftProfile,
                format!("Network request failed: {error}"),
            )
        })?;
    if !response.status().is_success() {
        return Err(stage_error(
            MicrosoftAuthStage::MinecraftProfile,
            format!("HTTP {}", response.status().as_u16()),
        ));
    }
    let profile: Value = response.json().await.map_err(|error| {
        stage_error(
            MicrosoftAuthStage::MinecraftProfile,
            format!("Invalid response: {error}"),
        )
    })?;
    let username = profile["name"].as_str().ok_or_else(|| {
        stage_error(
            MicrosoftAuthStage::MinecraftProfile,
            "Profile did not include a username.",
        )
    })?;
    let uuid = profile["id"].as_str().ok_or_else(|| {
        stage_error(
            MicrosoftAuthStage::MinecraftProfile,
            "Profile did not include a UUID.",
        )
    })?;
    let skin_url = profile["skins"][0]["url"].as_str().map(str::to_string);
    Ok((username.to_string(), uuid.to_string(), skin_url))
}

async fn authenticate_from_refresh(
    app: &tauri::AppHandle,
    account: &AccountRecord,
) -> Result<AuthenticatedAccount, String> {
    let client_id = microsoft_client_id()?;
    let refresh_token = secure_entry(&format!("account.refresh.{}", account.id))?
        .get_password()
        .map_err(|error| format!("Unable to read account refresh credential: {error}"))?;
    let (client, _) = build_network_client(app)?;
    let token = refresh_microsoft_token(
        &client,
        &client_id,
        &refresh_token,
        "http://localhost/callback",
    )
    .await?;
    let (minecraft_access_token, has_entitlement) =
        authenticate_minecraft(&client, &token.value.access_token).await?;
    let profile = read_minecraft_profile(&client, &minecraft_access_token).await;
    let mut record = account.clone();
    record.last_refreshed = timestamp();
    match profile {
        Ok((username, uuid, skin_url)) => {
            record.username = username;
            record.uuid = uuid;
            record.skin_url = skin_url;
            record.status = if has_entitlement {
                "Connected".to_string()
            } else {
                "Minecraft Java entitlement unavailable".to_string()
            };
            record.status_detail = if has_entitlement {
                "Minecraft profile and Java entitlement verified.".to_string()
            } else {
                "Microsoft authentication succeeded, but Minecraft Java entitlement was not found."
                    .to_string()
            };
        }
        Err(error) => {
            record.status = "Minecraft profile unavailable".to_string();
            record.status_detail = error;
        }
    }
    if !token.value.refresh_token.is_empty() {
        secure_entry(&format!("account.refresh.{}", account.id))?
            .set_password(&token.value.refresh_token)
            .map_err(|error| format!("Unable to update account refresh credential: {error}"))?;
    }
    Ok(AuthenticatedAccount {
        record,
        access_token: minecraft_access_token,
    })
}

#[tauri::command]
async fn start_microsoft_auth(app: tauri::AppHandle) -> Result<AccountRecord, String> {
    let _auth_guard = MicrosoftAuthGuard::acquire()?;
    let client_id = microsoft_client_id()?;
    let verifier = generate_oauth_challenge();
    let challenge = pkce_challenge(&verifier);
    let state = random_urlsafe(32);
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|error| {
        stage_error(
            MicrosoftAuthStage::BrowserCallback,
            format!("Unable to bind loopback callback listener: {error}"),
        )
    })?;
    let port = listener
        .local_addr()
        .map_err(|error| {
            stage_error(
                MicrosoftAuthStage::BrowserCallback,
                format!("Unable to read callback listener port: {error}"),
            )
        })?
        .port();
    let redirect_uri = format!("http://localhost:{port}/callback");
    let auth_request_uri =
        build_microsoft_authorization_url(&client_id, &redirect_uri, &challenge, &state)?;
    let diagnostic = microsoft_authorization_diagnostics(&auth_request_uri)?;
    append_log_entry(&app, "launcher", None, "INFO", &diagnostic)?;

    let callback_state = state.clone();
    let callback_redirect_uri = redirect_uri.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    let (cancel_sender, cancel_receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = listen_for_callback(
            listener,
            &callback_state,
            &callback_redirect_uri,
            cancel_receiver,
        );
        let _ = sender.send(result);
    });

    if let Err(error) = tauri_plugin_opener::open_url(&auth_request_uri, None::<&str>) {
        let _ = cancel_sender.send(());
        return Err(stage_error(
            MicrosoftAuthStage::BrowserCallback,
            format!("Unable to open system browser: {error}"),
        ));
    }
    let callback = tauri::async_runtime::spawn_blocking(move || {
        receiver.recv_timeout(std::time::Duration::from_secs(300))
    })
    .await
    .map_err(|error| {
        stage_error(
            MicrosoftAuthStage::BrowserCallback,
            format!("Callback task failed: {error}"),
        )
    })?;
    let callback = callback.map_err(|_| {
        let _ = cancel_sender.send(());
        stage_error(
            MicrosoftAuthStage::BrowserCallback,
            "Microsoft sign-in timed out or was cancelled.",
        )
    })?;
    let code = callback?;
    let client = build_network_client(&app)?.0;
    let token =
        exchange_microsoft_code(&client, &client_id, &code, &verifier, &redirect_uri).await?;
    let (minecraft_access_token, has_entitlement) =
        authenticate_minecraft(&client, &token.value.access_token).await?;
    let profile = read_minecraft_profile(&client, &minecraft_access_token).await;
    let now = timestamp();
    let (id, username, uuid, skin_url, status, detail) = match profile {
        Ok((username, uuid, skin_url)) => {
            let status = if has_entitlement {
                "Connected"
            } else {
                "Minecraft Java entitlement unavailable"
            };
            let detail = if has_entitlement {
                "Minecraft profile and Java entitlement verified."
            } else {
                "Microsoft authentication succeeded, but Minecraft Java entitlement was not found."
            };
            (
                uuid.clone(),
                username,
                uuid,
                skin_url,
                status.to_string(),
                detail.to_string(),
            )
        }
        Err(error) => (
            format!("microsoft-{now}"),
            "Profile unavailable".to_string(),
            String::new(),
            None,
            "Minecraft profile unavailable".to_string(),
            error,
        ),
    };
    secure_entry(&format!("account.refresh.{id}"))?
        .set_password(&token.value.refresh_token)
        .map_err(|error| format!("Unable to save account refresh credential: {error}"))?;

    let mut accounts = read_accounts(&app)?;
    let is_default = accounts.is_empty();
    if let Some(index) = accounts.iter().position(|account| account.id == id) {
        accounts[index].username = username;
        accounts[index].uuid = uuid;
        accounts[index].skin_url = skin_url;
        accounts[index].status = status;
        accounts[index].status_detail = detail;
        accounts[index].last_refreshed = now;
        accounts[index].is_default = accounts[index].is_default || is_default;
        write_accounts(&app, &accounts)?;
        return Ok(accounts[index].clone());
    }
    let record = AccountRecord {
        id,
        username,
        uuid,
        skin_url,
        status,
        status_detail: detail,
        is_default,
        last_refreshed: now,
    };
    accounts.push(record.clone());
    write_accounts(&app, &accounts)?;
    Ok(record)
}

#[tauri::command]
fn list_accounts(app: tauri::AppHandle) -> Result<Vec<AccountRecord>, String> {
    read_accounts(&app)
}

#[tauri::command]
fn set_default_account(app: tauri::AppHandle, id: String) -> Result<AccountRecord, String> {
    let mut accounts = read_accounts(&app)?;
    if !accounts.iter().any(|account| account.id == id) {
        return Err("Account was not found.".to_string());
    }
    for account in &mut accounts {
        account.is_default = account.id == id;
    }
    write_accounts(&app, &accounts)?;
    accounts
        .into_iter()
        .find(|account| account.id == id)
        .ok_or_else(|| "Account was not found.".to_string())
}

#[tauri::command]
fn remove_account(app: tauri::AppHandle, id: String) -> Result<(), String> {
    let mut accounts = read_accounts(&app)?;
    let was_default = accounts
        .iter()
        .find(|account| account.id == id)
        .map(|account| account.is_default)
        .unwrap_or(false);
    accounts.retain(|account| account.id != id);
    if was_default && !accounts.is_empty() {
        accounts[0].is_default = true;
    }
    write_accounts(&app, &accounts)?;
    match secure_entry(&format!("account.refresh.{id}"))?.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(format!("Unable to remove account credential: {error}")),
    }
}

#[tauri::command]
async fn refresh_account(app: tauri::AppHandle, id: String) -> Result<AccountRecord, String> {
    let accounts = read_accounts(&app)?;
    let account = accounts
        .iter()
        .find(|account| account.id == id)
        .cloned()
        .ok_or_else(|| "Account was not found.".to_string())?;
    match authenticate_from_refresh(&app, &account).await {
        Ok(authenticated) => {
            let mut accounts = read_accounts(&app)?;
            if let Some(existing) = accounts.iter_mut().find(|item| item.id == id) {
                *existing = authenticated.record.clone();
            }
            write_accounts(&app, &accounts)?;
            Ok(authenticated.record)
        }
        Err(error) => {
            let mut accounts = read_accounts(&app)?;
            if let Some(existing) = accounts.iter_mut().find(|item| item.id == id) {
                existing.status = if error.contains("HTTP 400") || error.contains("HTTP 401") {
                    "Authentication expired".to_string()
                } else {
                    "Authentication failed".to_string()
                };
                existing.status_detail = error;
            }
            write_accounts(&app, &accounts)?;
            accounts
                .into_iter()
                .find(|account| account.id == id)
                .ok_or_else(|| "Account was not found.".to_string())
        }
    }
}

#[tauri::command]
fn save_api_secret(key: String, value: String) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err("API credential is required.".to_string());
    }
    secure_entry(&key)?
        .set_password(value.trim())
        .map_err(|error| format!("Unable to save API credential: {error}"))
}

#[tauri::command]
fn get_api_secret(key: String) -> Result<Option<String>, String> {
    match secure_entry(&key)?.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) if key == "services.microsoftClientId" => {
            Ok(Some(DEFAULT_MICROSOFT_CLIENT_ID.to_string()))
        }
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(format!("Unable to read API credential: {error}")),
    }
}

#[tauri::command]
fn delete_api_secret(key: String) -> Result<(), String> {
    match secure_entry(&key)?.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(format!("Unable to clear API credential: {error}")),
    }
}

#[tauri::command]
async fn test_metadata_server(
    app: tauri::AppHandle,
    url: String,
) -> Result<MetadataTestResult, String> {
    let parsed = validate_metadata_url(&url)?;
    let (client, _) = build_network_client(&app)?;
    let response = client
        .get(parsed)
        .header(
            "User-Agent",
            DEFAULT_USER_AGENT.replace("$LAUNCHER_VER", "0.1"),
        )
        .send()
        .await
        .map_err(|error| format!("Unable to connect to metadata server: {error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("Metadata server returned HTTP {}", status.as_u16()));
    }
    let json: Value = response
        .json()
        .await
        .map_err(|error| format!("Metadata server returned invalid JSON: {error}"))?;
    let versions = json["versions"]
        .as_array()
        .ok_or_else(|| "Metadata server did not return a Minecraft version list.".to_string())?;
    Ok(MetadataTestResult {
        status: status.as_u16(),
        versions: versions.len(),
    })
}

#[tauri::command]
async fn upload_logs(app: tauri::AppHandle, content: String) -> Result<String, String> {
    if content.trim().is_empty() {
        return Err("There are no launcher logs to upload.".to_string());
    }
    let (client, _) = build_network_client(&app)?;
    let response = client
        .post("https://hastebin.com/documents")
        .header(
            "User-Agent",
            DEFAULT_USER_AGENT.replace("$LAUNCHER_VER", "0.1"),
        )
        .header("Content-Type", "text/plain")
        .body(sanitize_log_message(&content))
        .send()
        .await
        .map_err(|error| format!("Unable to upload logs: {error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "Log upload service returned HTTP {}",
            status.as_u16()
        ));
    }
    let json: Value = response
        .json()
        .await
        .map_err(|error| format!("Log upload service returned an invalid response: {error}"))?;
    let key = json["key"]
        .as_str()
        .ok_or_else(|| "Log upload service did not return a paste key.".to_string())?;
    Ok(format!("https://hastebin.com/{key}"))
}

fn sanitize_log_message(message: &str) -> String {
    let credentials = Regex::new(
        r#"(?i)(access[_-]?token|password|client[_-]?secret|api[_-]?key)\s*[=:]\s*(?:\"[^\"]*\"|'[^']*'|[^\s,;]+)"#,
    )
    .expect("credential redaction pattern should compile");
    let authorization = Regex::new(r"(?i)(authorization\s*[=:]\s*)(?:bearer\s+)?[^\s,;]+")
        .expect("authorization redaction pattern should compile");
    let result = credentials.replace_all(message, "$1=[REDACTED]");
    authorization
        .replace_all(&result, "$1[REDACTED]")
        .to_string()
}

fn infer_log_level(message: &str) -> &'static str {
    let upper = message.to_ascii_uppercase();
    if upper.contains("ERROR") || upper.contains("EXCEPTION") || upper.contains("FATAL") {
        "ERROR"
    } else if upper.contains("WARN") {
        "WARN"
    } else if upper.contains("DEBUG") {
        "DEBUG"
    } else {
        "INFO"
    }
}

fn log_file_path(
    app: &tauri::AppHandle,
    source: &str,
    instance_id: Option<&str>,
) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?;
    if source == "launcher" {
        Ok(app_data
            .join("blocklauncher")
            .join("logs")
            .join("launcher.log"))
    } else {
        let id = instance_id.ok_or_else(|| "An instance is required for game logs.".to_string())?;
        Ok(app_instances_dir(app)?
            .join(id)
            .join("logs")
            .join("game.log"))
    }
}

fn append_log_entry(
    app: &tauri::AppHandle,
    source: &str,
    instance_id: Option<&str>,
    level: &str,
    message: &str,
) -> Result<LogEntry, String> {
    let path = log_file_path(app, source, instance_id)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Unable to create log directory: {error}"))?;
    }
    let entry = LogEntry {
        timestamp: timestamp(),
        source: source.to_string(),
        instance_id: instance_id.map(str::to_string),
        level: level.to_string(),
        message: sanitize_log_message(message),
    };
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|error| format!("Unable to open log file: {error}"))?;
    writeln!(
        file,
        "{}",
        serde_json::to_string(&entry)
            .map_err(|error| format!("Unable to serialize log entry: {error}"))?
    )
    .map_err(|error| format!("Unable to write log entry: {error}"))?;
    app.emit("blocklauncher-log", entry.clone())
        .map_err(|error| format!("Unable to emit log entry: {error}"))?;
    Ok(entry)
}

fn emit_process_output(
    app: tauri::AppHandle,
    source: &str,
    instance_id: &str,
    reader: impl BufRead,
) {
    let source = source.to_string();
    let instance_id = instance_id.to_string();
    for line in reader.lines().map_while(Result::ok) {
        if let Some(address) = parse_minecraft_server_address(&line) {
            if let Err(error) = record_minecraft_server_start(&app, &instance_id, &address) {
                eprintln!("Unable to record Minecraft server join: {error}");
            }
        }
        let level = infer_log_level(&line);
        if let Err(error) = append_log_entry(&app, &source, Some(&instance_id), level, &line) {
            eprintln!("Unable to record Minecraft output: {error}");
        }

        fn parse_minecraft_server_address(line: &str) -> Option<String> {
            let rest = line.split_once("Connecting to ")?.1.trim();
            let address = rest
                .split_once(',')
                .map(|(address, _)| address)
                .unwrap_or(rest);
            let address = address.trim();
            (!address.is_empty()).then(|| address.to_string())
        }
    }
}

#[derive(Clone, Debug, Serialize)]
struct ToolValidation {
    exists: bool,
    kind: String,
    executable: bool,
}

fn validate_tool_path(path: &Path) -> Result<ToolValidation, String> {
    if path.as_os_str().is_empty() {
        return Err("Application path is required.".to_string());
    }
    if !path.exists() {
        return Ok(ToolValidation {
            exists: false,
            kind: "missing".to_string(),
            executable: false,
        });
    }
    let metadata = std::fs::metadata(path)
        .map_err(|error| format!("Unable to inspect application path: {error}"))?;
    let is_app_bundle = cfg!(target_os = "macos")
        && path.extension().and_then(|value| value.to_str()) == Some("app")
        && metadata.is_dir();
    let executable = if metadata.is_file() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            metadata.permissions().mode() & 0o111 != 0
        }
        #[cfg(not(unix))]
        {
            true
        }
    } else {
        false
    };
    Ok(ToolValidation {
        exists: true,
        kind: if is_app_bundle {
            "app-bundle".to_string()
        } else if metadata.is_file() {
            "executable".to_string()
        } else {
            "directory".to_string()
        },
        executable: is_app_bundle || executable,
    })
}

#[tauri::command]
fn validate_tool_path_command(path: String) -> Result<ToolValidation, String> {
    validate_tool_path(Path::new(&path))
}

#[tauri::command]
fn pick_tool_path(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let selected = app.dialog().file().blocking_pick_file();
    Ok(selected.map(|path| path.to_string()))
}

#[tauri::command]
fn pick_launcher_folder(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let selected = app.dialog().file().blocking_pick_folder();
    Ok(selected.map(|path| path.to_string()))
}

#[tauri::command]
fn get_launcher_folders(app: tauri::AppHandle) -> Result<LauncherFolderSettings, String> {
    ensure_launcher_folders(&app)
}

#[tauri::command]
async fn save_launcher_folder(
    app: tauri::AppHandle,
    key: String,
    directory: String,
) -> Result<LauncherFolderSettings, String> {
    let path = PathBuf::from(directory.trim());
    validate_directory(&path)?;
    let mut config = read_launcher_folder_config(&app)?;
    let value = path.to_string_lossy().to_string();
    match key.as_str() {
        "instances" => config.instances = Some(value),
        "templates" => config.templates = Some(value),
        "icons" => config.icons = Some(value),
        "mods" => config.mods = Some(value),
        "java" => config.java = Some(value),
        "skins" => config.skins = Some(value),
        "downloads" => config.downloads = Some(value),
        _ => return Err("Unsupported launcher folder.".to_string()),
    }
    let config_path = launcher_folders_config_path(&app)?;
    if let Some(parent) = config_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| format!("Unable to create settings directory: {error}"))?;
    }
    tokio::fs::write(
        &config_path,
        serde_json::to_vec_pretty(&config)
            .map_err(|error| format!("Unable to serialize launcher folder settings: {error}"))?,
    )
    .await
    .map_err(|error| format!("Unable to save launcher folder settings: {error}"))?;
    resolve_launcher_folders(&app)
}

#[tauri::command]
async fn reset_launcher_folder(
    app: tauri::AppHandle,
    key: String,
) -> Result<LauncherFolderSettings, String> {
    let mut config = read_launcher_folder_config(&app)?;
    match key.as_str() {
        "instances" => config.instances = None,
        "templates" => config.templates = None,
        "icons" => config.icons = None,
        "mods" => config.mods = None,
        "java" => config.java = None,
        "skins" => config.skins = None,
        "downloads" => config.downloads = None,
        _ => return Err("Unsupported launcher folder.".to_string()),
    }
    let config_path = launcher_folders_config_path(&app)?;
    if let Some(parent) = config_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| format!("Unable to create settings directory: {error}"))?;
    }
    tokio::fs::write(
        &config_path,
        serde_json::to_vec_pretty(&config)
            .map_err(|error| format!("Unable to serialize launcher folder settings: {error}"))?,
    )
    .await
    .map_err(|error| format!("Unable to reset launcher folder settings: {error}"))?;
    ensure_launcher_folders(&app)
}

#[tauri::command]
fn get_instance_directories(app: tauri::AppHandle) -> Result<Vec<InstanceDirectoryEntry>, String> {
    let path = instance_directories_config_path(&app)?;
    if !path.exists() {
        return Ok(vec![]);
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("Unable to read instance directory configuration: {error}"))?;
    let directories: Vec<String> = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Unable to parse instance directory configuration: {error}"))?;
    Ok(directories
        .into_iter()
        .map(|directory| {
            let accessible = validate_directory(Path::new(&directory)).is_ok();
            InstanceDirectoryEntry {
                directory,
                accessible,
            }
        })
        .collect())
}

#[tauri::command]
async fn add_instance_directory(
    app: tauri::AppHandle,
    directory: String,
) -> Result<Vec<InstanceDirectoryEntry>, String> {
    let selected = std::fs::canonicalize(directory.trim())
        .map_err(|error| format!("Unable to access selected directory: {error}"))?;
    validate_directory(&selected)?;
    let path = instance_directories_config_path(&app)?;
    let mut directories = if path.exists() {
        let bytes = std::fs::read(&path)
            .map_err(|error| format!("Unable to read instance directory configuration: {error}"))?;
        serde_json::from_slice(&bytes)
            .map_err(|error| format!("Unable to parse instance directory configuration: {error}"))?
    } else {
        Vec::<String>::new()
    };
    let normalized = selected.to_string_lossy().to_string();
    if directories.iter().any(|entry| {
        std::fs::canonicalize(entry)
            .map(|candidate| candidate == selected)
            .unwrap_or(false)
    }) {
        return Err("This instance directory is already registered.".to_string());
    }
    directories.push(normalized);
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| format!("Unable to create settings directory: {error}"))?;
    }
    tokio::fs::write(
        &path,
        serde_json::to_vec_pretty(&directories)
            .map_err(|error| format!("Unable to serialize instance directories: {error}"))?,
    )
    .await
    .map_err(|error| format!("Unable to save instance directories: {error}"))?;
    get_instance_directories(app)
}

#[tauri::command]
async fn remove_instance_directory(
    app: tauri::AppHandle,
    directory: String,
) -> Result<Vec<InstanceDirectoryEntry>, String> {
    let path = instance_directories_config_path(&app)?;
    if !path.exists() {
        return Ok(vec![]);
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("Unable to read instance directory configuration: {error}"))?;
    let mut directories: Vec<String> = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Unable to parse instance directory configuration: {error}"))?;
    directories.retain(|entry| entry != &directory);
    tokio::fs::write(
        &path,
        serde_json::to_vec_pretty(&directories)
            .map_err(|error| format!("Unable to serialize instance directories: {error}"))?,
    )
    .await
    .map_err(|error| format!("Unable to save instance directories: {error}"))?;
    get_instance_directories(app)
}

#[tauri::command]
fn pick_download_directory(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let selected = app.dialog().file().blocking_pick_folder();
    Ok(selected.map(|path| path.to_string()))
}

#[tauri::command]
async fn save_download_directory(
    app: tauri::AppHandle,
    directory: String,
) -> Result<DownloadDirectorySettings, String> {
    let directory = PathBuf::from(directory.trim());
    validate_download_directory(&directory)?;
    let path = download_directory_config_path(&app)?;
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| format!("Unable to create settings directory: {error}"))?;
    }
    let config = DownloadDirectoryConfig {
        directory: directory.to_string_lossy().to_string(),
    };
    tokio::fs::write(
        &path,
        serde_json::to_vec_pretty(&config)
            .map_err(|error| format!("Unable to serialize download directory settings: {error}"))?,
    )
    .await
    .map_err(|error| format!("Unable to save download directory settings: {error}"))?;
    read_download_directory(&app)
}

#[tauri::command]
async fn reset_download_directory(
    app: tauri::AppHandle,
) -> Result<DownloadDirectorySettings, String> {
    let path = download_directory_config_path(&app)?;
    if path.exists() {
        tokio::fs::remove_file(&path)
            .await
            .map_err(|error| format!("Unable to reset download directory settings: {error}"))?;
    }
    read_download_directory(&app)
}

#[tauri::command]
fn get_download_directory(app: tauri::AppHandle) -> Result<DownloadDirectorySettings, String> {
    read_download_directory(&app)
}

#[tauri::command]
fn launch_tool(path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    let validation = validate_tool_path(&path)?;
    if !validation.exists {
        return Err("Application was not found at the configured path.".to_string());
    }
    if !validation.executable {
        return Err(
            "The configured path is not an executable file or macOS application bundle."
                .to_string(),
        );
    }

    let mut command = if validation.kind == "app-bundle" {
        let mut command = Command::new("open");
        command.arg("-a").arg(&path);
        command
    } else {
        Command::new(&path)
    };
    command
        .spawn()
        .map_err(|error| format!("Unable to launch application: {error}"))?;
    Ok(())
}

fn open_folder(path: &Path) -> Result<(), String> {
    if !path.exists() {
        std::fs::create_dir_all(path)
            .map_err(|error| format!("Unable to create folder: {error}"))?;
    }
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    Command::new(program)
        .arg(path)
        .spawn()
        .map_err(|error| format!("Unable to open folder: {error}"))?;
    Ok(())
}

fn theme_pack_root(app: &tauri::AppHandle, kind: &str) -> Result<PathBuf, String> {
    let folder = match kind {
        "theme" => "themes",
        "icon" => "icons",
        _ => return Err("Unknown appearance pack type.".to_string()),
    };
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?
        .join("blocklauncher")
        .join(folder))
}

fn validate_theme_color(value: &str) -> bool {
    let hex = Regex::new(r"^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$")
        .expect("theme hex regex should compile");
    let rgb = Regex::new(r"^rgba?\([0-9,.%\s]+\)$").expect("theme rgb regex should compile");
    hex.is_match(value) || rgb.is_match(value)
}

fn validate_icon_path(value: &str) -> bool {
    let path = Regex::new(r"^[MmLlHhVvCcSsQqTtAaZz0-9.,+\-\sEe]+$")
        .expect("icon path regex should compile");
    path.is_match(value)
}

fn read_theme_pack(directory: &Path, kind: &str) -> Result<Value, String> {
    let filename = match kind {
        "theme" => "theme.json",
        "icon" => "icon-theme.json",
        _ => return Err("Unknown appearance pack type.".to_string()),
    };
    let bytes = std::fs::read(directory.join(filename))
        .map_err(|error| format!("Unable to read appearance pack metadata: {error}"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("Unable to parse appearance pack metadata: {error}"))
}

fn validate_theme_pack(directory: &Path, kind: &str) -> Result<ThemePackInfo, String> {
    let metadata = read_theme_pack(directory, kind)?;
    if metadata["format"].as_str() != Some("ruby-client-theme") {
        return Err("Theme pack format is not supported.".to_string());
    }
    if metadata["version"].as_u64() != Some(1) {
        return Err("Theme pack version is not supported.".to_string());
    }
    let id = metadata["id"]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Theme pack ID is missing.".to_string())?;
    if safe_folder_name(id) != id {
        return Err("Theme pack ID contains unsupported characters.".to_string());
    }
    let name = metadata["name"]
        .as_str()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| "Theme pack name is missing.".to_string())?;
    let allowed = [
        "--app-background",
        "--panel",
        "--panel-light",
        "--border",
        "--muted",
        "--muted-light",
        "--text",
        "--input-background",
        "--input-text",
        "--input-placeholder",
        "--sidebar-background",
        "--dialog-background",
        "--card-background",
        "--button-background",
        "--button-text",
        "--surface-hover",
        "--accent-soft",
        "--accent-glow",
        "--accent-active",
    ];
    let tokens = metadata["tokens"]
        .as_object()
        .ok_or_else(|| "Theme pack tokens are missing.".to_string())?;
    let mut validated = std::collections::HashMap::new();
    for (key, value) in tokens {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("Theme token {key} is not supported."));
        }
        let value = value
            .as_str()
            .ok_or_else(|| format!("Theme token {key} must be a string."))?;
        if !validate_theme_color(value) {
            return Err(format!("Theme token {key} has an invalid color."));
        }
        validated.insert(key.clone(), value.to_string());
    }
    if validated.is_empty() {
        return Err("Theme pack has no tokens.".to_string());
    }
    Ok(ThemePackInfo {
        id: id.to_string(),
        name: name.to_string(),
        version: 1,
        tokens: validated,
    })
}

fn validate_icon_theme(directory: &Path) -> Result<IconThemeInfo, String> {
    let metadata = read_theme_pack(directory, "icon")?;
    if metadata["format"].as_str() != Some("ruby-client-icon-theme") {
        return Err("Icon theme format is not supported.".to_string());
    }
    if metadata["version"].as_u64() != Some(1) {
        return Err("Icon theme version is not supported.".to_string());
    }
    let id = metadata["id"]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Icon theme ID is missing.".to_string())?;
    if safe_folder_name(id) != id {
        return Err("Icon theme ID contains unsupported characters.".to_string());
    }
    let name = metadata["name"]
        .as_str()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| "Icon theme name is missing.".to_string())?;
    let icons = metadata["icons"]
        .as_object()
        .ok_or_else(|| "Icon theme icons are missing.".to_string())?;
    let supported = ["arrow", "plus", "cube", "clock", "settings"];
    let mut validated = std::collections::HashMap::new();
    for name in supported {
        let paths = icons
            .get(name)
            .and_then(Value::as_array)
            .ok_or_else(|| format!("Icon theme is missing the {name} icon."))?;
        let mut values = vec![];
        for path in paths {
            let path = path
                .as_str()
                .ok_or_else(|| format!("Icon {name} contains an invalid path."))?;
            if path.is_empty() || !validate_icon_path(path) {
                return Err(format!("Icon {name} contains an invalid path."));
            }
            values.push(path.to_string());
        }
        if values.is_empty() {
            return Err(format!("Icon {name} has no paths."));
        }
        validated.insert(name.to_string(), values);
    }
    Ok(IconThemeInfo {
        id: id.to_string(),
        name: name.to_string(),
        version: 1,
        icons: validated,
    })
}

fn validate_appearance_pack(directory: &Path, kind: &str) -> Result<Value, String> {
    match kind {
        "theme" => serde_json::to_value(validate_theme_pack(directory, kind)?)
            .map_err(|error| format!("Unable to serialize theme pack: {error}")),
        "icon" => serde_json::to_value(validate_icon_theme(directory)?)
            .map_err(|error| format!("Unable to serialize icon theme: {error}")),
        _ => Err("Unknown appearance pack type.".to_string()),
    }
}

#[tauri::command]
fn list_appearance_packs(app: tauri::AppHandle, kind: String) -> Result<Vec<Value>, String> {
    let root = theme_pack_root(&app, &kind)?;
    if !root.exists() {
        return Ok(vec![]);
    }
    let entries = std::fs::read_dir(&root)
        .map_err(|error| format!("Unable to read appearance pack folder: {error}"))?;
    let mut packs = vec![];
    for entry in entries.flatten() {
        if !entry.path().is_dir() {
            continue;
        }
        packs.push(validate_appearance_pack(&entry.path(), &kind)?);
    }
    Ok(packs)
}

#[tauri::command]
fn get_appearance_pack(app: tauri::AppHandle, kind: String, id: String) -> Result<Value, String> {
    if safe_folder_name(&id) != id {
        return Err("Appearance pack ID contains unsupported characters.".to_string());
    }
    let directory = theme_pack_root(&app, &kind)?.join(id);
    validate_appearance_pack(&directory, &kind)
}

#[tauri::command]
async fn install_appearance_pack(app: tauri::AppHandle, kind: String) -> Result<Value, String> {
    let selected = app.dialog().file().blocking_pick_folder();
    let source = selected
        .map(|path| PathBuf::from(path.to_string()))
        .ok_or_else(|| "No appearance pack folder was selected.".to_string())?;
    let info = validate_appearance_pack(&source, &kind)?;
    let id = info["id"]
        .as_str()
        .ok_or_else(|| "Appearance pack ID is missing.".to_string())?;
    let root = theme_pack_root(&app, &kind)?;
    tokio::fs::create_dir_all(&root)
        .await
        .map_err(|error| format!("Unable to create appearance pack folder: {error}"))?;
    let temporary = root.join(format!("{id}.part"));
    let destination = root.join(id);
    if temporary.exists() {
        tokio::fs::remove_dir_all(&temporary)
            .await
            .map_err(|error| format!("Unable to clear appearance pack staging folder: {error}"))?;
    }
    copy_directory(&source, &temporary).await?;
    if destination.exists() {
        tokio::fs::remove_dir_all(&destination)
            .await
            .map_err(|error| format!("Unable to replace appearance pack: {error}"))?;
    }
    tokio::fs::rename(&temporary, &destination)
        .await
        .map_err(|error| format!("Unable to finalize appearance pack: {error}"))?;
    Ok(info)
}

#[tauri::command]
fn remove_appearance_pack(app: tauri::AppHandle, kind: String, id: String) -> Result<(), String> {
    if safe_folder_name(&id) != id {
        return Err("Appearance pack ID contains unsupported characters.".to_string());
    }
    let destination = theme_pack_root(&app, &kind)?.join(id);
    if destination.exists() {
        std::fs::remove_dir_all(&destination)
            .map_err(|error| format!("Unable to remove appearance pack: {error}"))?;
    }
    Ok(())
}

#[tauri::command]
fn open_appearance_pack_folder(app: tauri::AppHandle, kind: String) -> Result<(), String> {
    let root = theme_pack_root(&app, &kind)?;
    open_folder(&root)
}

async fn fetch_json(client: &reqwest::Client, url: &str) -> Result<Value, String> {
    client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("Unable to request {url}: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Request failed for {url}: {error}"))?
        .json()
        .await
        .map_err(|error| format!("Unable to parse response from {url}: {error}"))
}

async fn download_file(
    client: &reqwest::Client,
    url: &str,
    destination: &Path,
) -> Result<(), String> {
    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| format!("Unable to create {}: {error}", parent.display()))?;
    }
    let bytes = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("Unable to request {url}: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Request failed for {url}: {error}"))?
        .bytes()
        .await
        .map_err(|error| format!("Unable to download {url}: {error}"))?;
    tokio::fs::write(destination, bytes)
        .await
        .map_err(|error| format!("Unable to write {}: {error}", destination.display()))
}

async fn download_runtime_file(
    client: &reqwest::Client,
    app: &tauri::AppHandle,
    url: &str,
    destination: &Path,
    expected_sha1: &str,
) -> Result<(), String> {
    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| format!("Unable to create runtime directory: {error}"))?;
    }

    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("Unable to download Java runtime file: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Java runtime download failed: {error}"))?;
    let total = response.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(destination)
        .await
        .map_err(|error| format!("Unable to create runtime file: {error}"))?;
    let mut hasher = Sha1::new();
    let mut downloaded = 0_u64;
    let mut response = response;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("Unable to read Java runtime download: {error}"))?
    {
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|error| format!("Unable to write Java runtime file: {error}"))?;
        downloaded += chunk.len() as u64;
        if total > 0 {
            let percent = ((downloaded * 100) / total).min(100) as u8;
            let _ = app.emit(
                "java-runtime-download-progress",
                JavaDownloadProgress {
                    percent,
                    message: "Downloading Java runtime files...".to_string(),
                },
            );
        }
    }
    file.flush()
        .await
        .map_err(|error| format!("Unable to finish Java runtime file: {error}"))?;
    let actual_sha1 = format!("{:x}", hasher.finalize());
    if actual_sha1 != expected_sha1.to_lowercase() {
        return Err(format!(
            "Java runtime checksum mismatch (expected {}, received {}).",
            expected_sha1, actual_sha1
        ));
    }
    Ok(())
}

fn safe_runtime_file_path(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let relative = Path::new(relative);
    if relative.is_absolute()
        || relative
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err("Runtime manifest contains an unsafe file path.".to_string());
    }
    Ok(root.join(relative))
}

async fn mojang_runtime_manifest(
    app: &tauri::AppHandle,
    minecraft_version: &str,
) -> Result<(u64, String, Value), String> {
    let required_major = required_java_major_from_mojang(app, minecraft_version).await?;
    let component = runtime_component_for_major(required_major);
    let (client, _) = build_network_client(app)?;
    const ECOSYSTEM_URL: &str =
        "https://launchermeta.mojang.com/v1/products/java-runtime/2/ecosystem.json";
    let ecosystem = fetch_json(&client, ECOSYSTEM_URL).await?;
    let platform = mojang_platform_key();
    let platform_ecosystem = ecosystem
        .get(platform)
        .ok_or_else(|| format!("Mojang has no Java runtime for platform {platform}."))?;
    let manifest_url = find_runtime_manifest_url(platform_ecosystem, component)
        .ok_or_else(|| format!("Mojang has no {component} runtime for {platform}."))?;
    let manifest = fetch_json(&client, &manifest_url).await?;
    Ok((required_major, component.to_string(), manifest))
}

#[tauri::command]
async fn available_mojang_runtimes(
    app: tauri::AppHandle,
    minecraft_version: String,
) -> Result<Vec<MojangRuntimeOption>, String> {
    let (major, component, manifest) = mojang_runtime_manifest(&app, &minecraft_version).await?;
    Ok(vec![MojangRuntimeOption {
        runtime_name: component,
        major_version: major,
        manifest_url: manifest["manifest"]["url"]
            .as_str()
            .unwrap_or("")
            .to_string(),
    }])
}

#[tauri::command]
async fn download_mojang_java(
    app: tauri::AppHandle,
    minecraft_version: String,
) -> Result<ManagedJavaRuntime, String> {
    let (major, component, manifest) = mojang_runtime_manifest(&app, &minecraft_version).await?;
    let (client, _) = build_network_client(&app)?;
    let root = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?
        .join("blocklauncher")
        .join("java-runtimes");
    tokio::fs::create_dir_all(&root)
        .await
        .map_err(|error| format!("Unable to create managed Java directory: {error}"))?;
    let id = format!("{}-{}-{}", component, major, Uuid::new_v4());
    let temporary = root.join(format!("{id}.part"));
    let final_directory = root.join(&id);
    let files = manifest["files"]
        .as_object()
        .ok_or_else(|| "Mojang runtime manifest is invalid.".to_string())?;
    let result = async {
        tokio::fs::create_dir_all(&temporary)
            .await
            .map_err(|error| format!("Unable to create runtime staging directory: {error}"))?;
        for (relative, entry) in files {
            let destination = safe_runtime_file_path(&temporary, relative)?;
            match entry["type"].as_str().unwrap_or("") {
                "directory" => {
                    tokio::fs::create_dir_all(&destination)
                        .await
                        .map_err(|error| format!("Unable to extract runtime directory: {error}"))?;
                }
                "file" => {
                    let raw = entry["downloads"]["raw"]
                        .as_object()
                        .ok_or_else(|| format!("Runtime file {relative} has no raw download."))?;
                    let url = raw["url"]
                        .as_str()
                        .ok_or_else(|| format!("Runtime file {relative} has no URL."))?;
                    let sha1 = raw["sha1"]
                        .as_str()
                        .ok_or_else(|| format!("Runtime file {relative} has no checksum."))?;
                    download_runtime_file(&client, &app, url, &destination, sha1).await?;
                }
                "symlink" => {
                    #[cfg(unix)]
                    {
                        if let Some(target) = entry["target"].as_str() {
                            if let Some(parent) = destination.parent() {
                                tokio::fs::create_dir_all(parent).await.map_err(|error| {
                                    format!("Unable to create symlink directory: {error}")
                                })?;
                            }
                            std::os::unix::fs::symlink(target, &destination).map_err(|error| {
                                format!("Unable to extract runtime symlink: {error}")
                            })?;
                        }
                    }
                }
                _ => {}
            }
        }
        tokio::fs::rename(&temporary, &final_directory)
            .await
            .map_err(|error| format!("Unable to finalize Java runtime: {error}"))?;
        Ok::<(), String>(())
    }
    .await;
    if let Err(error) = result {
        let _ = tokio::fs::remove_dir_all(&temporary).await;
        return Err(error);
    }

    let executable = final_directory.join(if cfg!(target_os = "windows") {
        "bin/java.exe"
    } else {
        "bin/java"
    });
    let runtime = run_java_detection(&executable)?;
    let managed = ManagedJavaRuntime {
        id,
        name: format!("Mojang Java {major}"),
        version: runtime.version,
        vendor: runtime.vendor,
        architecture: runtime.architecture,
        executable: executable.to_string_lossy().to_string(),
        installation_location: final_directory.to_string_lossy().to_string(),
        status: "Ready".to_string(),
    };
    let mut runtimes = read_managed_java_runtimes(&app)?;
    register_managed_runtime(&mut runtimes, managed.clone());
    write_managed_java_runtimes(&app, &runtimes)?;
    let _ = app.emit(
        "java-runtime-download-progress",
        JavaDownloadProgress {
            percent: 100,
            message: "Java runtime installation complete.".to_string(),
        },
    );
    Ok(managed)
}

fn maven_path(name: &str) -> Option<String> {
    let mut parts = name.split(':');
    let group = parts.next()?;
    let artifact = parts.next()?;
    let version = parts.next()?;
    let classifier = parts.next();
    let mut path = format!("{}/{}/{}", group.replace('.', "/"), artifact, version);
    path.push('/');
    path.push_str(artifact);
    path.push('-');
    path.push_str(version);
    if let Some(classifier) = classifier {
        path.push('-');
        path.push_str(classifier);
    }

    path.push_str(".jar");
    Some(path)
}

fn extract_native_jar(jar_path: &Path, destination: &Path) -> Result<(), String> {
    let file =
        File::open(jar_path).map_err(|error| format!("Unable to open native library: {error}"))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| format!("Unable to read native library: {error}"))?;
    std::fs::create_dir_all(destination)
        .map_err(|error| format!("Unable to create natives directory: {error}"))?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("Unable to read native entry: {error}"))?;
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        if name.to_string_lossy().contains("META-INF") || entry.is_dir() {
            continue;
        }
        let output = destination.join(name);
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("Unable to create native directory: {error}"))?;
        }
        let mut output_file = File::create(output)
            .map_err(|error| format!("Unable to create native file: {error}"))?;
        std::io::copy(&mut entry, &mut output_file)
            .map_err(|error| format!("Unable to extract native file: {error}"))?;
    }
    Ok(())
}

async fn download_minecraft(
    client: &reqwest::Client,
    game_directory: &Path,
    minecraft_version: &str,
    loader: &str,
    loader_version: &str,
) -> Result<(), String> {
    let manifest = fetch_json(client, MOJANG_MANIFEST).await?;
    let version_entry = manifest["versions"]
        .as_array()
        .and_then(|versions| {
            versions
                .iter()
                .find(|entry| entry["id"].as_str() == Some(minecraft_version))
        })
        .ok_or_else(|| format!("Minecraft version {minecraft_version} is not available."))?;
    let version_url = version_entry["url"]
        .as_str()
        .ok_or_else(|| "Minecraft version metadata is missing.".to_string())?;
    let version_json = fetch_json(client, version_url).await?;

    let version_id = match loader {
        "vanilla" => minecraft_version.to_string(),
        "fabric" => format!("fabric-loader-{loader_version}-{minecraft_version}"),
        "quilt" => format!("quilt-loader-{loader_version}-{minecraft_version}"),
        _ => return Err(format!("The {loader} loader is not supported yet.")),
    };
    let version_dir = game_directory.join("versions").join(&version_id);
    tokio::fs::create_dir_all(&version_dir)
        .await
        .map_err(|error| format!("Unable to create version directory: {error}"))?;

    let client_url = version_json["downloads"]["client"]["url"]
        .as_str()
        .ok_or_else(|| "Minecraft client download URL is missing.".to_string())?;
    download_file(
        client,
        client_url,
        &version_dir.join(format!("{version_id}.jar")),
    )
    .await?;

    if loader == "vanilla" {
        tokio::fs::write(
            version_dir.join(format!("{version_id}.json")),
            serde_json::to_vec_pretty(&version_json)
                .map_err(|error| format!("Unable to serialize version metadata: {error}"))?,
        )
        .await
        .map_err(|error| format!("Unable to write version metadata: {error}"))?;
    } else {
        let profile_url = match loader {
            "fabric" => format!(
                "https://meta.fabricmc.net/v2/versions/loader/{minecraft_version}/{loader_version}/profile/json"
            ),
            "quilt" => format!(
                "https://meta.quiltmc.org/v3/versions/loader/{minecraft_version}/{loader_version}/profile/json"
            ),
            _ => unreachable!(),
        };
        let profile = fetch_json(client, &profile_url).await?;
        tokio::fs::write(
            version_dir.join(format!("{version_id}.json")),
            serde_json::to_vec_pretty(&profile)
                .map_err(|error| format!("Unable to serialize loader profile: {error}"))?,
        )
        .await
        .map_err(|error| format!("Unable to write loader profile: {error}"))?;

        if let Some(libraries) = profile["libraries"].as_array() {
            for library in libraries {
                let Some(name) = library["name"].as_str() else {
                    continue;
                };
                let Some(path) = maven_path(name) else {
                    continue;
                };
                let base_url = library["url"]
                    .as_str()
                    .unwrap_or("https://maven.fabricmc.net/");
                download_file(
                    client,
                    &format!("{}{}", base_url.trim_end_matches('/'), format!("/{path}")),
                    &game_directory.join("libraries").join(path),
                )
                .await?;
            }
        }
    }

    if let Some(libraries) = version_json["libraries"].as_array() {
        for library in libraries {
            let Some(name) = library["name"].as_str() else {
                continue;
            };
            let Some(path) = maven_path(name) else {
                continue;
            };
            let url = library["downloads"]["artifact"]["url"]
                .as_str()
                .unwrap_or("");
            if !url.is_empty() {
                download_file(client, url, &game_directory.join("libraries").join(path)).await?;
            }

            if let Some(classifiers) = library["downloads"]["classifiers"].as_object() {
                let classifier = if cfg!(target_os = "macos") {
                    if cfg!(target_arch = "aarch64") {
                        "natives-macos-arm64"
                    } else {
                        "natives-macos"
                    }
                } else if cfg!(target_os = "windows") {
                    "natives-windows"
                } else {
                    "natives-linux"
                };
                if let Some(native) = classifiers.get(classifier) {
                    let Some(native_path) = native["path"].as_str() else {
                        continue;
                    };
                    let Some(native_url) = native["url"].as_str() else {
                        continue;
                    };
                    let destination = game_directory.join("libraries").join(native_path);
                    download_file(client, native_url, &destination).await?;
                    extract_native_jar(&destination, &game_directory.join("natives"))?;
                }
            }
        }
    }

    if let Some(asset_index) = version_json["assetIndex"]["url"].as_str() {
        let asset_json = fetch_json(client, asset_index).await?;
        if let Some(objects) = asset_json["objects"].as_object() {
            for object in objects.values() {
                let Some(hash) = object["hash"].as_str() else {
                    continue;
                };
                let asset_url = format!(
                    "https://resources.download.minecraft.net/{}/{}",
                    &hash[..2],
                    hash
                );
                download_file(
                    client,
                    &asset_url,
                    &game_directory
                        .join("assets")
                        .join("objects")
                        .join(&hash[..2])
                        .join(hash),
                )
                .await?;
            }
        }
    }
    Ok(())
}

fn resolve_minecraft_arguments(
    arguments: &[Value],
    replacements: &[(String, String)],
) -> Vec<String> {
    arguments
        .iter()
        .filter_map(|argument| argument.as_str())
        .flat_map(|argument| {
            let mut resolved = argument.to_string();
            for (placeholder, value) in replacements {
                resolved = resolved.replace(&format!("${{{placeholder}}}"), value);
            }
            if resolved.contains("${") {
                None
            } else {
                Some(resolved)
            }
        })
        .collect()
}

fn validate_memory_configuration(min_ram_mb: u64, max_ram_mb: u64) -> Result<(), String> {
    if min_ram_mb < 128 {
        return Err("Minimum RAM must be at least 128 MB.".to_string());
    }
    if max_ram_mb < min_ram_mb {
        return Err("Maximum RAM must be at least minimum RAM.".to_string());
    }
    Ok(())
}

fn memory_value_to_mb(value: f64, unit: &str) -> Result<u64, String> {
    if !value.is_finite() || value < 0.0 {
        return Err("RAM values must be finite and non-negative.".to_string());
    }
    let mb = match unit {
        "MB" => value,
        "GB" => value * 1024.0,
        _ => return Err("RAM unit must be MB or GB.".to_string()),
    };
    let rounded = mb.round();
    if rounded > u64::MAX as f64 {
        return Err("RAM value is too large.".to_string());
    }
    Ok(rounded as u64)
}

fn parse_jvm_arguments(input: &str) -> Result<Vec<String>, String> {
    if input.contains('\0') {
        return Err("JVM arguments cannot contain NUL characters.".to_string());
    }

    let mut arguments = vec![];
    let mut argument = String::new();
    let mut in_quotes = false;
    let mut argument_started = false;
    let mut characters = input.chars().peekable();

    while let Some(character) = characters.next() {
        match character {
            '"' => {
                in_quotes = !in_quotes;
                argument_started = true;
            }
            '\\' if in_quotes && matches!(characters.peek(), Some('"') | Some('\\')) => {
                argument.push(characters.next().expect("peeked character should exist"));
                argument_started = true;
            }
            character if character.is_whitespace() && !in_quotes => {
                if argument_started {
                    arguments.push(std::mem::take(&mut argument));
                    argument_started = false;
                }
            }
            character => {
                argument.push(character);
                argument_started = true;
            }
        }
    }

    if in_quotes {
        return Err("JVM arguments contain an unmatched quote.".to_string());
    }
    if argument_started {
        arguments.push(argument);
    }

    for argument in &arguments {
        if argument.starts_with("-Xms") || argument.starts_with("-Xmx") {
            return Err(
                "Custom JVM arguments cannot include -Xms or -Xmx; configure RAM in Java settings."
                    .to_string(),
            );
        }
    }
    Ok(arguments)
}

fn build_java_process_arguments(
    configuration: &JavaConfiguration,
    classpath: &str,
    main_class: &str,
    game_directory: &Path,
) -> Result<Vec<String>, String> {
    validate_memory_configuration(configuration.min_ram_mb, configuration.max_ram_mb)?;
    let mut arguments = parse_jvm_arguments(&configuration.jvm_args)?;
    arguments.extend([
        format!("-Xms{}M", configuration.min_ram_mb),
        format!("-Xmx{}M", configuration.max_ram_mb),
        format!(
            "-Djava.library.path={}",
            game_directory.join("natives").to_string_lossy()
        ),
        "-Dminecraft.launcher.brand=Ruby Client".to_string(),
        "-Dminecraft.launcher.version=0.1".to_string(),
        "-cp".to_string(),
        classpath.to_string(),
        main_class.to_string(),
    ]);
    Ok(arguments)
}

fn java_runtime_candidates(
    configured: Option<PathBuf>,
    managed: Vec<PathBuf>,
    path_java: Option<PathBuf>,
) -> Vec<PathBuf> {
    let mut candidates = vec![];
    for candidate in configured.into_iter().chain(managed).chain(path_java) {
        if !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    }
    candidates
}

fn validate_java_executable(executable: &Path) -> Result<(), String> {
    let metadata = std::fs::metadata(executable)
        .map_err(|error| format!("Java executable is not accessible: {error}"))?;
    if !metadata.is_file() {
        return Err("Java executable must be a file.".to_string());
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return Err("Java executable is not executable.".to_string());
        }
    }
    Ok(())
}

fn reset_jvm_arguments(configuration: &mut JavaConfiguration) {
    configuration.jvm_args = default_jvm_arguments();
}

fn register_managed_runtime(runtimes: &mut Vec<ManagedJavaRuntime>, runtime: ManagedJavaRuntime) {
    if let Some(existing) = runtimes.iter_mut().find(|entry| entry.id == runtime.id) {
        *existing = runtime;
    } else {
        runtimes.push(runtime);
    }
}

fn remove_managed_runtime(
    runtimes: &mut Vec<ManagedJavaRuntime>,
    id: &str,
) -> Result<ManagedJavaRuntime, String> {
    let index = runtimes
        .iter()
        .position(|runtime| runtime.id == id)
        .ok_or_else(|| "Managed Java runtime was not found.".to_string())?;
    Ok(runtimes.remove(index))
}

async fn build_minecraft_command(
    app: &tauri::AppHandle,
    game_directory: &Path,
    minecraft_version: &str,
    account: &AuthenticatedAccount,
) -> Result<(Command, String), String> {
    let version_directory = game_directory.join("versions").join(minecraft_version);
    let version_json_path = version_directory.join(format!("{minecraft_version}.json"));
    let version_json: Value = serde_json::from_slice(
        &std::fs::read(&version_json_path)
            .map_err(|error| format!("Unable to read Minecraft version metadata: {error}"))?,
    )
    .map_err(|error| format!("Unable to parse Minecraft version metadata: {error}"))?;

    let main_class = version_json["mainClass"]
        .as_str()
        .ok_or_else(|| "Minecraft main class is missing.".to_string())?;
    let mut classpath = vec![
        version_directory
            .join(format!("{minecraft_version}.jar"))
            .to_string_lossy()
            .to_string(),
    ];
    if let Some(libraries) = version_json["libraries"].as_array() {
        for library in libraries {
            let Some(name) = library["name"].as_str() else {
                continue;
            };
            let Some(path) = maven_path(name) else {
                continue;
            };
            classpath.push(
                game_directory
                    .join("libraries")
                    .join(path)
                    .to_string_lossy()
                    .to_string(),
            );
        }
    }
    let separator = if cfg!(target_os = "windows") {
        ";"
    } else {
        ":"
    };

    let asset_index = version_json["assetIndex"]["id"]
        .as_str()
        .unwrap_or(minecraft_version);
    let replacements = vec![
        (
            "auth_player_name".to_string(),
            account.record.username.clone(),
        ),
        ("auth_uuid".to_string(), account.record.uuid.clone()),
        (
            "auth_access_token".to_string(),
            account.access_token.clone(),
        ),
        (
            "auth_session".to_string(),
            format!("token:{}:{}", account.access_token, account.record.uuid),
        ),
        ("user_type".to_string(), "msa".to_string()),
        ("version_name".to_string(), minecraft_version.to_string()),
        ("assets_index_name".to_string(), asset_index.to_string()),
        (
            "assets_root".to_string(),
            game_directory.join("assets").to_string_lossy().to_string(),
        ),
        (
            "game_directory".to_string(),
            game_directory.to_string_lossy().to_string(),
        ),
        ("version_type".to_string(), "Ruby Client".to_string()),
        (
            "natives_directory".to_string(),
            game_directory.join("natives").to_string_lossy().to_string(),
        ),
        ("launcher_name".to_string(), "Ruby Client".to_string()),
        ("launcher_version".to_string(), "0.1".to_string()),
        ("classpath_separator".to_string(), separator.to_string()),
        (
            "library_directory".to_string(),
            game_directory
                .join("libraries")
                .to_string_lossy()
                .to_string(),
        ),
        ("user_properties".to_string(), "{}".to_string()),
        ("clientid".to_string(), "".to_string()),
        ("auth_xuid".to_string(), "".to_string()),
    ];

    let game_arguments = if let Some(arguments) = version_json["arguments"]["game"].as_array() {
        resolve_minecraft_arguments(arguments, &replacements)
    } else if let Some(arguments) = version_json["minecraftArguments"].as_str() {
        arguments
            .split_whitespace()
            .map(|argument| {
                let mut resolved = argument.to_string();
                for (placeholder, value) in &replacements {
                    resolved = resolved.replace(&format!("${{{placeholder}}}"), value);
                }
                resolved
            })
            .collect()
    } else {
        return Err("Minecraft game arguments are missing.".to_string());
    };

    if game_arguments.is_empty() {
        return Err("Minecraft game arguments are missing.".to_string());
    }

    let java_configuration = read_java_configuration(app)?;
    validate_memory_configuration(java_configuration.min_ram_mb, java_configuration.max_ram_mb)?;
    let java_executable =
        resolve_java_executable(app, game_directory, minecraft_version, &java_configuration)
            .await?;
    let java_arguments = build_java_process_arguments(
        &java_configuration,
        &classpath.join(separator),
        main_class,
        game_directory,
    )?;
    let mut command = Command::new(&java_executable);
    command
        .args(java_arguments)
        .args(game_arguments)
        .current_dir(game_directory)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    Ok((command, java_executable))
}

fn java_on_path() -> Option<PathBuf> {
    let program = if cfg!(target_os = "windows") {
        "where"
    } else {
        "which"
    };
    let output = Command::new(program).arg("java").output().ok()?;
    let path = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()?
        .trim()
        .to_string();
    (!path.is_empty()).then(|| PathBuf::from(path))
}

async fn resolve_java_executable(
    app: &tauri::AppHandle,
    game_directory: &Path,
    minecraft_version: &str,
    configuration: &JavaConfiguration,
) -> Result<String, String> {
    let required_major = required_java_major(game_directory, minecraft_version)?;
    let configured = (!configuration.executable.trim().is_empty())
        .then(|| PathBuf::from(&configuration.executable));
    let managed = if configuration.auto_select {
        read_managed_java_runtimes(app)?
            .into_iter()
            .map(|runtime| PathBuf::from(runtime.executable))
            .collect()
    } else {
        vec![]
    };
    let candidates = java_runtime_candidates(configured, managed, java_on_path());

    let mut compatible = None;
    let mut executable_error = None;
    for candidate in candidates {
        if configuration.skip_checks {
            match run_java_detection(&candidate) {
                Ok(_) => {
                    return Ok(candidate.to_string_lossy().to_string());
                }
                Err(error) => executable_error = Some(error),
            }
        } else {
            match is_compatible_java(&candidate, required_major) {
                Ok(_) => {
                    compatible = Some(candidate);
                    break;
                }
                Err(error) => executable_error = Some(error),
            }
        }
    }
    if let Some(candidate) = compatible {
        return Ok(candidate.to_string_lossy().to_string());
    }

    if configuration.auto_download {
        let runtime = download_mojang_java(app.clone(), minecraft_version.to_string()).await?;
        return Ok(runtime.executable);
    }

    Err(executable_error.unwrap_or_else(|| {
        format!("No Java {required_major} runtime is available for Minecraft {minecraft_version}.")
    }))
}

fn parse_java_version(output: &str) -> Option<String> {
    let version_line = output.lines().find(|line| line.contains("version"))?;
    let quoted = version_line.split_once("version").and_then(|(_, rest)| {
        rest.trim()
            .trim_start_matches(['=', '\"'])
            .split(['"', ' '])
            .next()
    });
    quoted.map(str::to_string)
}

fn java_property(output: &str, name: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == name).then(|| value.trim().to_string())
    })
}

fn java_vendor(output: &str) -> String {
    java_property(output, "java.vendor").unwrap_or_else(|| "Unavailable".to_string())
}

fn java_architecture(output: &str) -> String {
    java_property(output, "os.arch").unwrap_or_else(|| "Unavailable".to_string())
}

fn java_major(version: &str) -> Option<u64> {
    let first = version.split(['.', '_', '-']).next()?;
    let parsed = first.parse::<u64>().ok()?;
    if parsed == 1 {
        version.split(['.', '_', '-']).nth(1)?.parse::<u64>().ok()
    } else {
        Some(parsed)
    }
}

fn required_java_major(game_directory: &Path, minecraft_version: &str) -> Result<u64, String> {
    let path = game_directory
        .join("versions")
        .join(minecraft_version)
        .join(format!("{minecraft_version}.json"));
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("Unable to read Minecraft version metadata: {error}"))?;
    let metadata: Value = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Unable to parse Minecraft version metadata: {error}"))?;
    if let Some(major) = metadata["javaVersion"]["majorVersion"].as_u64() {
        return Ok(major);
    }

    Err(format!(
        "Minecraft {minecraft_version} does not declare a required Java version."
    ))
}

async fn required_java_major_from_mojang(
    app: &tauri::AppHandle,
    minecraft_version: &str,
) -> Result<u64, String> {
    let (client, _) = build_network_client(app)?;
    let manifest = fetch_json(&client, MOJANG_MANIFEST).await?;
    let version_url = manifest["versions"]
        .as_array()
        .and_then(|versions| {
            versions.iter().find_map(|version| {
                (version["id"].as_str() == Some(minecraft_version))
                    .then(|| version["url"].as_str())
                    .flatten()
            })
        })
        .ok_or_else(|| format!("Minecraft version {minecraft_version} was not found."))?;
    let metadata = fetch_json(&client, version_url).await?;
    metadata["javaVersion"]["majorVersion"]
        .as_u64()
        .ok_or_else(|| {
            format!("Minecraft {minecraft_version} does not declare a required Java version.")
        })
}

fn runtime_component_for_major(major: u64) -> &'static str {
    match major {
        8 => "jre-legacy",
        16 => "java-runtime-alpha",
        17 => "java-runtime-beta",
        18..=20 => "java-runtime-gamma",
        _ => "java-runtime-delta",
    }
}

fn mojang_platform_key() -> &'static str {
    if cfg!(target_os = "windows") {
        if cfg!(target_arch = "aarch64") {
            "windows-arm64"
        } else {
            "windows-x64"
        }
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "mac-os-arm64"
        } else {
            "mac-os"
        }
    } else if cfg!(target_arch = "x86") {
        "linux-i386"
    } else {
        "linux"
    }
}

fn find_runtime_manifest_url(value: &Value, component: &str) -> Option<String> {
    if let Some(object) = value.as_object() {
        if let Some(entries) = object.get(component).and_then(Value::as_array) {
            for entry in entries {
                if let Some(url) = entry["manifest"]["url"].as_str() {
                    return Some(url.to_string());
                }
            }
        }
        for child in object.values() {
            if let Some(url) = find_runtime_manifest_url(child, component) {
                return Some(url);
            }
        }
    } else if let Some(array) = value.as_array() {
        for child in array {
            if let Some(url) = find_runtime_manifest_url(child, component) {
                return Some(url);
            }
        }
    }
    None
}

fn instance_directory_for_version(
    app: &tauri::AppHandle,
    minecraft_version: &str,
) -> Result<PathBuf, String> {
    let instances_dir = app_instances_dir(app)?;
    let entries = std::fs::read_dir(&instances_dir)
        .map_err(|error| format!("Unable to read Minecraft instances: {error}"))?;
    for entry in entries.flatten() {
        let metadata_path = entry.path().join("instance.json");
        let Ok(bytes) = std::fs::read(metadata_path) else {
            continue;
        };
        let Ok(record) = serde_json::from_slice::<InstanceRecord>(&bytes) else {
            continue;
        };
        if record.minecraft_version == minecraft_version {
            return Ok(entry.path());
        }
    }
    Err(format!(
        "No instance metadata was found for Minecraft {minecraft_version}."
    ))
}

fn is_compatible_java(executable: &Path, required_major: u64) -> Result<JavaRuntimeInfo, String> {
    let runtime = run_java_detection(executable)?;
    java_runtime_is_compatible(&runtime, required_major)?;
    Ok(runtime)
}

fn java_runtime_is_compatible(
    runtime: &JavaRuntimeInfo,
    required_major: u64,
) -> Result<(), String> {
    let actual_major = java_major(&runtime.version)
        .ok_or_else(|| "Unable to determine the Java major version.".to_string())?;
    if actual_major != required_major {
        return Err(format!(
            "Java {actual_major} is not compatible; Java {required_major} is required."
        ));
    }
    Ok(())
}

fn run_java_detection(executable: &Path) -> Result<JavaRuntimeInfo, String> {
    validate_java_executable(executable)?;

    let mut child = Command::new(executable)
        .arg("-XshowSettings:properties")
        .arg("-version")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Unable to run Java executable: {error}"))?;
    let status = child
        .wait_timeout(std::time::Duration::from_secs(10))
        .map_err(|error| format!("Unable to wait for Java executable: {error}"))?;
    if status.is_none() {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Java executable timed out.".to_string());
    }
    let mut stdout = String::new();
    let mut stderr = String::new();
    if let Some(mut stream) = child.stdout.take() {
        let _ = std::io::Read::read_to_string(&mut stream, &mut stdout);
    }
    if let Some(mut stream) = child.stderr.take() {
        let _ = std::io::Read::read_to_string(&mut stream, &mut stderr);
    }
    let combined = format!("{}\n{}", stdout, stderr);
    let version = parse_java_version(&combined)
        .ok_or_else(|| "Unable to parse the Java version.".to_string())?;
    Ok(JavaRuntimeInfo {
        version,
        vendor: java_vendor(&combined),
        architecture: java_architecture(&combined),
        executable: executable.to_string_lossy().to_string(),
    })
}

#[tauri::command]
fn detect_system_memory() -> SystemMemoryInfo {
    let mut system = System::new_all();
    system.refresh_memory();
    let total = system.total_memory() / 1024 / 1024;
    let available = system.available_memory() / 1024 / 1024;
    system_memory_info(total, available)
}

fn normalize_system_fonts(families: impl Iterator<Item = String>) -> Vec<String> {
    let mut families = families
        .map(|family| family.trim().to_string())
        .filter(|family| !family.is_empty())
        .collect::<Vec<_>>();
    families.sort_by(|left, right| left.to_lowercase().cmp(&right.to_lowercase()));
    families.dedup_by(|left, right| left.eq_ignore_ascii_case(right));
    families
}

#[tauri::command]
fn list_system_fonts() -> Vec<String> {
    let mut database = fontdb::Database::new();
    database.load_system_fonts();
    normalize_system_fonts(
        database
            .faces()
            .flat_map(|face| face.families.iter().map(|(family, _)| family.clone())),
    )
}

fn system_memory_info(total: u64, available: u64) -> SystemMemoryInfo {
    let recommended_min = (available / 4).max(512).min(2048);
    let recommended_max = (available / 2).max(1024).min(total.saturating_sub(1024));
    SystemMemoryInfo {
        total_ram_mb: total,
        available_ram_mb: available,
        recommended_min_mb: recommended_min,
        recommended_max_mb: recommended_max.max(recommended_min),
    }
}

#[tauri::command]
fn detect_java_runtime(executable: String) -> Result<JavaRuntimeInfo, String> {
    run_java_detection(Path::new(executable.trim()))
}

#[tauri::command]
fn test_java_configuration(
    app: tauri::AppHandle,
    executable: String,
    minecraft_version: String,
) -> Result<JavaCompatibilityResult, String> {
    let executable = std::fs::canonicalize(executable.trim())
        .map_err(|error| format!("Java executable is not accessible: {error}"))?;
    let runtime = run_java_detection(&executable)?;
    let game_directory = instance_directory_for_version(&app, &minecraft_version)?;
    let required_major = required_java_major(&game_directory, &minecraft_version)?;
    let actual_major = java_major(&runtime.version)
        .ok_or_else(|| "Unable to determine the Java major version.".to_string())?;
    let compatible = actual_major == required_major;
    Ok(JavaCompatibilityResult {
        executable: executable.to_string_lossy().to_string(),
        version: runtime.version,
        vendor: runtime.vendor,
        architecture: runtime.architecture,
        required_major,
        compatible,
        message: if compatible {
            format!("Java {actual_major} is compatible with Minecraft {minecraft_version}.")
        } else {
            format!(
                "Java {actual_major} is incompatible; Minecraft {minecraft_version} requires Java {required_major}."
            )
        },
    })
}

#[tauri::command]
fn pick_java_executable(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let selected = app.dialog().file().blocking_pick_file();
    Ok(selected.map(|path| path.to_string()))
}

#[tauri::command]
async fn save_java_configuration(
    app: tauri::AppHandle,
    min_ram: f64,
    max_ram: f64,
    memory_unit: String,
    executable: String,
    jvm_args: String,
    skip_checks: bool,
    auto_select: bool,
    auto_download: bool,
) -> Result<JavaConfiguration, String> {
    let min_ram_mb = memory_value_to_mb(min_ram, &memory_unit)?;
    let max_ram_mb = memory_value_to_mb(max_ram, &memory_unit)?;
    validate_memory_configuration(min_ram_mb, max_ram_mb)?;
    parse_jvm_arguments(&jvm_args)?;
    let executable = if executable.trim().is_empty() {
        String::new()
    } else {
        let absolute = std::fs::canonicalize(executable.trim())
            .map_err(|error| format!("Java executable is not accessible: {error}"))?;
        run_java_detection(&absolute)?;
        absolute.to_string_lossy().to_string()
    };
    let configuration = JavaConfiguration {
        min_ram_mb,
        max_ram_mb,
        executable,
        jvm_args,
        skip_checks,
        auto_select,
        auto_download,
    };
    write_java_configuration(&app, &configuration)?;
    Ok(configuration)
}

#[tauri::command]
fn reset_java_arguments(app: tauri::AppHandle) -> Result<JavaConfiguration, String> {
    let mut configuration = read_java_configuration(&app)?;
    reset_jvm_arguments(&mut configuration);
    write_java_configuration(&app, &configuration)?;
    Ok(configuration)
}

#[tauri::command]
fn get_java_configuration(app: tauri::AppHandle) -> Result<JavaConfiguration, String> {
    read_java_configuration(&app)
}

#[tauri::command]
fn list_managed_java_runtimes(app: tauri::AppHandle) -> Result<Vec<ManagedJavaRuntime>, String> {
    read_managed_java_runtimes(&app)
}

#[tauri::command]
fn select_managed_java_runtime(
    app: tauri::AppHandle,
    id: String,
) -> Result<JavaConfiguration, String> {
    let runtimes = read_managed_java_runtimes(&app)?;
    let runtime = runtimes
        .iter()
        .find(|runtime| runtime.id == id)
        .ok_or_else(|| "Managed Java runtime was not found.".to_string())?;
    if runtime.status != "Ready" {
        return Err("Managed Java runtime is not ready.".to_string());
    }

    run_java_detection(Path::new(&runtime.executable))?;
    let mut configuration = read_java_configuration(&app)?;
    configuration.executable = runtime.executable.clone();
    let path = java_config_path(&app)?;
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(&configuration)
            .map_err(|error| format!("Unable to serialize Java configuration: {error}"))?,
    )
    .map_err(|error| format!("Unable to save Java configuration: {error}"))?;
    Ok(configuration)
}

#[tauri::command]
fn managed_java_runtime_assignments(app: tauri::AppHandle, id: String) -> Result<usize, String> {
    let runtimes = read_managed_java_runtimes(&app)?;
    let runtime = runtimes
        .iter()
        .find(|runtime| runtime.id == id)
        .ok_or_else(|| "Managed Java runtime was not found.".to_string())?;
    let runtime_path = std::fs::canonicalize(&runtime.executable)
        .map_err(|error| format!("Unable to access managed Java runtime: {error}"))?;
    let instances_dir = app_instances_dir(&app)?;
    let mut assignments = 0;
    if let Ok(entries) = std::fs::read_dir(instances_dir) {
        for entry in entries.flatten() {
            let metadata_path = entry.path().join("instance.json");
            let Ok(bytes) = std::fs::read(metadata_path) else {
                continue;
            };
            let Ok(record) = serde_json::from_slice::<InstanceRecord>(&bytes) else {
                continue;
            };
            if let Some(executable) = record.java_executable {
                if std::fs::canonicalize(executable)
                    .map(|path| path == runtime_path)
                    .unwrap_or(false)
                {
                    assignments += 1;
                }
            }
        }
    }
    Ok(assignments)
}

#[tauri::command]
fn remove_managed_java_runtime(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<ManagedJavaRuntime>, String> {
    let mut runtimes = read_managed_java_runtimes(&app)?;
    let runtime = remove_managed_runtime(&mut runtimes, &id)?;
    let location = PathBuf::from(&runtime.installation_location);
    if !location.starts_with(
        app.path()
            .app_data_dir()
            .map_err(|error| format!("Unable to locate application data: {error}"))?
            .join("blocklauncher")
            .join("java-runtimes"),
    ) {
        return Err("Refusing to remove an externally installed Java runtime.".to_string());
    }
    if location.exists() {
        std::fs::remove_dir_all(&location)
            .map_err(|error| format!("Unable to remove managed Java runtime: {error}"))?;
    }
    write_managed_java_runtimes(&app, &runtimes)?;
    Ok(runtimes)
}

#[tauri::command]
async fn get_minecraft_versions(app: tauri::AppHandle) -> Result<Vec<MinecraftVersion>, String> {
    let (client, _) = build_network_client(&app)?;
    let manifest = fetch_json(&client, MOJANG_MANIFEST).await?;
    let versions = manifest["versions"]
        .as_array()
        .ok_or_else(|| "Minecraft version manifest is invalid.".to_string())?
        .iter()
        .filter_map(|entry| {
            Some(MinecraftVersion {
                id: entry["id"].as_str()?.to_string(),
                kind: entry["type"].as_str()?.to_string(),
                release_time: entry["releaseTime"].as_str()?.to_string(),
            })
        })
        .collect();
    Ok(versions)
}

fn version_components(version: &str) -> Result<Vec<u64>, String> {
    version
        .trim_start_matches('v')
        .split('-')
        .next()
        .ok_or_else(|| "Release version is invalid.".to_string())?
        .split('.')
        .map(|component| {
            component
                .parse::<u64>()
                .map_err(|_| "Release version is invalid.".to_string())
        })
        .collect()
}

#[tauri::command]
async fn check_for_updates(app: tauri::AppHandle) -> Result<UpdateCheckResult, String> {
    const CURRENT_VERSION: &str = "0.1.0";
    const RELEASES_URL: &str =
        "https://api.github.com/repos/mrcoderboi/Ruby-client/releases/latest";

    let (client, _) = build_network_client(&app)?;
    let release = fetch_json(&client, RELEASES_URL).await?;
    let available_version = release["tag_name"]
        .as_str()
        .ok_or_else(|| "Latest release tag is missing.".to_string())?;
    let current_components = version_components(CURRENT_VERSION)?;
    let available_components = version_components(available_version)?;
    let update_available = available_components > current_components;

    Ok(UpdateCheckResult {
        current_version: CURRENT_VERSION.to_string(),
        available_version: available_version.trim_start_matches('v').to_string(),
        release_name: release["name"]
            .as_str()
            .unwrap_or(available_version)
            .to_string(),
        release_notes: release["body"].as_str().unwrap_or("").to_string(),
        release_url: release["html_url"]
            .as_str()
            .unwrap_or("https://github.com/mrcoderboi/Ruby-client/releases")
            .to_string(),
        update_available,
    })
}

#[tauri::command]
async fn get_loader_versions(
    app: tauri::AppHandle,
    minecraft_version: String,
    loader: String,
) -> Result<Vec<String>, String> {
    if loader == "vanilla" {
        return Ok(vec![]);
    }
    let (client, _) = build_network_client(&app)?;
    let url = match loader.as_str() {
        "fabric" => format!("https://meta.fabricmc.net/v2/versions/loader/{minecraft_version}"),
        "quilt" => format!("https://meta.quiltmc.org/v3/versions/loader/{minecraft_version}"),
        _ => return Err(format!("The {loader} loader is not supported yet.")),
    };
    let response = fetch_json(&client, &url).await?;
    let versions = response
        .as_array()
        .ok_or_else(|| "Loader version response is invalid.".to_string())?
        .iter()
        .filter_map(|entry| entry["loader"]["version"].as_str())
        .map(str::to_string)
        .collect();
    Ok(versions)
}

#[tauri::command]
async fn list_instances(app: tauri::AppHandle) -> Result<Vec<InstanceRecord>, String> {
    let directory = app_instances_dir(&app)?;
    if !directory.exists() {
        return Ok(vec![]);
    }
    let mut records = vec![];
    let mut entries = tokio::fs::read_dir(directory)
        .await
        .map_err(|error| format!("Unable to read instances: {error}"))?;
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|error| format!("Unable to read instance entry: {error}"))?
    {
        let metadata_path = entry.path().join("instance.json");
        if metadata_path.exists() {
            let bytes = tokio::fs::read(metadata_path)
                .await
                .map_err(|error| format!("Unable to read instance metadata: {error}"))?;
            let record: InstanceRecord = serde_json::from_slice(&bytes)
                .map_err(|error| format!("Unable to parse instance metadata: {error}"))?;
            records.push(record);
        }
    }
    records.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(records)
}

#[tauri::command]
async fn create_instance(
    app: tauri::AppHandle,
    request: CreateInstanceRequest,
) -> Result<InstanceRecord, String> {
    if request.name.trim().is_empty() {
        return Err("Instance name is required.".to_string());
    }
    if request.minecraft_version.trim().is_empty() {
        return Err("Minecraft version is required.".to_string());
    }
    let loader = request.loader.to_lowercase();
    if !matches!(loader.as_str(), "vanilla" | "fabric" | "quilt") {
        return Err(format!(
            "The {} loader is not supported yet.",
            request.loader
        ));
    }
    if loader != "vanilla" && request.loader_version.trim().is_empty() {
        return Err("A loader version is required.".to_string());
    }

    let instances_dir = app_instances_dir(&app)?;
    tokio::fs::create_dir_all(&instances_dir)
        .await
        .map_err(|error| format!("Unable to create instances directory: {error}"))?;
    let folder_name = format!("{}-{}", safe_folder_name(&request.name), timestamp());
    let game_directory = instances_dir.join(&folder_name);
    if game_directory.exists() {
        return Err("An instance with this folder already exists.".to_string());
    }

    let (client, _) = build_network_client(&app)?;
    download_minecraft(
        &client,
        &game_directory,
        &request.minecraft_version,
        &loader,
        &request.loader_version,
    )
    .await?;

    let record = InstanceRecord {
        id: folder_name.clone(),
        name: request.name.trim().to_string(),
        minecraft_version: request.minecraft_version,
        loader,
        loader_version: request.loader_version,
        icon: request.icon,
        game_directory: game_directory.to_string_lossy().to_string(),
        created_at: timestamp(),
        last_played: None,
        play_time: 0,
        java_executable: None,
    };
    let metadata = serde_json::to_vec_pretty(&record)
        .map_err(|error| format!("Unable to serialize instance metadata: {error}"))?;
    tokio::fs::write(game_directory.join("instance.json"), metadata)
        .await
        .map_err(|error| format!("Unable to save instance metadata: {error}"))?;
    Ok(record)
}

#[tauri::command]
async fn rename_instance(
    app: tauri::AppHandle,
    id: String,
    name: String,
    rename_folder: bool,
) -> Result<InstanceRecord, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Instance name is required.".to_string());
    }
    let instances_dir = app_instances_dir(&app)?;
    let source = instances_dir.join(&id);
    let metadata_path = source.join("instance.json");
    let bytes = tokio::fs::read(&metadata_path)
        .await
        .map_err(|error| format!("Unable to read instance metadata: {error}"))?;
    let mut record: InstanceRecord = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Unable to parse instance metadata: {error}"))?;
    record.name = name.to_string();

    if rename_folder {
        let new_id = format!("{}-{}", safe_folder_name(name), timestamp());
        let destination = instances_dir.join(&new_id);
        if destination.exists() {
            return Err("An instance with this folder already exists.".to_string());
        }
        tokio::fs::rename(&source, &destination)
            .await
            .map_err(|error| format!("Unable to rename instance folder: {error}"))?;
        record.id = new_id;
        record.game_directory = destination.to_string_lossy().to_string();
        let metadata = serde_json::to_vec_pretty(&record)
            .map_err(|error| format!("Unable to serialize instance metadata: {error}"))?;
        if let Err(error) = tokio::fs::write(destination.join("instance.json"), metadata).await {
            let _ = tokio::fs::rename(&destination, &source).await;
            return Err(format!("Unable to save renamed instance metadata: {error}"));
        }
        Ok(record)
    } else {
        let metadata = serde_json::to_vec_pretty(&record)
            .map_err(|error| format!("Unable to serialize instance metadata: {error}"))?;
        tokio::fs::write(metadata_path, metadata)
            .await
            .map_err(|error| format!("Unable to save instance metadata: {error}"))?;
        Ok(record)
    }
}

#[tauri::command]
async fn delete_instance(app: tauri::AppHandle, id: String) -> Result<(), String> {
    let directory = app_instances_dir(&app)?.join(id);
    if !directory.exists() {
        return Err("Instance directory does not exist.".to_string());
    }
    tokio::fs::remove_dir_all(directory)
        .await
        .map_err(|error| format!("Unable to delete instance: {error}"))
}

#[tauri::command]
async fn duplicate_instance(app: tauri::AppHandle, id: String) -> Result<InstanceRecord, String> {
    let directory = app_instances_dir(&app)?.join(id);
    let metadata_path = directory.join("instance.json");
    let bytes = tokio::fs::read(metadata_path)
        .await
        .map_err(|error| format!("Unable to read instance metadata: {error}"))?;
    let mut record: InstanceRecord = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Unable to parse instance metadata: {error}"))?;
    let duplicate_id = format!("{}-copy-{}", record.id, timestamp());
    let duplicate_directory = app_instances_dir(&app)?.join(&duplicate_id);
    tokio::fs::create_dir_all(&duplicate_directory)
        .await
        .map_err(|error| format!("Unable to create duplicate: {error}"))?;
    let mut entries = tokio::fs::read_dir(&directory)
        .await
        .map_err(|error| format!("Unable to read instance: {error}"))?;
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|error| format!("Unable to read instance entry: {error}"))?
    {
        let destination = duplicate_directory.join(entry.file_name());
        if entry
            .file_type()
            .await
            .map_err(|error| error.to_string())?
            .is_dir()
        {
            Box::pin(copy_directory(&entry.path(), &destination)).await?;
        } else {
            tokio::fs::copy(entry.path(), destination)
                .await
                .map_err(|error| format!("Unable to copy instance file: {error}"))?;
        }
    }
    record.id = duplicate_id;
    record.name = format!("{} copy", record.name);
    record.game_directory = duplicate_directory.to_string_lossy().to_string();
    record.created_at = timestamp();
    record.last_played = None;
    record.play_time = 0;
    record.java_executable = None;
    let metadata = serde_json::to_vec_pretty(&record)
        .map_err(|error| format!("Unable to serialize duplicate metadata: {error}"))?;
    tokio::fs::write(duplicate_directory.join("instance.json"), metadata)
        .await
        .map_err(|error| format!("Unable to save duplicate metadata: {error}"))?;
    Ok(record)
}

async fn copy_directory(source: &Path, destination: &Path) -> Result<(), String> {
    tokio::fs::create_dir_all(destination)
        .await
        .map_err(|error| format!("Unable to create duplicate directory: {error}"))?;
    let mut entries = tokio::fs::read_dir(source)
        .await
        .map_err(|error| format!("Unable to read duplicate directory: {error}"))?;
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|error| format!("Unable to read duplicate entry: {error}"))?
    {
        let destination = destination.join(entry.file_name());
        if entry
            .file_type()
            .await
            .map_err(|error| error.to_string())?
            .is_dir()
        {
            Box::pin(copy_directory(&entry.path(), &destination)).await?;
        } else {
            tokio::fs::copy(entry.path(), destination)
                .await
                .map_err(|error| format!("Unable to copy duplicate file: {error}"))?;
        }
    }
    Ok(())
}

#[tauri::command]
async fn open_instance_folder(id: String, app: tauri::AppHandle) -> Result<(), String> {
    let directory = app_instances_dir(&app)?.join(id);
    if !directory.exists() {
        return Err("Instance directory does not exist.".to_string());
    }
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    Command::new(program)
        .arg(directory)
        .spawn()
        .map_err(|error| format!("Unable to open instance folder: {error}"))?;
    Ok(())
}

#[tauri::command]
async fn get_log_entries(
    app: tauri::AppHandle,
    source: String,
    instance_id: Option<String>,
) -> Result<Vec<LogEntry>, String> {
    let path = log_file_path(&app, &source, instance_id.as_deref())?;
    if !path.exists() {
        return Ok(vec![]);
    }
    let contents = std::fs::read_to_string(&path)
        .map_err(|error| format!("Unable to read log file: {error}"))?;
    Ok(contents
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect())
}

#[tauri::command]
async fn clear_log_entries(
    app: tauri::AppHandle,
    source: String,
    instance_id: Option<String>,
) -> Result<(), String> {
    let path = log_file_path(&app, &source, instance_id.as_deref())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Unable to create log directory: {error}"))?;
    }
    OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)
        .map_err(|error| format!("Unable to clear log file: {error}"))?;
    Ok(())
}

#[tauri::command]
async fn save_log_entries(
    app: tauri::AppHandle,
    source: String,
    content: String,
) -> Result<String, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Unable to locate application data: {error}"))?;
    let export_directory = app_data.join("blocklauncher").join("logs").join("exports");
    tokio::fs::create_dir_all(&export_directory)
        .await
        .map_err(|error| format!("Unable to create log export directory: {error}"))?;
    let filename = format!(
        "blocklauncher-{}-{}.txt",
        safe_folder_name(&source),
        timestamp()
    );
    let path = export_directory.join(filename);
    tokio::fs::write(&path, content)
        .await
        .map_err(|error| format!("Unable to save log export: {error}"))?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
async fn open_crash_report_folder(app: tauri::AppHandle, id: String) -> Result<(), String> {
    let path = app_instances_dir(&app)?.join(id).join("crash-reports");
    open_folder(&path)
}

#[tauri::command]
async fn get_crash_reports(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<CrashReportSummary>, String> {
    let directory = app_instances_dir(&app)?.join(id).join("crash-reports");
    if !directory.exists() {
        return Ok(vec![]);
    }
    let mut entries = tokio::fs::read_dir(directory)
        .await
        .map_err(|error| format!("Unable to read crash reports: {error}"))?;
    let mut reports = vec![];
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|error| format!("Unable to read crash report entry: {error}"))?
    {
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("txt") {
            continue;
        }
        let contents = tokio::fs::read_to_string(&path)
            .await
            .map_err(|error| format!("Unable to read crash report: {error}"))?;
        let excerpt = contents.chars().take(1200).collect::<String>();
        reports.push(CrashReportSummary {
            name: entry.file_name().to_string_lossy().to_string(),
            excerpt,
        });
    }
    reports.sort_by(|a, b| b.name.cmp(&a.name));
    reports.truncate(5);
    Ok(reports)
}

#[tauri::command]
async fn launch_instance(app: tauri::AppHandle, id: String) -> Result<u32, String> {
    let directory = app_instances_dir(&app)?.join(&id);
    let metadata_path = directory.join("instance.json");
    let bytes = std::fs::read(&metadata_path)
        .map_err(|error| format!("Unable to read instance metadata: {error}"))?;
    let mut record: InstanceRecord = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Unable to parse instance metadata: {error}"))?;
    if record.loader != "vanilla" {
        return Err(format!("{} launch support is coming soon.", record.loader));
    }

    let accounts = read_accounts(&app)?;
    let account = accounts
        .iter()
        .find(|account| account.is_default)
        .ok_or_else(|| "No default Microsoft account is configured.".to_string())?;
    let authenticated = authenticate_from_refresh(&app, account).await?;
    if authenticated.record.status != "Connected" {
        return Err(authenticated.record.status_detail);
    }
    let (mut command, java_executable) =
        build_minecraft_command(&app, &directory, &record.minecraft_version, &authenticated)
            .await?;
    record.last_played = Some(timestamp());
    record.java_executable = Some(java_executable);
    let session_id = record_minecraft_session_start(&app, &record)?;
    let metadata = serde_json::to_vec_pretty(&record)
        .map_err(|error| format!("Unable to serialize instance metadata: {error}"))?;
    std::fs::write(&metadata_path, metadata)
        .map_err(|error| format!("Unable to save instance launch metadata: {error}"))?;
    let mut child = command
        .spawn()
        .map_err(|error| format!("Unable to start Minecraft: {error}"))?;
    let pid = child.id();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    append_log_entry(
        &app,
        "instance",
        Some(&id),
        "INFO",
        &format!("Minecraft {} process started.", record.minecraft_version),
    )?;

    if let Some(stdout) = stdout {
        let app_handle = app.clone();
        let instance_id = id.clone();
        std::thread::spawn(move || {
            emit_process_output(app_handle, "instance", &instance_id, BufReader::new(stdout));
        });
    }
    if let Some(stderr) = stderr {
        let app_handle = app.clone();
        let instance_id = id.clone();
        std::thread::spawn(move || {
            emit_process_output(app_handle, "instance", &instance_id, BufReader::new(stderr));
        });
    }

    let started_at = SystemTime::now();
    tauri::async_runtime::spawn_blocking(move || {
        let status = child
            .wait()
            .map_err(|error| format!("Unable to wait for Minecraft process: {error}"))?;
        let level = if status.success() { "INFO" } else { "ERROR" };
        let message = format!("Minecraft process exited with status {status}.");
        if let Err(error) = append_log_entry(&app, "instance", Some(&id), level, &message) {
            eprintln!("Unable to record Minecraft exit: {error}");
        }
        if let Err(error) = record_minecraft_session_end(&app, &session_id) {
            eprintln!("Unable to record Minecraft session end: {error}");
        }
        if let Err(error) = record_minecraft_server_end(&app, &id) {
            eprintln!("Unable to record Minecraft server session end: {error}");
        }
        if let Ok(elapsed) = SystemTime::now().duration_since(started_at) {
            if let Ok(metadata_path) =
                app_instances_dir(&app).map(|root| root.join(&id).join("instance.json"))
            {
                if let Ok(bytes) = std::fs::read(&metadata_path) {
                    if let Ok(mut updated) = serde_json::from_slice::<InstanceRecord>(&bytes) {
                        updated.play_time = updated.play_time.saturating_add(elapsed.as_secs());
                        if let Ok(metadata) = serde_json::to_vec_pretty(&updated) {
                            let _ = std::fs::write(metadata_path, metadata);
                        }
                    }
                }
            }
        }
        Ok::<(), String>(())
    });
    Ok(pid)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = append_log_entry(
                    &app_handle,
                    "launcher",
                    None,
                    "INFO",
                    "Ruby Client started.",
                ) {
                    eprintln!("Unable to record launcher startup: {error}");
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler!(
            greet,
            get_minecraft_versions,
            get_loader_versions,
            list_instances,
            get_minecraft_analytics,
            save_favorite_minecraft_server,
            remove_favorite_minecraft_server,
            create_instance,
            rename_instance,
            delete_instance,
            duplicate_instance,
            open_instance_folder,
            get_log_entries,
            clear_log_entries,
            save_log_entries,
            open_crash_report_folder,
            get_crash_reports,
            launch_instance,
            save_api_secret,
            get_api_secret,
            delete_api_secret,
            test_metadata_server,
            upload_logs,
            apply_proxy_settings,
            test_proxy_connection,
            start_microsoft_auth,
            list_accounts,
            set_default_account,
            remove_account,
            refresh_account,
            get_ely_oauth_status,
            configure_ely_oauth,
            start_ely_auth,
            get_ely_account_state,
            disconnect_ely_account,
            validate_tool_path_command,
            pick_tool_path,
            detect_system_memory,
            list_system_fonts,
            detect_java_runtime,
            test_java_configuration,
            pick_java_executable,
            save_java_configuration,
            reset_java_arguments,
            get_java_configuration,
            list_managed_java_runtimes,
            select_managed_java_runtime,
            managed_java_runtime_assignments,
            remove_managed_java_runtime,
            available_mojang_runtimes,
            download_mojang_java,
            check_for_updates,
            get_launcher_folders,
            pick_launcher_folder,
            save_launcher_folder,
            reset_launcher_folder,
            list_appearance_packs,
            get_appearance_pack,
            install_appearance_pack,
            remove_appearance_pack,
            open_appearance_pack_folder,
            get_instance_directories,
            add_instance_directory,
            remove_instance_directory,
            get_download_directory,
            pick_download_directory,
            save_download_directory,
            reset_download_directory,
            launch_tool
        ))
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::{
        JavaConfiguration, JavaRuntimeInfo, ManagedJavaRuntime, MicrosoftAuthGuard,
        MicrosoftAuthStage, ProxySettings, build_ely_authorization_url,
        build_java_process_arguments, build_microsoft_authorization_url, ely_account_id,
        generate_oauth_challenge, java_architecture, java_major, java_runtime_candidates,
        java_runtime_is_compatible, java_vendor, list_system_fonts, memory_value_to_mb,
        microsoft_authorization_diagnostics, minecraft_error_message, normalize_system_fonts,
        parse_callback_request, parse_ely_callback_url, parse_ely_oauth_response,
        parse_java_version, parse_jvm_arguments, parse_localhost_callback_url,
        parse_microsoft_oauth_response, pkce_challenge, register_managed_runtime,
        remove_managed_runtime, reset_jvm_arguments, runtime_component_for_major,
        safe_runtime_file_path, sanitize_log_message, sanitized_minecraft_error_body, stage_error,
        system_memory_info, validate_directory, validate_download_directory, validate_icon_path,
        validate_icon_theme, validate_java_executable, validate_memory_configuration,
        validate_metadata_url, validate_proxy_settings, validate_secret_key, validate_theme_color,
        validate_theme_pack, validate_tool_path, version_components,
    };
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Mutex;

    static AUTH_GUARD_TEST_LOCK: Mutex<()> = Mutex::new(());

    fn temporary_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "blocklauncher-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ))
    }

    fn temporary_app_path() -> PathBuf {
        std::env::temp_dir().join(format!(
            "blocklauncher-Test-{}-{}.app",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ))
    }

    #[test]
    fn validates_existing_writable_download_directory() {
        let directory = temporary_path("download-directory");
        fs::create_dir_all(&directory).expect("download directory should be created");

        assert!(validate_download_directory(&directory).is_ok());

        fs::remove_dir_all(directory).expect("temporary directory should be removed");
    }

    #[test]
    fn rejects_non_directory_download_path() {
        let file = temporary_path("download-file");
        fs::write(&file, "not a directory").expect("temporary file should be created");

        assert!(validate_download_directory(&file).is_err());

        fs::remove_file(file).expect("temporary file should be removed");
    }

    #[test]
    fn compares_release_versions() {
        assert!(version_components("1.2.0").is_ok());
        assert!(version_components("v1.2.3-beta").is_ok());
        assert!(version_components("not-a-version").is_err());
    }

    #[test]
    fn parses_legacy_and_modern_java_versions() {
        assert_eq!(
            parse_java_version("java version \"1.8.0_402\""),
            Some("1.8.0_402".to_string())
        );
        assert_eq!(
            parse_java_version("openjdk version \"17.0.10\""),
            Some("17.0.10".to_string())
        );
    }

    #[test]
    fn parses_java_major_versions() {
        assert_eq!(java_major("1.8.0_402"), Some(8));
        assert_eq!(java_major("17.0.10"), Some(17));
        assert_eq!(java_major("21"), Some(21));
    }

    #[test]
    fn validates_memory_configuration() {
        assert!(validate_memory_configuration(512, 2048).is_ok());
        assert!(validate_memory_configuration(127, 2048).is_err());
        assert!(validate_memory_configuration(2048, 512).is_err());
    }

    #[test]
    fn converts_memory_units_to_mb() {
        assert_eq!(memory_value_to_mb(512.0, "MB").ok(), Some(512));
        assert_eq!(memory_value_to_mb(2.0, "GB").ok(), Some(2048));
        assert!(memory_value_to_mb(1.0, "TB").is_err());
    }

    #[test]
    fn computes_system_memory_recommendations() {
        let memory = system_memory_info(16384, 8192);
        assert_eq!(memory.total_ram_mb, 16384);
        assert_eq!(memory.available_ram_mb, 8192);
        assert_eq!(memory.recommended_min_mb, 2048);
        assert_eq!(memory.recommended_max_mb, 4096);
    }

    #[test]
    fn normalizes_system_font_families() {
        let fonts = normalize_system_fonts(
            [
                "DejaVu Sans Mono",
                "Arial",
                "dejavu sans mono",
                "Noto Sans",
                "  ",
                "Avenir Next",
            ]
            .into_iter()
            .map(str::to_string),
        );
        assert_eq!(
            fonts,
            vec!["Arial", "Avenir Next", "DejaVu Sans Mono", "Noto Sans"]
        );
    }

    #[test]
    fn enumerates_sorted_unique_system_font_families() {
        let fonts = list_system_fonts();
        assert!(
            fonts.windows(2).all(|pair| {
                pair[0].to_lowercase().cmp(&pair[1].to_lowercase()) != std::cmp::Ordering::Greater
            }),
            "system fonts should be alphabetically sorted"
        );
        assert!(
            fonts
                .windows(2)
                .all(|pair| { !pair[0].eq_ignore_ascii_case(&pair[1]) }),
            "system fonts should not contain duplicates"
        );
    }

    #[test]
    fn detects_java_vendor_and_architecture() {
        let output = "java.vendor = Eclipse Adoptium\nos.arch = aarch64\n";
        assert_eq!(java_vendor(output), "Eclipse Adoptium");
        assert_eq!(java_architecture(output), "aarch64");
    }

    #[test]
    fn checks_java_runtime_compatibility() {
        let runtime = JavaRuntimeInfo {
            version: "17.0.10".to_string(),
            vendor: "Test".to_string(),
            architecture: "x64".to_string(),
            executable: "/java".to_string(),
        };
        assert!(java_runtime_is_compatible(&runtime, 17).is_ok());
        assert!(java_runtime_is_compatible(&runtime, 21).is_err());
    }

    #[test]
    fn prefers_manual_java_runtime_and_deduplicates_candidates() {
        let manual = PathBuf::from("/manual/java");
        let managed = vec![PathBuf::from("/managed/java"), manual.clone()];
        let path = PathBuf::from("/path/java");
        assert_eq!(
            java_runtime_candidates(Some(manual.clone()), managed, Some(path.clone())),
            vec![manual, PathBuf::from("/managed/java"), path]
        );
    }

    #[test]
    fn validates_java_executable_file() {
        let executable = temporary_path("java-executable");
        fs::write(&executable, "test").expect("test executable should be created");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut permissions = fs::metadata(&executable)
                .expect("test executable metadata should exist")
                .permissions();
            permissions.set_mode(0o755);
            fs::set_permissions(&executable, permissions)
                .expect("test executable permissions should be set");
        }
        assert!(validate_java_executable(&executable).is_ok());
        fs::remove_file(executable).expect("test executable should be removed");
    }

    #[test]
    fn registers_and_removes_managed_runtimes() {
        let runtime = ManagedJavaRuntime {
            id: "java-17".to_string(),
            name: "Java 17".to_string(),
            version: "17".to_string(),
            vendor: "Test".to_string(),
            architecture: "x64".to_string(),
            executable: "/java".to_string(),
            installation_location: "/runtime".to_string(),
            status: "Ready".to_string(),
        };
        let mut runtimes = vec![];
        register_managed_runtime(&mut runtimes, runtime.clone());
        assert_eq!(runtimes.len(), 1);
        assert_eq!(
            remove_managed_runtime(&mut runtimes, "java-17").ok(),
            Some(runtime)
        );
        assert!(runtimes.is_empty());
    }

    #[test]
    fn parses_and_validates_jvm_arguments() {
        assert_eq!(
            parse_jvm_arguments("-XX:+UseG1GC -Dfoo=\"bar baz\"").ok(),
            Some(vec![
                "-XX:+UseG1GC".to_string(),
                "-Dfoo=bar baz".to_string()
            ])
        );
        assert!(parse_jvm_arguments("-Dfoo=\"bar").is_err());
        assert!(parse_jvm_arguments("-Xmx4G").is_err());
    }

    #[test]
    fn resets_jvm_arguments_to_ruby_client_default() {
        let mut configuration = JavaConfiguration {
            min_ram_mb: 512,
            max_ram_mb: 2048,
            executable: String::new(),
            jvm_args: "-Dcustom=true".to_string(),
            skip_checks: false,
            auto_select: true,
            auto_download: false,
        };
        reset_jvm_arguments(&mut configuration);
        assert_eq!(configuration.jvm_args, "-XX:+UseG1GC");
    }

    #[test]
    fn generates_safe_launch_java_arguments() {
        let configuration = JavaConfiguration {
            min_ram_mb: 512,
            max_ram_mb: 2048,
            executable: String::new(),
            jvm_args: "-XX:+UseG1GC -Dfoo=\"bar baz\"".to_string(),
            skip_checks: false,
            auto_select: true,
            auto_download: false,
        };
        let arguments = build_java_process_arguments(
            &configuration,
            "client.jar:library.jar",
            "net.minecraft.client.Main",
            PathBuf::from("/game").as_path(),
        )
        .expect("launch arguments should build");
        assert_eq!(arguments[0], "-XX:+UseG1GC");
        assert_eq!(arguments[1], "-Dfoo=bar baz");
        assert_eq!(arguments[2], "-Xms512M");
        assert_eq!(arguments[3], "-Xmx2048M");
        assert_eq!(arguments[arguments.len() - 2], "client.jar:library.jar");
        assert_eq!(arguments[arguments.len() - 1], "net.minecraft.client.Main");
        assert!(!arguments.contains(&"--game-option".to_string()));
    }

    #[test]
    fn maps_java_major_to_mojang_runtime_components() {
        assert_eq!(runtime_component_for_major(8), "jre-legacy");
        assert_eq!(runtime_component_for_major(17), "java-runtime-beta");
        assert_eq!(runtime_component_for_major(19), "java-runtime-gamma");
        assert_eq!(runtime_component_for_major(21), "java-runtime-delta");
    }

    #[test]
    fn validates_theme_pack_tokens() {
        let directory = temporary_path("theme-pack");
        fs::create_dir_all(&directory).expect("theme directory should be created");
        fs::write(
            directory.join("theme.json"),
            r##"{
                "format": "ruby-client-theme",
                "version": 1,
                "id": "test-theme",
                "name": "Test Theme",
                "tokens": {
                    "--panel": "#222222",
                    "--text": "#f5f5f5"
                }
            }"##,
        )
        .expect("theme metadata should be written");
        let pack = validate_theme_pack(&directory, "theme").expect("theme pack should validate");
        assert_eq!(pack.id, "test-theme");
        assert_eq!(
            pack.tokens.get("--panel").map(String::as_str),
            Some("#222222")
        );
        assert!(validate_theme_color("#abc"));
        assert!(validate_theme_color("rgba(1, 2, 3, 0.5)"));
        assert!(!validate_theme_color("url(https://example.com)"));
        fs::remove_dir_all(directory).expect("theme directory should be removed");
    }

    #[test]
    fn rejects_invalid_theme_tokens() {
        let directory = temporary_path("invalid-theme-pack");
        fs::create_dir_all(&directory).expect("theme directory should be created");
        fs::write(
            directory.join("theme.json"),
            r##"{
                "format": "ruby-client-theme",
                "version": 1,
                "id": "invalid-theme",
                "name": "Invalid Theme",
                "tokens": {"--accent": "#e53935"}
            }"##,
        )
        .expect("theme metadata should be written");
        assert!(validate_theme_pack(&directory, "theme").is_err());
        fs::remove_dir_all(directory).expect("theme directory should be removed");
    }

    #[test]
    fn validates_complete_icon_theme() {
        let directory = temporary_path("icon-theme");
        fs::create_dir_all(&directory).expect("icon directory should be created");
        fs::write(
            directory.join("icon-theme.json"),
            r##"{
                "format": "ruby-client-icon-theme",
                "version": 1,
                "id": "test-icons",
                "name": "Test Icons",
                "icons": {
                    "arrow": ["m9 18 6-6-6-6"],
                    "plus": ["M12 5v14", "M5 12h14"],
                    "cube": ["m12 2 9 5-9 5-9-5 9-5Z"],
                    "clock": ["M12 7v5l3 2"],
                    "settings": ["M12 15.5a3.5 3.5 0 1 0 0-7"]
                }
            }"##,
        )
        .expect("icon metadata should be written");
        let pack = validate_icon_theme(&directory).expect("icon theme should validate");
        assert_eq!(pack.id, "test-icons");
        assert_eq!(pack.icons.len(), 5);
        assert!(validate_icon_path("M12 5v14"));
        assert!(!validate_icon_path("<script>alert(1)</script>"));
        fs::remove_dir_all(directory).expect("icon directory should be removed");
    }

    #[test]
    fn rejects_missing_icon_assets() {
        let directory = temporary_path("missing-icon-theme");
        fs::create_dir_all(&directory).expect("icon directory should be created");
        fs::write(
            directory.join("icon-theme.json"),
            r##"{
                "format": "ruby-client-icon-theme",
                "version": 1,
                "id": "missing-icons",
                "name": "Missing Icons",
                "icons": {"arrow": ["m9 18 6-6-6-6"]}
            }"##,
        )
        .expect("icon metadata should be written");
        assert!(validate_icon_theme(&directory).is_err());
        fs::remove_dir_all(directory).expect("icon directory should be removed");
    }

    #[test]
    fn rejects_unsafe_runtime_paths() {
        let root = temporary_path("runtime-root");
        assert!(safe_runtime_file_path(&root, "../outside").is_err());
        assert!(safe_runtime_file_path(&root, "bin/java").is_ok());
    }

    #[test]
    fn rejects_missing_directory() {
        let missing = temporary_path("missing-directory");
        assert!(validate_directory(&missing).is_err());
    }

    #[test]
    fn reports_missing_tool_path() {
        let path = temporary_path("missing");
        let validation = validate_tool_path(&path).expect("validation should succeed");
        assert!(!validation.exists);
        assert_eq!(validation.kind, "missing");
    }

    #[test]
    fn validates_metadata_urls() {
        assert!(
            validate_metadata_url(
                "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"
            )
            .is_ok()
        );
        assert!(validate_metadata_url("ftp://example.com/manifest.json").is_err());
        assert!(validate_metadata_url("not a URL").is_err());
    }

    #[test]
    fn only_allows_supported_secure_keys() {
        assert!(validate_secret_key("services.microsoftClientId").is_ok());
        assert!(validate_secret_key("services.curseforgeApiKey").is_ok());
        assert!(validate_secret_key("services.unknown").is_err());
        assert!(validate_secret_key("account.refresh.account-id").is_ok());
    }

    #[test]
    fn creates_rfc_pkce_challenge() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            pkce_challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn generates_custom_oauth_pkce_verifier() {
        let verifier = generate_oauth_challenge();
        assert_eq!(verifier.len(), 128);
        assert!(
            verifier
                .chars()
                .all(|character| character.is_ascii_hexdigit())
        );
    }

    #[test]
    fn builds_ely_authorization_url_with_minimum_scopes() {
        let url = build_ely_authorization_url("test-client", "expected-state")
            .expect("Ely.by authorization URL should build");
        let parsed = reqwest::Url::parse(&url).expect("Ely.by URL should parse");
        let query = parsed
            .query_pairs()
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(
            query.get("client_id").map(|value| value.as_ref()),
            Some("test-client")
        );
        assert_eq!(
            query.get("state").map(|value| value.as_ref()),
            Some("expected-state")
        );
        assert_eq!(
            query.get("scope").map(|value| value.as_ref()),
            Some("account_info offline_access")
        );
        assert_eq!(
            query.get("redirect_uri").map(|value| value.as_ref()),
            Some("http://127.0.0.1:8787/callback")
        );
    }

    #[test]
    fn validates_ely_callback_state() {
        let url = reqwest::Url::parse(
            "http://127.0.0.1:8787/callback?code=test-code&state=expected-state",
        )
        .expect("callback URL should parse");
        assert_eq!(
            parse_ely_callback_url(&url, "expected-state").ok(),
            Some("test-code".to_string())
        );
        assert!(parse_ely_callback_url(&url, "wrong-state").is_err());
    }

    #[test]
    fn parses_ely_oauth_response() {
        let token = parse_ely_oauth_response(
            r#"{"access_token":"access","refresh_token":"refresh"}"#,
            reqwest::StatusCode::OK,
        )
        .expect("Ely.by token response should parse");
        assert_eq!(token.access_token, "access");
        assert_eq!(token.refresh_token, "refresh");
        assert!(
            parse_ely_oauth_response(
                r#"{"error":"invalid_client","error_description":"bad client"}"#,
                reqwest::StatusCode::BAD_REQUEST,
            )
            .is_err()
        );
    }

    #[test]
    fn parses_ely_account_ids() {
        assert_eq!(
            ely_account_id(&serde_json::json!(123)).ok(),
            Some("123".to_string())
        );
        assert_eq!(
            ely_account_id(&serde_json::json!("account-id")).ok(),
            Some("account-id".to_string())
        );
    }

    #[test]
    fn rejects_a_second_microsoft_auth_attempt_while_one_is_in_flight() {
        let _test_lock = AUTH_GUARD_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let first = MicrosoftAuthGuard::acquire()
            .expect("first authentication attempt should acquire the guard");
        let second_attempt = std::thread::spawn(|| MicrosoftAuthGuard::acquire());
        assert!(
            second_attempt
                .join()
                .expect("second attempt thread should finish")
                .is_err()
        );
        drop(first);
        assert!(MicrosoftAuthGuard::acquire().is_ok());
    }

    #[test]
    fn releases_microsoft_auth_guard_after_failure() {
        let _test_lock = AUTH_GUARD_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let failure = || -> Result<(), String> {
            let _guard = MicrosoftAuthGuard::acquire()?;
            Err("authentication failed".to_string())
        };
        assert!(failure().is_err());
        assert!(MicrosoftAuthGuard::acquire().is_ok());
    }

    #[test]
    fn releases_microsoft_auth_guard_after_cancellation() {
        let _test_lock = AUTH_GUARD_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let cancelled = MicrosoftAuthGuard::acquire()
            .expect("cancelled authentication attempt should acquire the guard");
        drop(cancelled);
        assert!(MicrosoftAuthGuard::acquire().is_ok());
    }

    #[test]
    fn releases_microsoft_auth_guard_after_success() {
        let _test_lock = AUTH_GUARD_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let successful = MicrosoftAuthGuard::acquire()
            .expect("successful authentication attempt should acquire the guard");
        drop(successful);
        assert!(MicrosoftAuthGuard::acquire().is_ok());
    }

    #[test]
    fn frontend_repeated_sign_in_clicks_are_guarded() {
        let frontend = include_str!("../../src/main.ts");
        assert!(frontend.contains("if (accountAuthenticationInFlight) return;"));
        assert!(frontend.contains("button.dataset.accountEventsBound = \"true\""));
        assert!(frontend.contains("accountAuthenticationInFlight = false"));
    }

    #[test]
    fn builds_consumers_oauth_authorization_url() {
        let url = build_microsoft_authorization_url(
            "a666ee16-848c-4154-9918-d1fafbb537ca",
            "http://localhost:45231/callback",
            "challenge",
            "state",
        )
        .expect("authorization URL should build");
        let parsed = reqwest::Url::parse(&url).expect("authorization URL should parse");
        assert_eq!(parsed.host_str(), Some("login.microsoftonline.com"));
        assert_eq!(parsed.path(), "/consumers/oauth2/v2.0/authorize");
        let query = parsed
            .query_pairs()
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(
            query.get("response_type").map(|value| value.as_ref()),
            Some("code")
        );
        let scope = query
            .get("scope")
            .map(|value| value.as_ref())
            .expect("scope should be present");
        assert_eq!(scope, "XboxLive.SignIn offline_access");
        assert!(!scope.contains("User.Read"));
        assert_eq!(
            query.get("redirect_uri").map(|value| value.as_ref()),
            Some("http://localhost:45231/callback")
        );
    }

    #[test]
    fn sanitized_authorization_diagnostics_exclude_secrets() {
        let url = build_microsoft_authorization_url(
            "a666ee16-848c-4154-9918-d1fafbb537ca",
            "http://localhost:45231/callback",
            "private-pkce-verifier-challenge",
            "private-state-value",
        )
        .expect("authorization URL should build");
        let diagnostic =
            microsoft_authorization_diagnostics(&url).expect("diagnostics should build");
        assert!(diagnostic.contains("hostname=login.microsoftonline.com"));
        assert!(diagnostic.contains("path=/consumers/oauth2/v2.0/authorize"));
        assert!(diagnostic.contains("authority=consumers"));
        assert!(diagnostic.contains("redirect_uri=http://localhost:45231/callback"));
        assert!(diagnostic.contains("scopes=XboxLive.SignIn offline_access"));
        assert!(diagnostic.contains("response_type=code"));
        assert!(diagnostic.contains("pkce_method=S256"));
        assert!(!diagnostic.contains("private-state-value"));
        assert!(!diagnostic.contains("private-pkce-verifier-challenge"));
    }

    #[test]
    fn reports_exact_invalid_scope_error() {
        let error = parse_microsoft_oauth_response(
            r#"{"error":"invalid_scope","error_description":"The requested scope is invalid"}"#,
            reqwest::StatusCode::BAD_REQUEST,
            MicrosoftAuthStage::MicrosoftTokenExchange,
        )
        .expect_err("invalid_scope should fail");
        assert_eq!(
            error,
            "Microsoft authorization-code exchange stage failed: invalid_scope · The requested scope is invalid"
        );
    }

    #[test]
    fn captures_invalid_app_registration_error() {
        let body = r#"{"errorMessage":"Invalid app registration","access_token":"secret","identityToken":"secret"}"#;
        assert_eq!(
            minecraft_error_message(body),
            Some("Invalid app registration".to_string())
        );
        let sanitized = sanitized_minecraft_error_body(body);
        assert!(sanitized.contains("Invalid app registration"));
        assert!(!sanitized.contains("secret"));
    }

    #[test]
    fn captures_minecraft_error_message_without_tokens() {
        let body = r#"{"errorMessage":"XSTS error","authorization":"Bearer secret","refresh_token":"secret"}"#;
        assert_eq!(
            minecraft_error_message(body),
            Some("XSTS error".to_string())
        );
        let sanitized = sanitized_minecraft_error_body(body);
        assert!(sanitized.contains("XSTS error"));
        assert!(!sanitized.contains("secret"));
    }

    #[test]
    fn parses_runtime_localhost_callback() {
        let url = reqwest::Url::parse(
            "http://localhost:45231/callback?code=authorization-code&state=expected-state",
        )
        .expect("localhost callback URL should parse");
        assert_eq!(
            parse_localhost_callback_url(
                &url,
                "expected-state",
                "http://localhost:45231/callback",
            )
                .expect("localhost callback should be accepted"),
            "authorization-code"
        );
    }

    #[test]
    fn rejects_callback_with_port() {
        let url = reqwest::Url::parse(
            "http://localhost:45231/callback?code=authorization-code&state=expected-state",
        )
        .expect("localhost callback URL should parse");
        assert!(
            parse_localhost_callback_url(&url, "expected-state", "http://localhost:1234/callback",)
                .is_err()
        );
    }

    #[test]
    fn rejects_callback_path_suffix() {
        let url = reqwest::Url::parse(
            "http://localhost:45231/callback.evil?code=authorization-code&state=expected-state",
        )
        .expect("callback URL should parse");
        assert!(parse_localhost_callback_url(
            &url,
            "expected-state",
            "http://localhost:45231/callback",
        )
        .is_err());
    }

    #[test]
    fn rejects_localhost_callback_state_mismatch() {
        let url = reqwest::Url::parse(
            "http://localhost:45231/callback?code=authorization-code&state=wrong-state",
        )
        .expect("localhost callback URL should parse");
        assert!(parse_localhost_callback_url(
            &url,
            "expected-state",
            "http://localhost:45231/callback",
        )
        .is_err());
    }

    #[test]
    fn parses_exact_callback_request_path() {
        let request = "GET /callback?code=authorization-code&state=expected-state HTTP/1.1\r\nHost: localhost:45231\r\n\r\n";
        assert_eq!(
            parse_callback_request(request, "expected-state", "http://localhost:45231/callback",)
                .expect("callback request should be accepted"),
            "authorization-code"
        );
    }

    #[test]
    fn rejects_callback_request_path_mismatch() {
        let request = "GET /callback/extra?code=authorization-code&state=expected-state HTTP/1.1\r\nHost: localhost\r\n\r\n";
        assert!(
            parse_callback_request(request, "expected-state", "http://localhost:45231/callback",)
                .is_err()
        );
    }

    #[test]
    fn binds_ephemeral_loopback_callback_listener() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")
            .expect("ephemeral loopback listener should start");
        let address = listener
            .local_addr()
            .expect("listener should expose its assigned address");
        assert!(address.ip().is_loopback());
        assert_ne!(address.port(), 0);
    }

    #[test]
    fn reports_exact_auth_stage() {
        let error = stage_error(
            MicrosoftAuthStage::XstsAuthentication,
            "XSTS rejected the Microsoft account.",
        );
        assert_eq!(
            error,
            "XSTS authentication stage failed: XSTS rejected the Microsoft account."
        );
    }

    #[test]
    fn reports_application_configuration_stage() {
        assert_eq!(
            stage_error(
                MicrosoftAuthStage::ApplicationConfiguration,
                "A Ruby Client Microsoft Client ID is not configured.",
            ),
            "Microsoft application configuration stage failed: A Ruby Client Microsoft Client ID is not configured."
        );
    }

    #[test]
    fn validates_proxy_configuration() {
        let valid = ProxySettings {
            proxy_type: "http".to_string(),
            host: "127.0.0.1".to_string(),
            port: 8080,
            authentication: false,
            username: String::new(),
        };
        assert!(validate_proxy_settings(&valid).is_ok());

        let invalid_host = ProxySettings {
            host: "http://127.0.0.1".to_string(),
            ..valid.clone()
        };
        assert!(validate_proxy_settings(&invalid_host).is_err());

        let invalid_auth = ProxySettings {
            authentication: true,
            ..valid
        };
        assert!(validate_proxy_settings(&invalid_auth).is_err());
    }

    #[test]
    fn redacts_credentials_from_uploaded_logs() {
        let sanitized = sanitize_log_message(
            "accessToken=secret password: hunter2 authorization: Bearer abc api_key: xyz",
        );
        assert!(!sanitized.contains("secret"));
        assert!(!sanitized.contains("hunter2"));
        assert!(!sanitized.contains("Bearer abc"));
        assert!(!sanitized.contains("xyz"));
        assert!(sanitized.contains("[REDACTED]"));
    }

    #[test]
    fn validates_executable_file() {
        let path = temporary_path("executable");
        fs::write(&path, "#!/bin/sh\n").expect("test executable should be created");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
                .expect("test executable permissions should be set");
        }
        let validation = validate_tool_path(&path).expect("validation should succeed");
        assert!(validation.exists);
        assert_eq!(validation.kind, "executable");
        assert!(validation.executable);
        fs::remove_file(path).expect("test executable should be removed");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn validates_macos_app_bundle() {
        let path = temporary_app_path();
        fs::create_dir(&path).expect("test app bundle should be created");
        let validation = validate_tool_path(&path).expect("validation should succeed");
        assert!(validation.exists);
        assert_eq!(validation.kind, "app-bundle");
        assert!(validation.executable);
        fs::remove_dir(path).expect("test app bundle should be removed");
    }
}
