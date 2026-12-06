// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::{Path, PathBuf};
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::App;
use terminal::{MaybeNavigationTarget, PathLikeTarget};
use util::paths::home_dir;

static NO_OPEN: AtomicBool = AtomicBool::new(false);
static NO_OPEN_INIT: Once = Once::new();

fn no_open() -> bool {
    NO_OPEN_INIT
        .call_once(|| NO_OPEN.store(std::env::var("TARS_NO_OPEN").is_ok(), Ordering::Relaxed));
    NO_OPEN.load(Ordering::Relaxed)
}

/// Absolute path for a path-like target, or None when nothing exists there.
pub fn resolve(target: &PathLikeTarget) -> Option<PathBuf> {
    let path = absolute_path(&target.maybe_path, target.working_directory.as_deref())?;
    if path.exists() {
        return Some(path);
    }
    let without_location = strip_line_and_column(&path)?;
    without_location.exists().then_some(without_location)
}

fn absolute_path(raw: &str, working_directory: Option<&Path>) -> Option<PathBuf> {
    if raw == "~" {
        return Some(home_dir().clone());
    }
    if let Some(rest) = raw.strip_prefix("~/") {
        return Some(home_dir().join(rest));
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        Some(path.to_path_buf())
    } else {
        Some(working_directory?.join(path))
    }
}

/// `src/main.rs:12:3` names a location inside a file, so drop the location and
/// keep the file it points at.
fn strip_line_and_column(path: &Path) -> Option<PathBuf> {
    let (head, tail) = path.to_str()?.rsplit_once(':')?;
    if tail.is_empty() || !tail.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let head = match head.rsplit_once(':') {
        Some((head, column))
            if !column.is_empty() && column.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            head
        }
        _ => head,
    };
    Some(PathBuf::from(head))
}

/// Hands the click target to the system. Returns what was opened, or None when
/// a path target does not exist on disk.
pub fn open(target: &MaybeNavigationTarget, cx: &App) -> Option<String> {
    let shown = match target {
        MaybeNavigationTarget::Url(url) => {
            if !no_open() {
                cx.open_url(url);
            }
            url.clone()
        }
        MaybeNavigationTarget::PathLike(target) => {
            let path = resolve(target)?;
            if !no_open() {
                cx.open_with_system(&path);
            }
            path.to_string_lossy().into_owned()
        }
    };
    if no_open() {
        eprintln!("[debug] open {shown}");
    }
    Some(shown)
}
