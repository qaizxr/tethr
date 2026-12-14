use tethr::{network::Peer, transfer::Conflict};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{collections::HashMap, fs, path::PathBuf};

#[cfg(test)]
pub fn storage() -> PathBuf {
    thread_local! {
        static DIR: tempfile::TempDir = tempfile::tempdir().expect("test settings directory");
    }
    DIR.with(|dir| dir.path().to_owned())
}

#[cfg(not(test))]
pub fn storage() -> PathBuf {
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Appearance {
    Dark,
    Light,
    #[default]
    System,
}

impl Appearance {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
            Self::System => "System",
        }
    }

    /// Whether this appearance preference resolves to light, given the
    /// operating system's own light/dark setting.
    pub fn is_light(self, system_light: bool) -> bool {
        match self {
            Self::Light => true,
            Self::Dark => false,
            Self::System => system_light,
        }
    }

    /// The Rune colour scheme for this preference.
    pub fn color_scheme(self) -> rune::ColorScheme {
        match self {
            Self::Dark => rune::ColorScheme::Dark,
            Self::Light => rune::ColorScheme::Light,
            Self::System => rune::ColorScheme::System,
        }
    }
}

impl Serialize for Appearance {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let code: u8 = match self {
            Self::Dark => 0,
            Self::Light => 1,
            Self::System => 2,
        };
        s.serialize_u8(code)
    }
}

impl<'de> Deserialize<'de> for Appearance {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let code = u8::deserialize(d)?;
        Ok(match code {
            0 => Self::Dark,
            1 => Self::Light,
            _ => Self::System,
        })
    }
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
                "general startup launch sign in explorer background system tray windows close idle send with tethr theme light dark system appearance motion animations"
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
                || self.paths.iter().filter_map(|p| p.file_name()).any(|name| {
                    name.to_string_lossy().to_lowercase().contains(word)
                })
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
    pub appearance: Appearance,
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
            appearance: Appearance::System,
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
        fs::read(storage().join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        if cfg!(test) {
            return Ok(());
        }
        use std::io::Write;
        let dir = storage();
        fs::create_dir_all(&dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
        tmp.write_all(&serde_json::to_vec_pretty(self)?)?;
        tmp.persist(dir.join("settings.json"))?;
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
