// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    Along, AnyElement, App, Axis, Bounds, ClickEvent, Context, DragMoveEvent, Entity, FocusHandle,
    Focusable, Hsla, KeyBinding, Keystroke, MouseButton, MouseDownEvent, Pixels, Render,
    Subscription, Task, Window, actions, div, prelude::*, px,
};
use theme::ActiveTheme;
use util::paths::home_dir;

use crate::session::{self, SavedWindow, Session, WindowBounds};
use crate::terminal::TerminalView;

actions!(
    tars,
    [
        NewTab,
        CloseTab,
        NextTab,
        PreviousTab,
        SplitRight,
        SplitDown,
        MoveFocusLeft,
        MoveFocusRight,
        MoveFocusUp,
        MoveFocusDown,
        SelectTab1,
        SelectTab2,
        SelectTab3,
        SelectTab4,
        SelectTab5,
        SelectTab6,
        SelectTab7,
        SelectTab8,
        SelectTab9
    ]
);

/// A tab carried by the pointer while it is being reordered.
struct TabDrag {
    path: NodePath,
    index: usize,
    label: String,
}

struct TabPreview(String);

impl Render for TabPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors();
        div()
            .px(px(8.))
            .py(px(3.))
            .border_1()
            .border_color(colors.border)
            .rounded_sm()
            .bg(colors.tab_active_background)
            .text_sm()
            .text_color(colors.text)
            .child(self.0.clone())
    }
}

const TITLE_BAR_HEIGHT: f32 = 32.;
const TRAFFIC_LIGHT_PADDING: f32 = 84.;
const TAB_MIN_WIDTH: f32 = 96.;
const TAB_MAX_WIDTH: f32 = 220.;
const DIVIDER_SIZE: f32 = 6.;
const MIN_PANE_WIDTH: f32 = 140.;
const MIN_PANE_HEIGHT: f32 = 100.;
const MAX_SPLIT_DEPTH: u8 = 32;
const SESSION_SAVE_DELAY: Duration = Duration::from_secs(2);

/// Where the first shell of a window starts.
pub enum Startup {
    Home,
    Directory(PathBuf),
    RestoreSession,
}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-t", NewTab, None),
        KeyBinding::new("cmd-w", CloseTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        KeyBinding::new("cmd-}", NextTab, None),
        KeyBinding::new("cmd-{", PreviousTab, None),
        KeyBinding::new("cmd-d", SplitRight, None),
        KeyBinding::new("cmd-shift-d", SplitDown, None),
        KeyBinding::new("cmd-alt-left", MoveFocusLeft, None),
        KeyBinding::new("cmd-alt-right", MoveFocusRight, None),
        KeyBinding::new("cmd-alt-up", MoveFocusUp, None),
        KeyBinding::new("cmd-alt-down", MoveFocusDown, None),
        KeyBinding::new("cmd-1", SelectTab1, None),
        KeyBinding::new("cmd-2", SelectTab2, None),
        KeyBinding::new("cmd-3", SelectTab3, None),
        KeyBinding::new("cmd-4", SelectTab4, None),
        KeyBinding::new("cmd-5", SelectTab5, None),
        KeyBinding::new("cmd-6", SelectTab6, None),
        KeyBinding::new("cmd-7", SelectTab7, None),
        KeyBinding::new("cmd-8", SelectTab8, None),
        KeyBinding::new("cmd-9", SelectTab9, None),
    ]);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    A,
    B,
}

impl Side {
    fn bit(self) -> u64 {
        match self {
            Side::A => 0,
            Side::B => 1,
        }
    }
}

/// Address of a node in the split tree: one bit per level, set when the walk
/// took the second child.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
struct NodePath {
    bits: u64,
    depth: u8,
}

impl NodePath {
    fn root() -> Self {
        Self::default()
    }

    fn side_at(&self, depth: u8) -> Side {
        if (self.bits >> depth) & 1 == 1 {
            Side::B
        } else {
            Side::A
        }
    }

    fn child(&self, side: Side) -> Self {
        Self {
            bits: self.bits | (side.bit() << self.depth),
            depth: self.depth + 1,
        }
    }

    fn parent(&self) -> Self {
        Self {
            bits: self.bits & !(1u64 << (self.depth - 1)),
            depth: self.depth - 1,
        }
    }

    fn last_side(&self) -> Side {
        self.side_at(self.depth - 1)
    }

    fn is_root(&self) -> bool {
        self.depth == 0
    }

    fn is_first(&self) -> bool {
        self.bits == 0
    }

    /// Element ids live in one flat namespace per window, so the path is packed
    /// above the per-leaf index.
    fn pack(&self, index: usize) -> usize {
        (self.bits as usize) << 8 | index.min(255)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    fn axis(self) -> Axis {
        match self {
            Direction::Left | Direction::Right => Axis::Horizontal,
            Direction::Up | Direction::Down => Axis::Vertical,
        }
    }

    fn forward(self) -> bool {
        matches!(self, Direction::Right | Direction::Down)
    }
}

struct Tab {
    view: Entity<TerminalView>,
    _subscriptions: Vec<Subscription>,
}

impl Tab {
    fn new(view: Entity<TerminalView>, window: &mut Window, cx: &mut Context<Pane>) -> Self {
        // Every view change repaints the tab label; a shell that exited closes the tab.
        let repaint = cx.observe(&view, |_, _, cx| cx.notify());
        let exited = cx.subscribe_in(&view, window, |pane, view, _, window, cx| {
            pane.close_exited_tab(view.clone(), window, cx)
        });
        Self {
            view,
            _subscriptions: vec![repaint, exited],
        }
    }
}

struct Leaf {
    tabs: Vec<Tab>,
    active: usize,
}

struct Split {
    axis: Axis,
    a: Box<PaneNode>,
    b: Box<PaneNode>,
    fraction: f32,
}

enum PaneNode {
    Leaf(Leaf),
    Split(Split),
}

impl PaneNode {
    fn empty() -> Self {
        PaneNode::Leaf(Leaf {
            tabs: Vec::new(),
            active: 0,
        })
    }
}

struct DividerDrag {
    path: NodePath,
}

struct DividerPreview;

impl Render for DividerPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size(px(0.))
    }
}

pub struct Pane {
    window_id: u64,
    root: PaneNode,
    focused: NodePath,
    /// Body bounds of every leaf, recorded by the last paint.
    leaf_bounds: Vec<(NodePath, Bounds<Pixels>)>,
    window_title: String,
    /// Dropping the pending task cancels its save debounce.
    _save_task: Option<Task<()>>,
}

