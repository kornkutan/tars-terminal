// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::config;

const SESSION_FILE_NAME: &str = "session.json";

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

pub fn path() -> PathBuf {
    config::state_dir().join(SESSION_FILE_NAME)
}

pub fn load() -> Option<Session> {
    let path = path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => {
            eprintln!("session not read, {}: {error}", path.display());
            return None;
        }
    };
    match serde_json::from_str(&text) {
        Ok(session) => Some(session),
        Err(error) => {
            eprintln!("session file is corrupt, {}: {error}", path.display());
            None
        }
    }
}

pub fn save(session: &Session) {
    let path = path();
    match path.parent() {
        Some(dir) => {
            if let Err(error) = std::fs::create_dir_all(dir) {
                eprintln!("session not saved, {}: {error}", dir.display());
                return;
            }
        }
        None => return,
    }
    let text = match serde_json::to_string_pretty(session) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("session not saved: {error}");
            return;
        }
    };
    if let Err(error) = std::fs::write(&path, text) {
        eprintln!("session not saved, {}: {error}", path.display());
    }
}
