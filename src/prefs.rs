use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs, path::PathBuf, time::Duration};
use tethr::{network::Peer, transfer::Conflict};

pub fn is_valid_device_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

/// Read whether the Explorer "Send with Tethr" context menu is currently registered.
pub fn is_explorer_enabled() -> bool {
    if cfg!(test) {
        return false;
    }
    #[cfg(windows)]
    {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        let user = RegKey::predef(HKEY_CURRENT_USER);
        user.open_subkey(r"Software\Classes\*\shell\Tethr.Send")
            .is_ok()
            && user
                .open_subkey(r"Software\Classes\Directory\shell\Tethr.Send")
                .is_ok()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(test)]
pub fn storage() -> PathBuf {
    thread_local! {
        static DIR: tempfile::TempDir = tempfile::tempdir().expect("test settings directory");
    }
    DIR.with(|dir| dir.path().to_owned())
}

#[cfg(not(test))]
pub fn storage() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let base = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir);
        let new_dir = base.join("Tethr");
        let legacy = base.join("Kable");
        // One-time rename migration from the pre-Tethr name: settings, device
        // identity and trust carry over. If the rename fails (e.g. an old
        // instance still has files open), keep using the legacy folder rather
        // than orphaning the existing identity.
        if !new_dir.exists() && legacy.exists() {
            match fs::rename(&legacy, &new_dir) {
                Ok(()) => new_dir,
                Err(_) => legacy,
            }
        } else {
            new_dir
        }
    })
    .clone()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobKind {
    #[serde(rename = "Send")]
    Send,
    #[serde(rename = "Receive")]
    Receive,
    #[serde(rename = "Speed test")]
    SpeedTest,
}

impl JobKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Send => "Send",
            Self::Receive => "Receive",
            Self::SpeedTest => "Speed test",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HistoryFilter {
    #[default]
    All,
    Sent,
    Received,
    SpeedTest,
    Interrupted,
}