impl Pane {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        startup: Startup,
        window_id: u64,
        command: Option<String>,
    ) -> Self {
        let mut this = Self {
            window_id,
            root: PaneNode::empty(),
            focused: NodePath::root(),
            leaf_bounds: Vec::new(),
            window_title: String::new(),
            _save_task: None,
        };
        this.open_start(startup, command, window, cx);
        this.spawn_debug_tabs(window, cx);
        this.spawn_debug_splits(window, cx);
        this.spawn_debug_focus(window, cx);
        this.spawn_debug_keys(window, cx);
        this.spawn_debug_windows(window, cx);
        this
    }

    fn open_start(
        &mut self,
        startup: Startup,
        command: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match startup {
            Startup::Directory(directory) => self.push_tab(Some(directory), command, window, cx),
            Startup::Home => self.push_tab(None, command, window, cx),
            Startup::RestoreSession => {
                if !self.restore_session(command.clone(), window, cx) {
                    self.push_tab(None, command, window, cx);
                }
            }
        }
    }

    fn restore_session(
        &mut self,
        command: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let session = session::load()
            .and_then(|file| {
                file.window(self.window_id)
                    .map(|saved| saved.session.clone())
            })
            .filter(|session| session.tab_count() > 0);
        let Some(session) = session else {
            debug_session(&format!("nothing to restore for window {}", self.window_id));
            return false;
        };
        self.restore(session, command, window, cx);
        true
    }

    pub fn restore(
        &mut self,
        saved: Session,
        command: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut command = command;
        self.root = build_node(&saved.root, &mut command, window, cx);
        self.focused = node_path(&saved.focused);
        self.focus_active_tab(window, cx);
        if std::env::var("TARS_DEBUG").is_ok() {
            let (panes, tabs) = count_panes(&self.root);
            eprintln!(
                "[debug] session restored window {}: {panes} panes {tabs} tabs from {}",
                self.window_id,
                session::path().display()
            );
        }
    }

    pub fn snapshot(&self, cx: &App) -> Session {
        Session {
            root: snapshot_node(&self.root, cx),
            focused: (0..self.focused.depth)
                .map(|depth| self.focused.side_at(depth) == Side::B)
                .collect(),
        }
    }

    pub fn save_session(&self, window: &Window, cx: &App) {
        let session = self.snapshot(cx);
        if session.tab_count() == 0 {
            return;
        }
        let bounds = window.bounds();
        let display_id = window.display(cx).map(|display| u64::from(display.id()));
        let saved = SavedWindow {
            id: self.window_id,
            bounds: Some(
                WindowBounds::new(
                    f32::from(bounds.origin.x),
                    f32::from(bounds.origin.y),
                    f32::from(bounds.size.width),
                    f32::from(bounds.size.height),
                )
                .on_display(display_id),
            ),
            session,
        };
        let file = session::save_window(saved);
        if std::env::var("TARS_DEBUG").is_ok() {
            let (panes, tabs) = count_panes(&self.root);
            match file {
                Some(file) => eprintln!(
                    "[debug] session saved window {}: {panes} panes {tabs} tabs, {} windows",
                    self.window_id,
                    file.windows.len()
                ),
                None => eprintln!("[debug] session not saved for window {}", self.window_id),
            }
        }
    }

    pub fn forget_session(&self) {
        let Some(file) = session::forget_window(self.window_id) else {
            return;
        };
        if std::env::var("TARS_DEBUG").is_ok() {
            eprintln!(
                "[debug] session forgot window {}, {} windows left",
                self.window_id,
                file.windows.len()
            );
        }
    }

    fn schedule_session_save(&mut self, window: &Window, cx: &mut Context<Self>) {
        self._save_task = Some(cx.spawn_in(window, async move |pane, cx| {
            cx.background_executor().timer(SESSION_SAVE_DELAY).await;
            pane.update_in(cx, |pane, window, cx| pane.save_session(window, cx))
                .ok();
        }));
    }

    fn node_at(&self, path: NodePath) -> Option<&PaneNode> {
        node_ref(&self.root, path)
    }

    fn node_at_mut(&mut self, path: NodePath) -> Option<&mut PaneNode> {
        node_ref_mut(&mut self.root, path)
    }

    fn leaf(&self, path: NodePath) -> Option<&Leaf> {
        match self.node_at(path)? {
            PaneNode::Leaf(leaf) => Some(leaf),
            PaneNode::Split(_) => None,
        }
    }

    fn leaf_mut(&mut self, path: NodePath) -> Option<&mut Leaf> {
        match self.node_at_mut(path)? {
            PaneNode::Leaf(leaf) => Some(leaf),
            PaneNode::Split(_) => None,
        }
    }

    /// Follows `path` as far as it still resolves, then descends into the first
    /// leaf so the result always points at a leaf in the current tree.
    fn clamp_focus(&self, path: NodePath) -> NodePath {
        let mut node = &self.root;
        let mut result = NodePath::root();
        let mut depth = 0;
        while let PaneNode::Split(split) = node {
            let side = if depth < path.depth {
                path.side_at(depth)
            } else {
                Side::A
            };
            node = match side {
                Side::A => &split.a,
                Side::B => &split.b,
            };
            result = result.child(side);
            depth += 1;
        }
        result
    }

    fn find_focused(
        &self,
        node: &PaneNode,
        path: NodePath,
        handle: &FocusHandle,
        cx: &App,
    ) -> Option<NodePath> {
        match node {
            PaneNode::Leaf(leaf) => leaf
                .tabs
                .iter()
                .any(|tab| tab.view.read(cx).focus_handle(cx) == *handle)
                .then_some(path),
            PaneNode::Split(split) => self
                .find_focused(&split.a, path.child(Side::A), handle, cx)
                .or_else(|| self.find_focused(&split.b, path.child(Side::B), handle, cx)),
        }
    }

    /// The leaf holding keyboard focus, falling back to the last leaf we activated.
    fn focused_path(&self, window: &Window, cx: &App) -> NodePath {
        window
            .focused(cx)
            .and_then(|handle| self.find_focused(&self.root, NodePath::root(), &handle, cx))
            .unwrap_or_else(|| self.clamp_focus(self.focused))
    }

    fn has_tabs(&self) -> bool {
        node_has_tabs(&self.root)
    }

    fn focus_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.clamp_focus(self.focused);
        self.focused = path;
        let handle = self
            .leaf(path)
            .and_then(|leaf| leaf.tabs.get(leaf.active))
            .map(|tab| tab.view.read(cx).focus_handle(cx));
        if let Some(handle) = handle {
            window.focus(&handle, cx);
        }
        cx.notify();
    }

    fn push_tab(
        &mut self,
        working_directory: Option<PathBuf>,
        command: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = crate::terminal::open_terminal(working_directory, command, window, cx);
        let tab = Tab::new(view, window, cx);
        let path = self.clamp_focus(self.focused);
        let Some(leaf) = self.leaf_mut(path) else {
            return;
        };
        leaf.tabs.push(tab);
        let index = leaf.tabs.len() - 1;
        self.activate_tab(path, index, window, cx);
    }

    fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focused = self.focused_path(window, cx);
        let working_directory = self.active_working_directory(self.focused, cx);
        self.push_tab(working_directory, None, window, cx);
    }

    fn activate_tab(
        &mut self,
        path: NodePath,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handle = {
            let Some(leaf) = self.leaf_mut(path) else {
                return;
            };
            if index >= leaf.tabs.len() {
                return;
            }
            leaf.active = index;
            leaf.tabs[index].view.read(cx).focus_handle(cx)
        };
        self.focused = path;
        window.focus(&handle, cx);
        self.schedule_session_save(window, cx);
        cx.notify();
    }

    /// A shell that exited takes its tab with it, and the window when it held
    /// the last tab.
    fn close_exited_tab(
        &mut self,
        view: Entity<TerminalView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !view.read(cx).has_exited() {
            return;
        }
        let Some(path) = self.leaf_of(&view, &self.root, NodePath::root()) else {
            return;
        };
        let index = self
            .leaf(path)
            .and_then(|leaf| leaf.tabs.iter().position(|tab| tab.view == view))
            .unwrap_or(0);
        self.close_tab(path, index, window, cx);
    }

    /// Numbers follow the tab order in the focused pane, starting at 1.
    fn select_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.focused_path(window, cx);
        self.activate_tab(path, index, window, cx);
    }

    /// Puts the dragged tab where the tab under the pointer sits.
    fn drop_tab(
        &mut self,
        drag: &TabDrag,
        to_path: NodePath,
        to_index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self
            .leaf(drag.path)
            .and_then(|leaf| leaf.tabs.get(drag.index))
        else {
            return;
        };
        let view = tab.view.clone();
        let Some(target) = self.leaf(to_path) else {
            return;
        };
        let to_len = target.tabs.len();

        let source = self.leaf_mut(drag.path).unwrap();
        let tab = source.tabs.remove(drag.index);
        source.active = source.active.min(source.tabs.len().saturating_sub(1));
        let source_empty = source.tabs.is_empty();
        // Taking the tab out first shifts the tabs behind it one slot left.
        let index = if drag.path == to_path && drag.index < to_index {
            to_index - 1
        } else {
            to_index
        }
        .min(if drag.path == to_path {
            to_len - 1
        } else {
            to_len
        });
        let leaf = self.leaf_mut(to_path).unwrap();
        leaf.tabs.insert(index, tab);
        leaf.active = index;
        if drag.path != to_path && source_empty {
            // Removing an empty leaf reshapes the tree, so the moved tab is
            // looked up again instead of trusting the old paths.
            self.drop_leaf(drag.path);
        }
        let path = self
            .leaf_of(&view, &self.root, NodePath::root())
            .unwrap_or(to_path);
        self.activate_tab(path, index, window, cx);
    }

    fn leaf_of(
        &self,
        view: &Entity<TerminalView>,
        node: &PaneNode,
        path: NodePath,
    ) -> Option<NodePath> {
        match node {
            PaneNode::Leaf(leaf) => leaf
                .tabs
                .iter()
                .any(|tab| &tab.view == view)
                .then_some(path),
            PaneNode::Split(split) => self
                .leaf_of(view, &split.a, path.child(Side::A))
                .or_else(|| self.leaf_of(view, &split.b, path.child(Side::B))),
        }
    }

    fn next_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.focused_path(window, cx);
        let Some(leaf) = self.leaf(path) else {
            return;
        };
        if leaf.tabs.len() < 2 {
            return;
        }
        let index = (leaf.active + 1) % leaf.tabs.len();
        self.activate_tab(path, index, window, cx);
    }

    fn prev_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.focused_path(window, cx);
        let Some(leaf) = self.leaf(path) else {
            return;
        };
        if leaf.tabs.len() < 2 {
            return;
        }
        let index = (leaf.active + leaf.tabs.len() - 1) % leaf.tabs.len();
        self.activate_tab(path, index, window, cx);
    }

    fn close_focused_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.focused_path(window, cx);
        let index = self.leaf(path).map(|leaf| leaf.active).unwrap_or(0);
        self.close_tab(path, index, window, cx);
    }

    fn close_tab(
        &mut self,
        path: NodePath,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next_active = {
            let Some(leaf) = self.leaf_mut(path) else {
                return;
            };
            if index >= leaf.tabs.len() {
                return;
            }
            leaf.tabs.remove(index);
            if leaf.tabs.is_empty() {
                None
            } else {
                leaf.active = index.saturating_sub(1).min(leaf.tabs.len() - 1);
                Some(leaf.active)
            }
        };

        match next_active {
            Some(active) => self.activate_tab(path, active, window, cx),
            None => {
                self.drop_leaf(path);
                if !self.has_tabs() {
                    // The window goes with its last tab; the app only quits when
                    // that was the last terminal window.
                    let last = cx
                        .windows()
                        .iter()
                        .filter(|handle| handle.downcast::<crate::app::AppView>().is_some())
                        .count()
                        <= 1;
                    self.forget_session();
                    window.remove_window();
                    if last {
                        crate::stats::report();
                        cx.quit();
                    }
                    return;
                }
                self.focus_active_tab(window, cx);
                self.schedule_session_save(window, cx);
            }
        }
    }

    /// Removes an empty leaf and puts its sibling where their parent stood.
    fn drop_leaf(&mut self, path: NodePath) {
        if path.is_root() {
            self.root = PaneNode::empty();
            self.focused = NodePath::root();
            return;
        }

        let parent = path.parent();
        let survivor = {
            let Some(PaneNode::Split(split)) = self.node_at_mut(parent) else {
                return;
            };
            match path.last_side() {
                Side::A => std::mem::replace(&mut split.b, Box::new(PaneNode::empty())),
                Side::B => std::mem::replace(&mut split.a, Box::new(PaneNode::empty())),
            }
        };

        let Some(slot) = self.node_at_mut(parent) else {
            return;
        };
        *slot = *survivor;
        self.focused = self.clamp_focus(parent);
    }

    fn split(&mut self, axis: Axis, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.focused_path(window, cx);
        if path.depth >= MAX_SPLIT_DEPTH {
            return;
        }
        let working_directory = self.active_working_directory(path, cx);
        let view = crate::terminal::open_terminal(working_directory, None, window, cx);
        let tab = Tab::new(view, window, cx);
        let new_leaf = PaneNode::Leaf(Leaf {
            tabs: vec![tab],
            active: 0,
        });

        let Some(new_path) = split_node(&mut self.root, path, axis, new_leaf) else {
            return;
        };
        self.focused = new_path;
        self.focus_active_tab(window, cx);
        self.schedule_session_save(window, cx);
    }

    fn move_focus(&mut self, direction: Direction, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.focused_path(window, cx);
        let next = self.nearest_leaf(current, direction).unwrap_or_else(|| {
            leaf_in_direction(&self.root, NodePath::root(), current, direction).unwrap_or(current)
        });
        if next == current {
            return;
        }
        self.focused = next;
        self.focus_active_tab(window, cx);
        self.schedule_session_save(window, cx);
    }

    /// Nearest leaf in `direction`, judged on the painted bounds: smallest gap
    /// along the direction, then the closest center across it.
    fn nearest_leaf(&self, current: NodePath, direction: Direction) -> Option<NodePath> {
        let origin = self
            .leaf_bounds
            .iter()
            .find(|(path, _)| *path == current)?
            .1;
        let mut best: Option<(f32, f32, NodePath)> = None;
        for (path, bounds) in &self.leaf_bounds {
            if *path == current {
                continue;
            }
            let (gap, cross) = match direction {
                Direction::Left => (
                    f32::from(origin.left() - bounds.right()),
                    (f32::from(bounds.center().y) - f32::from(origin.center().y)).abs(),
                ),
                Direction::Right => (
                    f32::from(bounds.left() - origin.right()),
                    (f32::from(bounds.center().y) - f32::from(origin.center().y)).abs(),
                ),
                Direction::Up => (
                    f32::from(origin.top() - bounds.bottom()),
                    (f32::from(bounds.center().x) - f32::from(origin.center().x)).abs(),
                ),
                Direction::Down => (
                    f32::from(bounds.top() - origin.bottom()),
                    (f32::from(bounds.center().x) - f32::from(origin.center().x)).abs(),
                ),
            };
            // A hair of tolerance for divider rounding; anything more is not in that direction.
            if gap < -1.0 {
                continue;
            }
            let better =
                best.is_none_or(|(best_gap, best_cross, _)| (gap, cross) < (best_gap, best_cross));
            if better {
                best = Some((gap, cross, *path));
            }
        }
        best.map(|(_, _, path)| path)
    }

    fn resize(
        &mut self,
        path: NodePath,
        axis: Axis,
        event: &DragMoveEvent<DividerDrag>,
        cx: &mut Context<Self>,
    ) {
        if event.drag(cx).path != path {
            return;
        }
        let available = event.bounds.size.along(axis) - px(DIVIDER_SIZE);
        let min_px = if axis == Axis::Horizontal {
            MIN_PANE_WIDTH
        } else {
            MIN_PANE_HEIGHT
        };
        let offset = event.event.position.along(axis) - event.bounds.origin.along(axis);
        let Some(fraction) = divider_fraction(f32::from(offset), f32::from(available), min_px)
        else {
            return;
        };

        let Some(split_fraction) = split_fraction_mut(&mut self.root, path) else {
            return;
        };
        cx.stop_propagation();
        if (*split_fraction - fraction).abs() < 0.001 {
            return;
        }
        *split_fraction = fraction;
        cx.notify();
    }

    fn active_working_directory(&self, path: NodePath, cx: &App) -> Option<PathBuf> {
        let leaf = self.leaf(path)?;
        let view = leaf.tabs.get(leaf.active)?.view.read(cx);
        view.terminal.as_ref()?.read(cx).working_directory()
    }

    fn sync_window_title(&mut self, window: &mut Window, cx: &App) {
        let path = self.focused_path(window, cx);
        let title = self
            .leaf(path)
            .and_then(|leaf| leaf.tabs.get(leaf.active))
            .map(|tab| tab.view.read(cx).title().to_string())
            .unwrap_or_default();
        let title = if title.is_empty() {
            "TARS Terminal".to_string()
        } else {
            title
        };
        if title != self.window_title {
            window.set_window_title(&title);
            self.window_title = title;
        }
    }

    fn spawn_debug_tabs(&self, window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |pane, cx| {
            let Ok(requested) = std::env::var("TARS_TABS") else {
                return;
            };
            let Ok(requested) = requested.parse::<usize>() else {
                return;
            };
            cx.background_executor().timer(Duration::from_secs(2)).await;
            for _ in 1..requested {
                let opened = pane.update_in(cx, |pane, window, cx| pane.new_tab(window, cx));
                if opened.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn spawn_debug_splits(&self, window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |pane, cx| {
            let Ok(requested) = std::env::var("TARS_SPLITS") else {
                return;
            };
            cx.background_executor().timer(Duration::from_secs(2)).await;
            if std::env::var("TARS_TABS").is_ok() {
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
            for step in requested.chars() {
                let axis = match step {
                    'r' => Axis::Horizontal,
                    'd' => Axis::Vertical,
                    _ => continue,
                };
                let split = pane.update_in(cx, |pane, window, cx| pane.split(axis, window, cx));
                if split.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn spawn_debug_keys(&self, window: &Window, cx: &mut Context<Self>) {
        let Ok(requested) = std::env::var("TARS_KEYS_SEQ") else {
            return;
        };
        // Every new window is a pane too; only the first one replays the keys.
        if cx.windows().len() > 1 {
            return;
        }
        let keys: Vec<Keystroke> = requested
            .split(',')
            .filter_map(|source| Keystroke::parse(source.trim().to_string().leak()).ok())
            .collect();
        cx.spawn_in(window, async move |_pane, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            for key in keys {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
                // The key must be dispatched without holding this entity, the
                // action handlers update the pane themselves.
                if cx
                    .update(|window, cx| window.dispatch_keystroke(key, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn spawn_debug_windows(&self, window: &Window, cx: &mut Context<Self>) {
        let Ok(requested) = std::env::var("TARS_WINDOWS") else {
            return;
        };
        let Ok(requested) = requested.parse::<usize>() else {
            return;
        };
        if cx.windows().len() > 1 {
            return;
        }
        cx.spawn_in(window, async move |_pane, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let open = cx
                .update(|_window, cx| crate::open_window_count(cx))
                .unwrap_or(0.) as usize;
            for _ in open..requested {
                let opened = cx
                    .update(|_window, cx| crate::open_window(cx, Startup::Home, None, None, None));
                if opened.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn spawn_debug_focus(&self, window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |pane, cx| {
            let Ok(requested) = std::env::var("TARS_FOCUS") else {
                return;
            };
            cx.background_executor().timer(Duration::from_secs(3)).await;
            for step in requested.split(',') {
                let direction = match step.trim() {
                    "left" => Direction::Left,
                    "right" => Direction::Right,
                    "up" => Direction::Up,
                    "down" => Direction::Down,
                    _ => continue,
                };
                let moved = pane.update_in(cx, |pane, window, cx| {
                    pane.move_focus(direction, window, cx)
                });
                if moved.is_err() {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
            }
        })
        .detach();
    }
}

fn node_has_tabs(node: &PaneNode) -> bool {
    match node {
        PaneNode::Leaf(leaf) => !leaf.tabs.is_empty(),
        PaneNode::Split(split) => node_has_tabs(&split.a) || node_has_tabs(&split.b),
    }
}

fn count_panes(node: &PaneNode) -> (usize, usize) {
    match node {
        PaneNode::Leaf(leaf) => (1, leaf.tabs.len()),
        PaneNode::Split(split) => {
            let (a_panes, a_tabs) = count_panes(&split.a);
            let (b_panes, b_tabs) = count_panes(&split.b);
            (a_panes + b_panes, a_tabs + b_tabs)
        }
    }
}

fn debug_session(message: &str) {
    if std::env::var("TARS_DEBUG").is_ok() {
        eprintln!("[debug] session: {message}");
    }
}

fn existing_directory(path: &Path) -> PathBuf {
    if path.is_dir() {
        path.to_path_buf()
    } else {
        home_dir().to_path_buf()
    }
}

fn node_path(steps: &[bool]) -> NodePath {
    let mut path = NodePath::root();
    for step in steps {
        path = path.child(if *step { Side::B } else { Side::A });
    }
    path
}

fn node_ref(node: &PaneNode, path: NodePath) -> Option<&PaneNode> {
    let mut node = node;
    for depth in 0..path.depth {
        let PaneNode::Split(split) = node else {
            return None;
        };
        node = match path.side_at(depth) {
            Side::A => &split.a,
            Side::B => &split.b,
        };
    }
    Some(node)
}

fn node_ref_mut(node: &mut PaneNode, path: NodePath) -> Option<&mut PaneNode> {
    let mut node = node;
    for depth in 0..path.depth {
        let PaneNode::Split(split) = node else {
            return None;
        };
        node = match path.side_at(depth) {
            Side::A => &mut split.a,
            Side::B => &mut split.b,
        };
    }
    Some(node)
}

/// Turns the leaf at `path` into a split with `new_leaf` on the second side and
/// returns the address of that new side.
fn split_node(
    node: &mut PaneNode,
    path: NodePath,
    axis: Axis,
    new_leaf: PaneNode,
) -> Option<NodePath> {
    let slot = node_ref_mut(node, path)?;
    let old = std::mem::replace(slot, PaneNode::empty());
    *slot = PaneNode::Split(Split {
        axis,
        a: Box::new(old),
        b: Box::new(new_leaf),
        fraction: 0.5,
    });
    Some(path.child(Side::B))
}

fn split_fraction_mut(node: &mut PaneNode, path: NodePath) -> Option<&mut f32> {
    match node_ref_mut(node, path)? {
        PaneNode::Split(split) => Some(&mut split.fraction),
        PaneNode::Leaf(_) => None,
    }
}

/// Divider position as a fraction of the space beside it, clamped so neither
/// side drops below `min_px` and never past a 45/55 split.
fn divider_fraction(offset: f32, available: f32, min_px: f32) -> Option<f32> {
    if available <= 0.0 {
        return None;
    }
    let min = (min_px / available).min(0.45);
    Some((offset / available).clamp(min, 1.0 - min))
}

fn build_node(
    node: &session::Node,
    command: &mut Option<String>,
    window: &mut Window,
    cx: &mut Context<Pane>,
) -> PaneNode {
    match node {
        session::Node::Leaf { tabs, active } => {
            let mut spawned = Vec::with_capacity(tabs.len());
            for directory in tabs {
                let directory = existing_directory(directory);
                let view =
                    crate::terminal::open_terminal(Some(directory), command.take(), window, cx);
                spawned.push(Tab::new(view, window, cx));
            }
            if spawned.is_empty() {
                let view = crate::terminal::open_terminal(None, command.take(), window, cx);
                spawned.push(Tab::new(view, window, cx));
            }
            PaneNode::Leaf(Leaf {
                active: (*active).min(spawned.len() - 1),
                tabs: spawned,
            })
        }
        session::Node::Split {
            axis,
            a,
            b,
            fraction,
        } => PaneNode::Split(Split {
            axis: match axis {
                session::SplitAxis::Horizontal => Axis::Horizontal,
                session::SplitAxis::Vertical => Axis::Vertical,
            },
            a: Box::new(build_node(a, command, window, cx)),
            b: Box::new(build_node(b, command, window, cx)),
            fraction: fraction.clamp(0.05, 0.95),
        }),
    }
}

fn snapshot_node(node: &PaneNode, cx: &App) -> session::Node {
    match node {
        PaneNode::Leaf(leaf) => session::Node::Leaf {
            tabs: leaf.tabs.iter().map(|tab| tab_directory(tab, cx)).collect(),
            active: leaf.active,
        },
        PaneNode::Split(split) => session::Node::Split {
            axis: match split.axis {
                Axis::Horizontal => session::SplitAxis::Horizontal,
                Axis::Vertical => session::SplitAxis::Vertical,
            },
            a: Box::new(snapshot_node(&split.a, cx)),
            b: Box::new(snapshot_node(&split.b, cx)),
            fraction: split.fraction,
        },
    }
}

fn tab_directory(tab: &Tab, cx: &App) -> PathBuf {
    tab.view
        .read(cx)
        .terminal
        .as_ref()
        .and_then(|terminal| terminal.read(cx).working_directory())
        .unwrap_or_else(|| home_dir().to_path_buf())
}

fn leaf_in_direction(
    node: &PaneNode,
    path: NodePath,
    target: NodePath,
    direction: Direction,
) -> Option<NodePath> {
    let PaneNode::Split(split) = node else {
        return None;
    };
    let side = target.side_at(path.depth);
    let (near, near_side, far, far_side) = match side {
        Side::A => (&split.a, Side::A, &split.b, Side::B),
        Side::B => (&split.b, Side::B, &split.a, Side::A),
    };

    if let Some(found) = leaf_in_direction(near, path.child(near_side), target, direction) {
        return Some(found);
    }

    if split.axis == direction.axis() && (side == Side::A) == direction.forward() {
        let prefer = if direction.forward() {
            Side::A
        } else {
            Side::B
        };
        return Some(edge_leaf(far, path.child(far_side), prefer));
    }

    None
}

fn edge_leaf(node: &PaneNode, path: NodePath, prefer: Side) -> NodePath {
    let mut node = node;
    let mut path = path;
    while let PaneNode::Split(split) = node {
        let (child, side) = match prefer {
            Side::A => (&split.a, Side::A),
            Side::B => (&split.b, Side::B),
        };
        path = path.child(side);
        node = child;
    }
    path
}

fn render_node(
    node: &PaneNode,
    path: NodePath,
    focused: NodePath,
    cx: &mut Context<Pane>,
) -> AnyElement {
    match node {
        PaneNode::Leaf(leaf) => render_leaf(leaf, path, path == focused, cx),
        PaneNode::Split(split) => {
            let axis = split.axis;
            let fraction = split.fraction.clamp(0.05, 0.95);
            let first = render_node(&split.a, path.child(Side::A), focused, cx);
            let second = render_node(&split.b, path.child(Side::B), focused, cx);

            div()
                .id(("pane-split", path.bits))
                .size_full()
                .flex()
                .when(axis == Axis::Horizontal, |this| this.flex_row())
                .when(axis == Axis::Vertical, |this| this.flex_col())
                .on_drag_move::<DividerDrag>(cx.listener(
                    move |pane, event: &DragMoveEvent<DividerDrag>, _window, cx| {
                        pane.resize(path, axis, event, cx);
                    },
                ))
                .child(render_slot(first, fraction, axis))
                .child(render_divider(path, axis, cx.theme().colors().border))
                .child(render_slot(second, 1.0 - fraction, axis))
                .into_any_element()
        }
    }
}

fn render_slot(child: AnyElement, grow: f32, axis: Axis) -> AnyElement {
    div()
        .flex()
        .flex_basis(px(0.))
        .flex_grow(grow)
        .flex_shrink_0()
        .min_w(px(0.))
        .min_h(px(0.))
        .overflow_hidden()
        .when(axis == Axis::Horizontal, |this| this.h_full())
        .when(axis == Axis::Vertical, |this| this.w_full())
        .child(child)
        .into_any_element()
}

fn render_divider(path: NodePath, axis: Axis, color: Hsla) -> AnyElement {
    let line = div()
        .bg(color)
        .when(axis == Axis::Horizontal, |this| this.w(px(1.)).h_full())
        .when(axis == Axis::Vertical, |this| this.h(px(1.)).w_full());

    div()
        .id(("pane-divider", path.bits))
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .when(axis == Axis::Horizontal, |this| {
            this.w(px(DIVIDER_SIZE)).h_full().cursor_ew_resize()
        })
        .when(axis == Axis::Vertical, |this| {
            this.h(px(DIVIDER_SIZE)).w_full().cursor_ns_resize()
        })
        .on_drag(DividerDrag { path }, |_, _, _, cx| {
            cx.new(|_| DividerPreview)
        })
        .child(line)
        .into_any_element()
}

fn render_leaf(
    leaf: &Leaf,
    path: NodePath,
    is_focused: bool,
    cx: &mut Context<Pane>,
) -> AnyElement {
    let pane = cx.entity().downgrade();
    let Some(tab) = leaf.tabs.get(leaf.active) else {
        return div().size_full().into_any_element();
    };
    let colors = cx.theme().colors();

    let mut strip = div()
        .id(("tab-strip", path.bits))
        .h(px(TITLE_BAR_HEIGHT))
        .w_full()
        .flex()
        .items_center()
        .overflow_hidden()
        .when(path.is_first(), |this| this.pl(px(TRAFFIC_LIGHT_PADDING)))
        .gap(px(1.))
        .bg(colors.title_bar_background)
        .text_sm()
        // A click on the bar itself must not leave the window without a focused
        // terminal, or the tab keys stop working.
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|pane, _: &MouseDownEvent, window, cx| pane.focus_active_tab(window, cx)),
        );

    for (index, tab) in leaf.tabs.iter().enumerate() {
        let view = tab.view.read(cx);
        let mut label = match view.title() {
            "" => "Shell".to_string(),
            title => title.to_string(),
        };
        if view.has_exited() {
            label.push_str(" [exited]");
        }
        let is_active = is_focused && index == leaf.active;

        let close = is_active.then(|| {
            div()
                .id(("close-tab", path.pack(index)))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .size(px(14.))
                .rounded_sm()
                .cursor_pointer()
                .hover(|style| style.bg(colors.element_hover))
                .on_click(cx.listener(move |pane, _: &ClickEvent, window, cx| {
                    pane.close_tab(path, index, window, cx);
                }))
                .child("x")
        });

        strip = strip.child(
            div()
                .id(("tab", path.pack(index)))
                .h_full()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(8.))
                .flex_1()
                .min_w(px(TAB_MIN_WIDTH))
                .max_w(px(TAB_MAX_WIDTH))
                .overflow_hidden()
                .bg(if is_active {
                    colors.tab_active_background
                } else {
                    colors.tab_inactive_background
                })
                .text_color(if is_active {
                    colors.text
                } else {
                    colors.text_muted
                })
                .when(!is_active, |tab| {
                    tab.cursor_pointer()
                        .hover(|style| style.bg(colors.element_hover))
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |pane, _: &MouseDownEvent, window, cx| {
                        pane.activate_tab(path, index, window, cx);
                    }),
                )
                .on_drag(
                    TabDrag {
                        path,
                        index,
                        label: label.clone(),
                    },
                    |drag, _, _, cx| cx.new(|_| TabPreview(drag.label.clone())),
                )
                .on_drop(cx.listener(move |pane, drag: &TabDrag, window, cx| {
                    pane.drop_tab(drag, path, index, window, cx)
                }))
                .child(div().flex_1().min_w(px(0.)).truncate().child(label))
                .children(close),
        );
    }

    div()
        .size_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .on_children_prepainted(move |children, _, cx| {
            if let Some(body) = children.get(1) {
                pane.update(cx, |pane, _| pane.leaf_bounds.push((path, *body)))
                    .ok();
            }
        })
        .child(strip)
        .child(
            div()
                .flex_1()
                .w_full()
                .overflow_hidden()
                .child(tab.view.clone()),
        )
        .into_any_element()
}

impl Render for Pane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_window_title(window, cx);
        self.leaf_bounds.clear();
        let focused = self.focused_path(window, cx);
        let root = render_node(&self.root, NodePath::root(), focused, cx);

        div()
            .size_full()
            .on_action(cx.listener(|pane, _: &NewTab, window, cx| pane.new_tab(window, cx)))
            .on_action(
                cx.listener(|pane, _: &CloseTab, window, cx| pane.close_focused_tab(window, cx)),
            )
            .on_action(cx.listener(|pane, _: &NextTab, window, cx| pane.next_tab(window, cx)))
            .on_action(cx.listener(|pane, _: &PreviousTab, window, cx| pane.prev_tab(window, cx)))
            .on_action(cx.listener(|pane, _: &SplitRight, window, cx| {
                pane.split(Axis::Horizontal, window, cx)
            }))
            .on_action(
                cx.listener(|pane, _: &SplitDown, window, cx| {
                    pane.split(Axis::Vertical, window, cx)
                }),
            )
            .on_action(cx.listener(|pane, _: &MoveFocusLeft, window, cx| {
                pane.move_focus(Direction::Left, window, cx)
            }))
            .on_action(cx.listener(|pane, _: &MoveFocusRight, window, cx| {
                pane.move_focus(Direction::Right, window, cx)
            }))
            .on_action(cx.listener(|pane, _: &MoveFocusUp, window, cx| {
                pane.move_focus(Direction::Up, window, cx)
            }))
            .on_action(cx.listener(|pane, _: &MoveFocusDown, window, cx| {
                pane.move_focus(Direction::Down, window, cx)
            }))
            .on_action(
                cx.listener(|pane, _: &SelectTab1, window, cx| pane.select_tab(0, window, cx)),
            )
            .on_action(
                cx.listener(|pane, _: &SelectTab2, window, cx| pane.select_tab(1, window, cx)),
            )
            .on_action(
                cx.listener(|pane, _: &SelectTab3, window, cx| pane.select_tab(2, window, cx)),
            )
            .on_action(
                cx.listener(|pane, _: &SelectTab4, window, cx| pane.select_tab(3, window, cx)),
            )
            .on_action(
                cx.listener(|pane, _: &SelectTab5, window, cx| pane.select_tab(4, window, cx)),
            )
            .on_action(
                cx.listener(|pane, _: &SelectTab6, window, cx| pane.select_tab(5, window, cx)),
            )
            .on_action(
                cx.listener(|pane, _: &SelectTab7, window, cx| pane.select_tab(6, window, cx)),
            )
            .on_action(
                cx.listener(|pane, _: &SelectTab8, window, cx| pane.select_tab(7, window, cx)),
            )
            .on_action(
                cx.listener(|pane, _: &SelectTab9, window, cx| pane.select_tab(8, window, cx)),
            )
            .child(root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds_at(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(gpui::point(px(x), px(y)), gpui::size(px(width), px(height)))
    }

    fn pane_with(leaves: Vec<(NodePath, [f32; 4])>) -> Pane {
        Pane {
            window_id: 1,
            root: PaneNode::empty(),
            focused: NodePath::root(),
            leaf_bounds: leaves
                .into_iter()
                .map(|(path, [x, y, width, height])| (path, bounds_at(x, y, width, height)))
                .collect(),
            window_title: String::new(),
            _save_task: None,
        }
    }

    fn quad_pane() -> Pane {
        pane_with(vec![
            (node_path(&[false, false]), [0., 0., 100., 100.]),
            (node_path(&[false, true]), [100., 0., 100., 100.]),
            (node_path(&[true, false]), [0., 100., 100., 100.]),
            (node_path(&[true, true]), [100., 100., 100., 100.]),
        ])
    }

    fn nearest_leaf_id(pane: &Pane, current: NodePath, direction: Direction) -> Option<usize> {
        pane.nearest_leaf(current, direction)
            .map(|path| path.pack(0))
    }

    #[test]
    fn test_node_path_walks_children_and_parents() {
        let path = NodePath::root()
            .child(Side::B)
            .child(Side::A)
            .child(Side::B);

        assert_eq!(path.depth, 3);
        assert!(path.side_at(0) == Side::B);
        assert!(path.side_at(1) == Side::A);
        assert!(path.side_at(2) == Side::B);
        assert!(path.last_side() == Side::B);
        assert!(!path.is_root());
        assert!(!path.is_first());
        assert!(path == node_path(&[true, false, true]));

        let parent = path.parent();
        assert_eq!(parent.depth, 2);
        assert!(parent == node_path(&[true, false]));
        assert!(parent.last_side() == Side::A);

        let root = node_path(&[]);
        assert!(root.is_root());
        assert!(root.is_first());
        assert!(root.child(Side::A) == node_path(&[false]));
        assert!(node_path(&[false]).is_first());
    }

    #[test]
    fn test_node_path_pack_keeps_path_and_leaf_index_apart() {
        let root = NodePath::root();
        assert_eq!(root.pack(0), 0);
        assert_eq!(root.pack(7), 7);
        assert_eq!(root.pack(300), 255);

        let path = node_path(&[true, false, true]);
        assert_eq!(path.pack(0), 0b101 << 8);
        assert_eq!(path.pack(3), 0b101 << 8 | 3);
        assert_ne!(path.pack(3), node_path(&[false, true, true]).pack(3));
    }

    #[test]
    fn test_direction_maps_to_axis_and_sign() {
        assert_eq!(Direction::Left.axis(), Axis::Horizontal);
        assert_eq!(Direction::Right.axis(), Axis::Horizontal);
        assert_eq!(Direction::Up.axis(), Axis::Vertical);
        assert_eq!(Direction::Down.axis(), Axis::Vertical);

        assert!(!Direction::Left.forward());
        assert!(Direction::Right.forward());
        assert!(!Direction::Up.forward());
        assert!(Direction::Down.forward());
    }

    #[test]
    fn test_nearest_leaf_picks_the_neighbour_in_each_direction() {
        let pane = quad_pane();
        let top_left = node_path(&[false, false]);

        assert_eq!(
            nearest_leaf_id(&pane, top_left, Direction::Right),
            Some(node_path(&[false, true]).pack(0))
        );
        assert_eq!(
            nearest_leaf_id(&pane, top_left, Direction::Down),
            Some(node_path(&[true, false]).pack(0))
        );
        assert_eq!(nearest_leaf_id(&pane, top_left, Direction::Left), None);
        assert_eq!(nearest_leaf_id(&pane, top_left, Direction::Up), None);
    }

    #[test]
    fn test_nearest_leaf_smallest_gap_wins_before_the_closest_centre() {
        let pane = pane_with(vec![
            (node_path(&[false]), [0., 0., 100., 100.]),
            (node_path(&[true]), [300., 0., 100., 100.]),
            (node_path(&[false, true]), [120., 40., 100., 100.]),
        ]);

        assert_eq!(
            nearest_leaf_id(&pane, node_path(&[false]), Direction::Right),
            Some(node_path(&[false, true]).pack(0))
        );
    }

    #[test]
    fn test_nearest_leaf_tolerates_divider_rounding_but_not_overlap() {
        let touching = pane_with(vec![
            (node_path(&[false]), [0., 0., 100., 100.]),
            (node_path(&[true]), [99.5, 0., 100., 100.]),
        ]);
        assert_eq!(
            nearest_leaf_id(&touching, node_path(&[false]), Direction::Right),
            Some(node_path(&[true]).pack(0))
        );

        let overlapping = pane_with(vec![
            (node_path(&[false]), [0., 0., 100., 100.]),
            (node_path(&[true]), [90., 0., 100., 100.]),
        ]);
        assert_eq!(
            nearest_leaf_id(&overlapping, node_path(&[false]), Direction::Right),
            None
        );
    }

    #[test]
    fn test_nearest_leaf_returns_none_for_an_unknown_leaf() {
        let pane = quad_pane();

        assert_eq!(
            nearest_leaf_id(&pane, node_path(&[false, false, true]), Direction::Right),
            None
        );
    }

    fn split_of(axis: Axis, a: PaneNode, b: PaneNode, fraction: f32) -> PaneNode {
        PaneNode::Split(Split {
            axis,
            a: Box::new(a),
            b: Box::new(b),
            fraction,
        })
    }

    #[test]
    fn test_split_node_wraps_the_leaf_and_points_at_the_new_side() {
        let mut tree = PaneNode::empty();

        let path = split_node(
            &mut tree,
            NodePath::root(),
            Axis::Horizontal,
            PaneNode::empty(),
        )
        .expect("splitting a leaf should succeed");

        assert_eq!(path, node_path(&[true]));
        let PaneNode::Split(split) = &tree else {
            panic!("root should be a split")
        };
        assert_eq!(split.axis, Axis::Horizontal);
        assert_eq!(split.fraction, 0.5);
        assert!(matches!(split.a.as_ref(), PaneNode::Leaf(_)));
        assert!(matches!(split.b.as_ref(), PaneNode::Leaf(_)));
    }

    #[test]
    fn test_split_node_keeps_the_axis_it_was_given() {
        let mut tree = PaneNode::empty();

        split_node(
            &mut tree,
            NodePath::root(),
            Axis::Vertical,
            PaneNode::empty(),
        );

        let PaneNode::Split(split) = &tree else {
            panic!("root should be a split")
        };
        assert_eq!(split.axis, Axis::Vertical);
    }

    #[test]
    fn test_split_node_works_inside_a_nested_split() {
        let mut tree = split_of(Axis::Horizontal, PaneNode::empty(), PaneNode::empty(), 0.5);

        let path = split_node(
            &mut tree,
            node_path(&[false]),
            Axis::Vertical,
            PaneNode::empty(),
        )
        .expect("splitting the first leaf should succeed");

        assert_eq!(path, node_path(&[false, true]));
        let PaneNode::Split(outer) = &tree else {
            panic!("root should still be a split")
        };
        assert_eq!(outer.fraction, 0.5);
        assert!(matches!(outer.b.as_ref(), PaneNode::Leaf(_)));

        let Some(PaneNode::Split(inner)) = node_ref(&tree, node_path(&[false])) else {
            panic!("first child should now be a split")
        };
        assert_eq!(inner.axis, Axis::Vertical);
        assert_eq!(inner.fraction, 0.5);
    }

    #[test]
    fn test_split_node_refuses_a_path_through_a_leaf() {
        let mut tree = PaneNode::empty();

        assert_eq!(
            split_node(
                &mut tree,
                node_path(&[false]),
                Axis::Horizontal,
                PaneNode::empty()
            ),
            None
        );
        assert!(matches!(tree, PaneNode::Leaf(_)));
    }

    #[test]
    fn test_split_node_refuses_a_path_that_does_not_exist() {
        let mut tree = split_of(Axis::Horizontal, PaneNode::empty(), PaneNode::empty(), 0.5);

        assert_eq!(
            split_node(
                &mut tree,
                node_path(&[true, true]),
                Axis::Horizontal,
                PaneNode::empty()
            ),
            None
        );
    }

    #[test]
    fn test_split_fraction_mut_resizes_the_first_and_second_child() {
        let mut tree = split_of(
            Axis::Horizontal,
            PaneNode::empty(),
            split_of(Axis::Vertical, PaneNode::empty(), PaneNode::empty(), 0.5),
            0.5,
        );

        *split_fraction_mut(&mut tree, NodePath::root()).unwrap() = 0.3;
        *split_fraction_mut(&mut tree, node_path(&[true])).unwrap() = 0.7;

        let PaneNode::Split(outer) = &tree else {
            panic!("root should be a split")
        };
        assert_eq!(outer.fraction, 0.3);
        let PaneNode::Split(inner) = outer.b.as_ref() else {
            panic!("second child should be a split")
        };
        assert_eq!(inner.fraction, 0.7);
    }

    #[test]
    fn test_split_fraction_mut_rejects_a_leaf_and_a_missing_path() {
        let mut leaf = PaneNode::empty();
        assert!(split_fraction_mut(&mut leaf, NodePath::root()).is_none());

        let mut tree = split_of(Axis::Horizontal, PaneNode::empty(), PaneNode::empty(), 0.5);
        assert!(split_fraction_mut(&mut tree, node_path(&[false])).is_none());
        assert!(split_fraction_mut(&mut tree, node_path(&[true, true])).is_none());
    }

    #[test]
    fn test_divider_fraction_clamps_both_ends() {
        let fraction = divider_fraction(500.0, 1000.0, MIN_PANE_WIDTH).unwrap();
        assert!((fraction - 0.5).abs() < 1e-6);

        let low = divider_fraction(-500.0, 1000.0, MIN_PANE_WIDTH).unwrap();
        assert!((low - 0.14).abs() < 1e-6);

        let high = divider_fraction(5000.0, 1000.0, MIN_PANE_WIDTH).unwrap();
        assert!((high - 0.86).abs() < 1e-6);
    }

    #[test]
    fn test_divider_fraction_caps_the_minimum_at_45_percent() {
        let low = divider_fraction(-100.0, 200.0, MIN_PANE_WIDTH).unwrap();
        assert!((low - 0.45).abs() < 1e-6);

        let high = divider_fraction(300.0, 200.0, MIN_PANE_HEIGHT).unwrap();
        assert!((high - 0.55).abs() < 1e-6);
    }

    #[test]
    fn test_divider_fraction_rejects_an_empty_span() {
        assert_eq!(divider_fraction(10.0, 0.0, MIN_PANE_WIDTH), None);
        assert_eq!(divider_fraction(10.0, -6.0, MIN_PANE_WIDTH), None);
    }
}
