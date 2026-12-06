// SPDX-License-Identifier: GPL-3.0-or-later
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

// Old samples are dropped past this point so a long --stats run cannot grow forever.
const MAX_SAMPLES: usize = 65536;
const KEY_P95_BUDGET_MS: f64 = 8.0;
const KEY_MAX_BUDGET_MS: f64 = 16.0;

struct Stats {
    marks: Vec<(&'static str, Duration)>,
    frames: usize,
    frames_over_33ms: usize,
    frame_total: Duration,
    frame_worst: Duration,
    frame_times: Vec<Duration>,
    pending_key: Option<Instant>,
    key_to_wakeup: Vec<Duration>,
    pending_key_frame: Option<Instant>,
    key_to_frame: Vec<Duration>,
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static START: OnceLock<Instant> = OnceLock::new();
static STATS: OnceLock<std::sync::Mutex<Stats>> = OnceLock::new();

fn stats() -> &'static std::sync::Mutex<Stats> {
    STATS.get_or_init(|| {
        std::sync::Mutex::new(Stats {
            marks: Vec::new(),
            frames: 0,
            frames_over_33ms: 0,
            frame_total: Duration::ZERO,
            frame_worst: Duration::ZERO,
            frame_times: Vec::new(),
            pending_key: None,
            key_to_wakeup: Vec::new(),
            pending_key_frame: None,
            key_to_frame: Vec::new(),
        })
    })
}

fn push_sample(samples: &mut Vec<Duration>, sample: Duration) {
    if samples.len() < MAX_SAMPLES {
        samples.push(sample);
    }
}

fn percentile(sorted: &[Duration], fraction: f64) -> Duration {
    if sorted.is_empty() {
        return Duration::ZERO;
    }
    let index = ((sorted.len() - 1) as f64 * fraction).round() as usize;
    sorted[index]
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

pub fn init(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
    START.get_or_init(Instant::now);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn since_start() -> Option<Duration> {
    Some(START.get()?.elapsed())
}

pub fn mark(label: &'static str) {
    if !enabled() {
        return;
    }
    if let Some(elapsed) = since_start() {
        mark_at(label, elapsed);
    }
}

pub fn mark_at(label: &'static str, elapsed: Duration) {
    if !enabled() {
        return;
    }
    {
        let mut stats = stats().lock().unwrap();
        if stats.marks.iter().any(|(name, _)| *name == label) {
            return;
        }
        stats.marks.push((label, elapsed));
    }
    eprintln!("[stats] {label}: {:.1} ms", ms(elapsed));
}

pub fn frame_start() -> Option<Instant> {
    if !enabled() {
        return None;
    }
    let now = Instant::now();
    FRAME_START.with(|cell| cell.set(Some(now)));
    Some(now)
}

pub fn frame_end(start: Instant) {
    if !enabled() {
        return;
    }
    let elapsed = start.elapsed();
    let mut stats = stats().lock().unwrap();
    stats.frames += 1;
    stats.frame_total += elapsed;
    stats.frame_worst = stats.frame_worst.max(elapsed);
    if elapsed > Duration::from_millis(33) {
        stats.frames_over_33ms += 1;
    }
    push_sample(&mut stats.frame_times, elapsed);
    if let Some(sent) = stats.pending_key_frame.take() {
        push_sample(&mut stats.key_to_frame, sent.elapsed());
    }
}

/// Records the moment a keystroke is handed to the terminal.
pub fn key_sent() {
    if !enabled() {
        return;
    }
    let now = Instant::now();
    let mut stats = stats().lock().unwrap();
    // A key that lands before the previous one was drawn replaces it only in
    // the wakeup sample; the frame sample waits so every drawn key counts.
    stats.pending_key = Some(now);
    if stats.pending_key_frame.is_none() {
        stats.pending_key_frame = Some(now);
    }
}

/// Time from the last keystroke to the terminal's next Wakeup, before any paint.
pub fn key_wakeup() {
    if !enabled() {
        return;
    }
    let mut stats = stats().lock().unwrap();
    if let Some(sent) = stats.pending_key.take() {
        push_sample(&mut stats.key_to_wakeup, sent.elapsed());
    }
}

thread_local! {
    static FRAME_START: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

/// Last child of the root view. Its paint runs after every sibling has painted,
/// so the time from `frame_start` to here is the CPU cost of the whole frame.
pub struct FrameEnd;

impl gpui::Element for FrameEnd {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> (gpui::LayoutId, Self::RequestLayoutState) {
        let style = gpui::Style {
            position: gpui::Position::Absolute,
            size: gpui::size(gpui::relative(0.).into(), gpui::relative(0.).into()),
            ..Default::default()
        };
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        _bounds: gpui::Bounds<gpui::Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _window: &mut gpui::Window,
        _cx: &mut gpui::App,
    ) -> Self::PrepaintState {
    }

    fn paint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        _bounds: gpui::Bounds<gpui::Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        _window: &mut gpui::Window,
        _cx: &mut gpui::App,
    ) {
        if let Some(start) = FRAME_START.with(|cell| cell.take()) {
            frame_end(start);
        }
    }
}

pub fn report() {
    if !enabled() {
        return;
    }
    let mut stats = stats().lock().unwrap();
    if stats.frames == 0 {
        return;
    }

    let avg = ms(stats.frame_total) / stats.frames as f64;
    stats.frame_times.sort_unstable();
    eprintln!(
        "[stats] frames: {} avg {:.2} ms p95 {:.2} ms max {:.2} ms, over 33 ms: {}",
        stats.frames,
        avg,
        ms(percentile(&stats.frame_times, 0.95)),
        ms(stats.frame_worst),
        stats.frames_over_33ms,
    );

    if !stats.key_to_wakeup.is_empty() {
        stats.key_to_wakeup.sort_unstable();
        eprintln!(
            "[stats] key to wakeup (pty round trip, before paint): {} samples p50 {:.2} ms p95 {:.2} ms max {:.2} ms",
            stats.key_to_wakeup.len(),
            ms(percentile(&stats.key_to_wakeup, 0.5)),
            ms(percentile(&stats.key_to_wakeup, 0.95)),
            ms(percentile(&stats.key_to_wakeup, 1.0)),
        );
    }

    if !stats.key_to_frame.is_empty() {
        stats.key_to_frame.sort_unstable();
        eprintln!(
            "[stats] key to frame (keystroke to end of the CPU frame that drew it, before GPU present): {} samples p50 {:.2} ms p95 {:.2} ms max {:.2} ms, budget p95 {} ms max {} ms",
            stats.key_to_frame.len(),
            ms(percentile(&stats.key_to_frame, 0.5)),
            ms(percentile(&stats.key_to_frame, 0.95)),
            ms(percentile(&stats.key_to_frame, 1.0)),
            KEY_P95_BUDGET_MS,
            KEY_MAX_BUDGET_MS,
        );
    }
}
