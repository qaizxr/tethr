use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};
use tethr::transfer::Manifest;

fn path_key(path: &Path) -> String {
    let raw = path.to_string_lossy();
    #[cfg(windows)]
    {
        let normalized = raw.replace('/', "\\");
        let stripped = normalized
            .strip_prefix(r"\\?\")
            .unwrap_or(normalized.as_str());
        let trimmed = if stripped.len() > 3 {
            stripped.trim_end_matches('\\')
        } else {
            stripped
        };
        trimmed.to_lowercase()
    }
    #[cfg(not(windows))]
    {
        raw.into_owned()
    }
}

pub struct Entry {
    pub folder: bool,
    pub bytes: u64,
}

/// Keep only the top-level rows after scanning. Nested files contribute to
/// their folder's size without making the UI walk the manifest on every frame.
pub struct Selection {
    pub entries: HashMap<String, Entry>,
    pub count: usize,
    pub skipped: usize,
    pub total: u64,
}

impl Selection {
    /// Look up an entry by top-level relative path, falling back to
    /// case-insensitive matching on Windows.
    #[allow(dead_code)]
    pub fn entry_for(&self, name: &str) -> Option<&Entry> {
        self.entries.get(name).or_else(|| {
            #[cfg(windows)]
            {
                let target = name.to_lowercase();
                self.entries
                    .iter()
                    .find(|(k, _)| k.to_lowercase() == target)
                    .map(|(_, v)| v)
            }
            #[cfg(not(windows))]
            {
                let _ = name;
                None
            }
        })
    }
}

impl From<Manifest> for Selection {
    fn from(manifest: Manifest) -> Self {
        let mut selection = Self {
            entries: HashMap::new(),
            count: manifest.items.len(),
            skipped: manifest.skipped,
            total: manifest.total(),
        };
        for item in manifest.items {
            if let Some((root, _)) = item.path.split_once('/') {
                // The scanner visits each directory before its children.
                if let Some(entry) = selection.entries.get_mut(root) {
                    entry.bytes = entry.bytes.saturating_add(item.size);
                }
            } else {
                selection.entries.insert(
                    item.path,
                    Entry {
                        folder: item.dir,
                        bytes: item.size,
                    },
                );
            }
        }
        selection
    }
}

pub enum ScanState {
    Empty,
    Scanning(u64),
    Ready(Selection),
    Failed(String),
}

pub struct StagedSelection {
    pub paths: Vec<PathBuf>,
    pub state: ScanState,
    next_id: u64,
}

impl StagedSelection {
    pub fn new(initial: Vec<PathBuf>) -> Self {
        let mut this = Self {
            paths: Vec::new(),
            state: ScanState::Empty,
            next_id: 0,
        };
        this.append_unique(initial);
        this
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    /// Append unique paths (case-insensitive & normalized on Windows), returning
    /// how many new entries were added.
    pub fn append_unique(&mut self, incoming: Vec<PathBuf>) -> usize {
        let mut seen: HashSet<String> = self.paths.iter().map(|p| path_key(p)).collect();
        let before = self.paths.len();
        self.paths
            .extend(incoming.into_iter().filter(|p| seen.insert(path_key(p))));
        self.paths.len() - before
    }

    pub fn remove(&mut self, index: usize) -> bool {
        if index < self.paths.len() {
            self.paths.remove(index);
            true
        } else {
            false
        }
    }

    /// Advance the scan generation and return `(scan_id, paths_snapshot)` when non-empty.
    pub fn begin_scan(&mut self) -> Option<(u64, Vec<PathBuf>)> {
        self.next_id += 1;
        if self.paths.is_empty() {
            self.state = ScanState::Empty;
            return None;
        }
        self.state = ScanState::Scanning(self.next_id);
        Some((self.next_id, self.paths.clone()))
    }

    pub fn apply_scan(&mut self, id: u64, result: Result<Selection, String>) {
        if matches!(self.state, ScanState::Scanning(current) if current == id) {
            self.state = match result {
                Ok(sel) => ScanState::Ready(sel),
                Err(err) => ScanState::Failed(err),
            };
        }
    }

    pub fn take_ready(&mut self) -> Option<Vec<PathBuf>> {
        if matches!(self.state, ScanState::Ready(_)) {
            self.state = ScanState::Empty;
            Some(std::mem::take(&mut self.paths))
        } else {
            None
        }
    }
}
