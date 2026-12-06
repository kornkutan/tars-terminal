// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config;

const SESSION_FILE_NAME: &str = "session.json";
const SESSION_TEMP_NAME: &str = "session.json.tmp";

/// The single-window files written before windows were tracked get this id.
const LEGACY_WINDOW_ID: u64 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SplitAxis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Node {
    Leaf {
        tabs: Vec<PathBuf>,
        active: usize,
    },
    Split {
        axis: SplitAxis,
        a: Box<Node>,
        b: Box<Node>,
        fraction: f32,
    },
}

/// One false entry per split level, true when the walk took the second child.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    pub root: Node,
    pub focused: Vec<bool>,
}

impl Session {
    pub fn tab_count(&self) -> usize {
        fn count(node: &Node) -> usize {
            match node {
                Node::Leaf { tabs, .. } => tabs.len(),
                Node::Split { a, b, .. } => count(a) + count(b),
            }
        }
        count(&self.root)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_id: Option<u64>,
}

impl WindowBounds {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x: x as f64,
            y: y as f64,
            width: width as f64,
            height: height as f64,
            display_id: None,
        }
    }

    pub fn on_display(mut self, display_id: Option<u64>) -> Self {
        self.display_id = display_id;
        self
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedWindow {
    pub id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<WindowBounds>,
    pub session: Session,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SavedWindows {
    #[serde(default)]
    pub windows: Vec<SavedWindow>,
}

impl SavedWindows {
    pub fn next_id(&self) -> u64 {
        self.windows
            .iter()
            .map(|window| window.id)
            .max()
            .map_or(1, |id| id + 1)
    }

    pub fn window(&self, id: u64) -> Option<&SavedWindow> {
        self.windows.iter().find(|window| window.id == id)
    }

    pub fn upsert(&mut self, window: SavedWindow) {
        match self.windows.iter_mut().find(|saved| saved.id == window.id) {
            Some(slot) => *slot = window,
            None => self.windows.push(window),
        }
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.windows.len();
        self.windows.retain(|window| window.id != id);
        self.windows.len() != before
    }
}

#[derive(Deserialize)]
struct RawWindows {
    windows: Vec<SavedWindow>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawFile {
    Windows(RawWindows),
    Single(Session),
}

pub fn decode(text: &str) -> Result<SavedWindows, serde_json::Error> {
    let file = match serde_json::from_str::<RawFile>(text)? {
        RawFile::Windows(raw) => SavedWindows {
            windows: raw.windows,
        },
        RawFile::Single(session) => SavedWindows {
            windows: vec![SavedWindow {
                id: LEGACY_WINDOW_ID,
                bounds: None,
                session,
            }],
        },
    };
    Ok(file)
}

pub fn encode(file: &SavedWindows) -> Option<String> {
    match serde_json::to_string_pretty(file) {
        Ok(text) => Some(text),
        Err(error) => {
            eprintln!("session not saved: {error}");
            None
        }
    }
}

pub fn path() -> PathBuf {
    config::state_dir().join(SESSION_FILE_NAME)
}

fn file_path(dir: &Path) -> PathBuf {
    dir.join(SESSION_FILE_NAME)
}

pub fn load() -> Option<SavedWindows> {
    load_at(&config::state_dir())
}

fn load_at(dir: &Path) -> Option<SavedWindows> {
    let path = file_path(dir);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => {
            eprintln!("session not read, {}: {error}", path.display());
            return None;
        }
    };
    match decode(&text) {
        Ok(file) => Some(file),
        Err(error) => {
            eprintln!("session file is corrupt, {}: {error}", path.display());
            None
        }
    }
}

fn load_or_empty() -> SavedWindows {
    load().unwrap_or_default()
}

pub fn next_window_id() -> u64 {
    load_or_empty().next_id()
}

fn save_at(dir: &Path, file: &SavedWindows) -> bool {
    let Some(text) = encode(file) else {
        return false;
    };
    if let Err(error) = std::fs::create_dir_all(dir) {
        eprintln!("session not saved, {}: {error}", dir.display());
        return false;
    }
    let temp = dir.join(SESSION_TEMP_NAME);
    if let Err(error) = std::fs::write(&temp, text) {
        eprintln!("session not saved, {}: {error}", temp.display());
        return false;
    }
    let path = file_path(dir);
    if let Err(error) = std::fs::rename(&temp, &path) {
        eprintln!("session not saved, {}: {error}", path.display());
        return false;
    }
    true
}

/// Replaces this window's entry and leaves every other entry alone.
pub fn save_window(window: SavedWindow) -> Option<SavedWindows> {
    upsert_at(&config::state_dir(), window)
}

fn upsert_at(dir: &Path, window: SavedWindow) -> Option<SavedWindows> {
    let mut file = load_at(dir).unwrap_or_default();
    file.upsert(window);
    save_at(dir, &file).then_some(file)
}

pub fn forget_window(id: u64) -> Option<SavedWindows> {
    forget_at(&config::state_dir(), id)
}

fn forget_at(dir: &Path, id: u64) -> Option<SavedWindows> {
    let mut file = load_at(dir).unwrap_or_default();
    if !file.remove(id) {
        return Some(file);
    }
    save_at(dir, &file).then_some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf_path(node: &Node) -> Option<&str> {
        match node {
            Node::Leaf { tabs, .. } => tabs.first().and_then(|path| path.to_str()),
            Node::Split { .. } => None,
        }
    }

    fn leaf(path: &str) -> Node {
        Node::Leaf {
            tabs: vec![PathBuf::from(path)],
            active: 0,
        }
    }

    fn window(id: u64, path: &str) -> SavedWindow {
        SavedWindow {
            id,
            bounds: Some(WindowBounds::new(10., 20., 800., 600.)),
            session: Session {
                root: leaf(path),
                focused: Vec::new(),
            },
        }
    }

    #[test]
    fn test_upsert_replaces_own_entry_and_keeps_the_others() {
        let mut file = SavedWindows {
            windows: vec![window(1, "/one"), window(2, "/two")],
        };
        file.upsert(window(1, "/changed"));

        assert_eq!(file.windows.len(), 2);
        assert_eq!(file.windows[0].id, 1);
        assert_eq!(file.windows[1].id, 2);
        assert_eq!(leaf_path(&file.windows[0].session.root), Some("/changed"));
        assert_eq!(leaf_path(&file.windows[1].session.root), Some("/two"));
    }

    #[test]
    fn test_upsert_appends_a_window_that_is_not_in_the_file() {
        let mut file = SavedWindows {
            windows: vec![window(2, "/two")],
        };
        file.upsert(window(5, "/five"));

        assert_eq!(file.windows.len(), 2);
        assert_eq!(file.windows[1].id, 5);
        assert_eq!(file.next_id(), 6);
    }

    #[test]
    fn test_remove_drops_only_the_named_window() {
        let mut file = SavedWindows {
            windows: vec![window(1, "/one"), window(2, "/two")],
        };

        assert!(file.remove(1));
        assert_eq!(file.windows.len(), 1);
        assert_eq!(file.windows[0].id, 2);
        assert!(!file.remove(1));
        assert_eq!(file.windows.len(), 1);
    }

    #[test]
    fn test_next_id_starts_at_one_and_follows_the_highest() {
        assert_eq!(SavedWindows::default().next_id(), 1);

        let file = SavedWindows {
            windows: vec![window(3, "/three"), window(9, "/nine")],
        };
        assert_eq!(file.next_id(), 10);
    }

    #[test]
    fn test_old_single_window_file_still_loads() {
        let text = r#"{
            "root": { "kind": "leaf", "tabs": ["/old"], "active": 0 },
            "focused": []
        }"#;
        let file = decode(text).expect("old file decodes");

        assert_eq!(file.windows.len(), 1);
        assert_eq!(file.windows[0].id, LEGACY_WINDOW_ID);
        assert!(file.windows[0].bounds.is_none());
        assert_eq!(leaf_path(&file.windows[0].session.root), Some("/old"));
    }

    #[test]
    fn test_new_format_round_trips_and_keeps_file_order() {
        let file = SavedWindows {
            windows: vec![window(4, "/four"), window(1, "/one")],
        };
        let text = encode(&file).expect("encodes");
        let decoded = decode(&text).expect("decodes");

        assert_eq!(decoded.windows.len(), 2);
        assert_eq!(decoded.windows[0].id, 4);
        assert_eq!(decoded.windows[1].id, 1);
        assert_eq!(
            decoded.windows[0].bounds,
            Some(WindowBounds::new(10., 20., 800., 600.))
        );
    }

    #[test]
    fn test_saving_one_window_keeps_the_other_entries_on_disk() {
        let dir = std::env::temp_dir().join(format!("tars-session-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        upsert_at(&dir, window(1, "/one")).expect("first window saved");
        upsert_at(&dir, window(2, "/two")).expect("second window saved");
        let saved = upsert_at(&dir, window(1, "/changed")).expect("third save works");
        assert_eq!(saved.windows.len(), 2);

        let reread = load_at(&dir).expect("file reads back");
        assert_eq!(reread.windows.len(), 2);
        assert_eq!(reread.windows[0].id, 1);
        assert_eq!(leaf_path(&reread.windows[0].session.root), Some("/changed"));
        assert_eq!(leaf_path(&reread.windows[1].session.root), Some("/two"));
        assert!(!dir.join(SESSION_TEMP_NAME).exists());

        let after_close = forget_at(&dir, 1).expect("close rewrites the file");
        assert_eq!(after_close.windows.len(), 1);
        assert_eq!(load_at(&dir).expect("file reads back").windows[0].id, 2);

        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn test_bounds_round_trip_keeps_the_display_id() {
        let bounds = WindowBounds::new(10., 20., 800., 600.).on_display(Some(69732864));
        let file = SavedWindows {
            windows: vec![SavedWindow {
                id: 3,
                bounds: Some(bounds),
                session: Session {
                    root: leaf("/three"),
                    focused: Vec::new(),
                },
            }],
        };
        let text = encode(&file).expect("encodes");
        let decoded = decode(&text).expect("decodes");

        assert_eq!(decoded.windows[0].bounds, Some(bounds));
        assert_eq!(
            decoded.windows[0].bounds.and_then(|saved| saved.display_id),
            Some(69732864)
        );
    }

    #[test]
    fn test_bounds_without_a_display_id_load_and_stay_out_of_the_file() {
        let text = r#"{
            "windows": [
                {
                    "id": 2,
                    "bounds": { "x": 1.0, "y": 2.0, "width": 640.0, "height": 480.0 },
                    "session": {
                        "root": { "kind": "leaf", "tabs": ["/old"], "active": 0 },
                        "focused": []
                    }
                }
            ]
        }"#;
        let file = decode(text).expect("bounds without a display id decode");
        let bounds = file.windows[0].bounds.expect("bounds kept");

        assert_eq!(bounds, WindowBounds::new(1., 2., 640., 480.));
        assert_eq!(bounds.display_id, None);
        assert!(!encode(&file).expect("encodes").contains("display_id"));
    }
}
