//! A timed walk through the download list, for measuring how it keeps up with a long list
//! (#2726): off-screen test copies started with `MDM_TEST_LIST_BENCH=1` only; anything else
//! never gets past [`on`]. Once the list first has rows, the copy logs (`list bench:` lines in
//! its log) the wall-clock time it was drawn, then times its own frames (each frame's logic and
//! UI, the window thread's work) while it does what a user does with a long list, one step a
//! frame: sits still, scrolls from the top to the bottom a page at a time, sorts by each column,
//! types a filter into File Name's filter, and, once 20 downloads run, sits still again. Nothing
//! is clicked or typed on the screen: the steps change the list's own state.

use std::cell::RefCell;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::list::{COLS, Filter, ListState, sortable};

/// How many frames each still part and each column's sort is timed over.
const STILL: usize = 60;
const PER_SORT: usize = 4;
/// What is typed into File Name's filter, a letter a frame.
const TYPED: &str = "report";
/// How many running downloads the last part waits for.
const RUNNING: usize = 20;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    /// No rows drawn yet.
    Waiting,
    Still,
    Scroll,
    /// Sorted by this column (data slot), ascending.
    Sort(usize),
    Filter,
    /// Waiting for [`RUNNING`] downloads to run.
    WaitRunning,
    Running,
    Done,
}

struct Bench {
    part: Part,
    /// Frames into the part.
    step: usize,
    begun: Option<Instant>,
    /// The part's frames, in ms.
    times: Vec<f64>,
    /// The whole scroll's time, from its first frame.
    since: Option<Instant>,
    /// The frame under way was drawn as the part before had the list: not counted.
    discard: bool,
}

thread_local! {
    static BENCH: RefCell<Option<Bench>> = const { RefCell::new(None) };
}

/// Is the walk on (an off-screen copy with `MDM_TEST_LIST_BENCH=1`)?
fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        crate::offscreen() && std::env::var_os("MDM_TEST_LIST_BENCH").is_some_and(|v| v == "1")
    })
}

/// A frame starts (top of `App::logic`).
pub fn frame_begin() {
    if !on() {
        return;
    }
    BENCH.with(|b| {
        let mut b = b.borrow_mut();
        let b = b.get_or_insert_with(|| Bench {
            part: Part::Waiting,
            step: 0,
            begun: None,
            times: Vec::new(),
            since: None,
            discard: false,
        });
        b.begun = Some(Instant::now());
    });
}

/// The frame's UI is drawn (end of `App::ui`): its time counts for the part it was in.
pub fn frame_end() {
    if !on() {
        return;
    }
    BENCH.with(|b| {
        if let Some(b) = b.borrow_mut().as_mut()
            && let Some(t) = b.begun.take()
            && !std::mem::take(&mut b.discard)
            && !matches!(b.part, Part::Waiting | Part::WaitRunning | Part::Done)
        {
            b.times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
    });
}

fn summary(times: &[f64]) -> String {
    if times.is_empty() {
        return "no frames".into();
    }
    let mut sorted = times.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    let p95 = sorted[((sorted.len() - 1) as f64 * 0.95).round() as usize];
    format!(
        "{} frames, mean {mean:.2} ms, p95 {p95:.2} ms, slowest {:.2} ms",
        times.len(),
        sorted[sorted.len() - 1]
    )
}

/// After the list is drawn: `rows` it has, `visible` on screen, `running` downloads. Logs the
/// part that ended and sets the list up for the next frame's step.
pub fn step(
    list: &mut ListState,
    rows: usize,
    visible: std::ops::Range<usize>,
    running: usize,
    ctx: &egui::Context,
) {
    if !on() {
        return;
    }
    BENCH.with(|b| {
        let mut b = b.borrow_mut();
        let Some(b) = b.as_mut() else { return };
        if b.part == Part::Done {
            return;
        }
        ctx.request_repaint();
        b.step += 1;
        let next = |b: &mut Bench, part: Part| {
            b.part = part;
            b.step = 0;
            b.times.clear();
            b.discard = true;
        };
        // Frames drawn in the part so far (this one isn't over).
        let done = b.times.len();
        match b.part {
            Part::Waiting => {
                if rows == 0 {
                    return;
                }
                let unix_ms = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis());
                tracing::info!("list bench: drawn, {rows} rows, at unix ms {unix_ms}");
                list.scroll = 0.0;
                list.sort = None;
                next(b, Part::Still);
            }
            Part::Still if done >= STILL => {
                tracing::info!("list bench: still: {}", summary(&b.times));
                list.scroll = 0.0;
                b.since = Some(Instant::now());
                next(b, Part::Scroll);
            }
            Part::Scroll => {
                if visible.end >= rows {
                    let whole = b.since.take().map_or(0, |s| s.elapsed().as_millis());
                    tracing::info!(
                        "list bench: scroll to the bottom: {whole} ms in all, {}",
                        summary(&b.times)
                    );
                    list.scroll = 0.0;
                    list.sort = Some((0, true));
                    next(b, Part::Sort(0));
                } else {
                    // A page down, as Page Down or a click in the scroll bar's track does.
                    let page = visible.len().max(1) as f32;
                    list.scroll += page * crate::list::row_h();
                }
            }
            Part::Sort(col) if done >= PER_SORT => {
                tracing::info!(
                    "list bench: sort by column {col}: first {:.2} ms, {}",
                    b.times.first().copied().unwrap_or(0.0),
                    summary(&b.times)
                );
                if col + 1 < COLS && sortable(col + 1) {
                    list.sort = Some((col + 1, true));
                    next(b, Part::Sort(col + 1));
                } else {
                    list.sort = None;
                    next(b, Part::Filter);
                }
            }
            Part::Filter => {
                let typed = b.step.min(TYPED.len());
                list.filters[0] = Some(Filter::Text(TYPED[..typed].to_owned()));
                if done >= TYPED.len() + STILL / 4 {
                    tracing::info!(
                        "list bench: filter typed, then still ({rows} rows match): {}",
                        summary(&b.times)
                    );
                    list.filters[0] = None;
                    tracing::info!("list bench: waiting for {RUNNING} running");
                    next(b, Part::WaitRunning);
                }
            }
            Part::WaitRunning if running >= RUNNING => next(b, Part::Running),
            Part::Running if done >= STILL * 3 => {
                tracing::info!("list bench: {running} running: {}", summary(&b.times));
                tracing::info!("list bench: done");
                next(b, Part::Done);
            }
            _ => {}
        }
    });
}
