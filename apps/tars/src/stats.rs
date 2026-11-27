use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

struct Stats {
    marks: Vec<(&'static str, Duration)>,
    frames: usize,
    frame_total: Duration,
    frame_worst: Duration,
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static START: OnceLock<Instant> = OnceLock::new();
static STATS: OnceLock<std::sync::Mutex<Stats>> = OnceLock::new();

fn stats() -> &'static std::sync::Mutex<Stats> {
    STATS.get_or_init(|| {
        std::sync::Mutex::new(Stats {
            marks: Vec::new(),
            frames: 0,
            frame_total: Duration::ZERO,
            frame_worst: Duration::ZERO,
        })
    })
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
    eprintln!("[stats] {label}: {:.1} ms", elapsed.as_secs_f64() * 1000.0);
}

pub fn frame_start() -> Option<Instant> {
    enabled().then(Instant::now)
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
}

pub fn report() {
    if !enabled() {
        return;
    }
    let stats = stats().lock().unwrap();
    if stats.frames == 0 {
        return;
    }
    let avg = stats.frame_total.as_secs_f64() * 1000.0 / stats.frames as f64;
    eprintln!(
        "[stats] frames: {} avg {:.2} ms worst {:.2} ms",
        stats.frames,
        avg,
        stats.frame_worst.as_secs_f64() * 1000.0
    );
}