impl HistoryFilter {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::All, "All"),
        (Self::Sent, "Sent"),
        (Self::Received, "Received"),
        (Self::SpeedTest, "Speed tests"),
        (Self::Interrupted, "Interrupted"),
    ];

    pub fn matches(self, record: &Record) -> bool {
        match self {
            Self::All => true,
            Self::Sent => record.kind == JobKind::Send,
            Self::Received => record.kind == JobKind::Receive,
            Self::SpeedTest => record.kind == JobKind::SpeedTest,
            Self::Interrupted => !record.is_complete(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SettingsCategory {
    #[default]
    General,
    Transfers,
    Network,
    About,
}

impl SettingsCategory {
    pub const ALL: [Self; 4] = [Self::General, Self::Transfers, Self::Network, Self::About];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Transfers => "Transfers",
            Self::Network => "Network",
            Self::About => "About",
        }
    }

    pub fn keywords(self) -> &'static str {
        match self {
            Self::General => {
                "general startup launch sign in explorer background system tray windows close idle send with tethr motion animations"
            }
            Self::Transfers => {
                "transfers destination folder files downloads conflicts overwrite existing files keep both replace skip discard unfinished speed units gbps mb/s performance"
            }
            Self::Network => {
                "network device computer name server port address security trusted devices auto-accept automatic accept forget pairing"
            }
            Self::About => {
                "about version hammerscale keyboard shortcuts diagnostics export logs troubleshooting"
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SpeedTab {
    #[default]
    Network,
    Drive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuId {
    ClearHistory,
}

pub const COMPLETE_STATUS: &str = "Complete";

#[derive(Serialize, Deserialize, Clone)]
pub struct Record {
    #[serde(default)]
    pub link: String,
    #[serde(default)]
    pub file: String,
    pub peer: String,
    pub kind: JobKind,
    pub bytes: u64,
    pub elapsed: f64,
    pub status: String,
    pub destination: Option<PathBuf>,
    pub paths: Vec<PathBuf>,
    pub when: u64,
}

impl Record {
    pub fn is_complete(&self) -> bool {
        self.status == COMPLETE_STATUS
    }

    pub fn matches_search(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        let fields = [
            self.peer.to_lowercase(),
            self.file.to_lowercase(),
            self.link.to_lowercase(),
            self.kind.label().to_lowercase(),
            self.status.to_lowercase(),
        ];
        query.split_whitespace().all(|word| {
            fields.iter().any(|field| field.contains(word))
                || self
                    .paths
                    .iter()
                    .filter_map(|p| p.file_name())
                    .any(|name| name.to_string_lossy().to_lowercase().contains(word))
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub explorer: bool,
    pub startup: bool,
    pub pending: Vec<(Peer, Vec<PathBuf>)>,
    pub name: String,
    pub dir: PathBuf,
    pub trusted: HashMap<String, String>,
    pub port: u16,
    pub gbits: bool,
    pub history: Vec<Record>,
    pub reduce_motion: bool,
    pub width: f32,
    pub height: f32,
    pub auto: bool,
    pub conflict: Conflict,
    pub background: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            explorer: false,
            startup: false,
            pending: vec![],
            name: std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows PC".into()),
            dir: dirs::download_dir().unwrap_or_else(storage).join("Tethr"),
            trusted: HashMap::new(),
            port: 47321,
            gbits: false,
            history: vec![],
            reduce_motion: false,
            width: 1000.,
            height: 680.,
            auto: false,
            conflict: Conflict::KeepBoth,
            background: false,
        }
    }
}

impl Prefs {
    pub fn load() -> Self {
        let dir = storage();
        let path = dir.join("settings.json");
        let Ok(bytes) = fs::read(&path) else {
            return Self::default();
        };
        let mut prefs = match serde_json::from_slice::<Self>(&bytes) {
            Ok(prefs) => prefs,
            Err(_) => {
                // Preserve corrupt settings rather than silently wiping trusted peers & history.
                let backup = dir.join("settings.json.corrupt");
                let _ = fs::copy(&path, &backup);
                return Self::default();
            }
        };
        let defaults = Self::default();
        prefs.name = prefs.name.trim().to_owned();
        if !is_valid_device_name(&prefs.name) {
            prefs.name = if is_valid_device_name(&defaults.name) {
                defaults.name
            } else {
                "Windows PC".into()
            };
        }
        if prefs.port < 1024 {
            prefs.port = defaults.port;
        }
        if !prefs.width.is_finite() || prefs.width < 200. {
            prefs.width = defaults.width;
        }
        if !prefs.height.is_finite() || prefs.height < 200. {
            prefs.height = defaults.height;
        }
        prefs
    }

    pub fn save(&self) -> anyhow::Result<()> {
        if cfg!(test) {
            return Ok(());
        }
        use std::io::Write;
        let dir = storage();
        fs::create_dir_all(&dir)?;
        let payload = serde_json::to_vec_pretty(self)?;
        let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
        tmp.write_all(&payload)?;
        tmp.as_file().sync_all()?;
        // Close the file handle before persisting so Windows AV scanners or
        // open-handle replace checks do not block atomic replacement.
        let mut temp_path = tmp.into_temp_path();
        let target = dir.join("settings.json");
        for attempt in 0..5u64 {
            match temp_path.persist(&target) {
                Ok(()) => return Ok(()),
                Err(err) => {
                    let retryable = err.error.kind() == std::io::ErrorKind::PermissionDenied
                        || matches!(err.error.raw_os_error(), Some(5 | 32));
                    if !retryable || attempt == 4 {
                        return Err(err.error.into());
                    }
                    temp_path = err.path;
                    std::thread::sleep(Duration::from_millis(25 * (attempt + 1)));
                }
            }
        }
        Ok(())
    }

    pub fn diagnostics_report(&self, adapter_count: usize) -> String {
        let details = self
            .history
            .iter()
            .map(|r| {
                format!(
                    "{} {} bytes, {:.2} seconds, {}",
                    r.kind.label(),
                    r.bytes,
                    r.elapsed,
                    if r.is_complete() {
                        "verified"
                    } else {
                        "interrupted"
                    }
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "Tethr {}\nAdapters {}\n{details}",
            env!("CARGO_PKG_VERSION"),
            adapter_count
        )
    }
}
