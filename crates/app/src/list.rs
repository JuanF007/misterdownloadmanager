//! The download list, painted to IDM 6.42's pixels (notes/ui-spec/main-window.md "List view"),
//! with IDM's header behaviour: drag a header to reorder columns, drag a border to resize, click
//! to sort, right-click to choose columns.

use egui::{Color32, Pos2, Rect, Sense, Ui, pos2};

use crate::chrome::{IconKey, ShellIcons};
use crate::columns;
use crate::scrollbar;
use crate::selection::Pick;
use crate::theme::themed;
// The list is laid out in English pixels; `fill` makes each one where it is on screen (the
// first column at the right in a right-to-left interface).
use crate::winui::{self, fill_l as fill, text_font};

/// The column headers' height (the theme's size; 24 in the classic look).
pub fn header_h() -> f32 {
    crate::theme::metrics().list_header
}
/// A row's height (the theme's size; 17 in the classic look).
pub fn row_h() -> f32 {
    crate::theme::metrics().list_row
}

// The active theme's colours (crate::palette, #45).
themed! {
    /// The list's border (it was #828790 in dark too): the lists' and tables' one edge.
    FRAME => list_frame;
    /// Inner ring and row background.
    BG => list;
    HEADER_BG => header;
    HEADER_SEP => header_sep;
    /// Sort indicator (an addition: IDM's header shows none).
    SORTED_BG => sorted;
    SORT_ARROW => sort_arrow;
    /// Light: the one grid colour, 1 px lines (light-main.md).
    GRID_H => list_grid;
    GRID_V_RIGHT => list_grid;
    /// Selected row (list focused): Windows' accent, as every list's (one blue across MDM), with
    /// white text and a dotted focus outline in its inverse, #ff9933.
    SELECTED => selection;
    TEXT => text;
    /// Dimmed text for completed downloads whose file is missing from disk (#2574).
    MUTED => muted;
    /// A filtered column's funnel.
    FILTER_ON => accent;
}

/// Columns, by their fixed data slot in [`Row::cells`]: IDM's eight, then the user's additions:
/// "Added" (2026-10-30: when the download was added; sorts in order of addition), "Source"
/// (D-014: a Web or Torrent chip, first by default), and a torrent's "Peers" and "Share ratio"
/// (#357: how many peers it has connected and what it has given back). "Upload speed" (#357: what
/// it sends), "Save To" (#1827: the folder it's saved in), "Download duration" (#2116: active
/// downloading time) and "Average speed" (#2433: what came in over that time) are the last slots:
/// a saved layout is indexed by slot, so a new column must not take a slot an older build already
/// meant something else by.
pub const COLS: usize = 17;
pub const TITLES: [&str; COLS] = [
    "File Name",
    // i18n: column title: one letter for Queue (the column is narrow)
    "Q",
    // i18n: noun: the file's size
    "Size",
    // i18n: noun: the download's state or progress
    "Status",
    "Time left",
    "Transfer rate",
    "Last Try Date",
    // i18n: noun: the download's description
    "Description",
    // i18n: past participle: when the download was added
    "Added",
    // i18n: noun: where the download comes from (Web or Torrent)
    "Source",
    // i18n: column title: how many peers a torrent is connected to now (seeders and leechers)
    "Peers",
    // i18n: column title: what a torrent has sent to peers against what it took
    "Share ratio",
    // i18n: column title: what a torrent sends to peers, bytes per second
    "Upload speed",
    // i18n: column title: the folder the download is saved in
    "Save To",
    // i18n: column title: how long the download was active from start to finish
    "Download duration",
    // i18n: column title: the download's average speed over the time it was active (what came in, divided by its Download duration)
    "Average speed",
    // i18n: column title: the short form of the word Number (never the negative No): it counts the rows shown, 1, 2, 3...; use your language's usual short form (German: Nr., Russian: №)
    "No.",
];
/// The "Status" column's data slot.
pub const STATUS: usize = 3;
/// The "Transfer rate" column's data slot.
pub const RATE: usize = 5;
/// Status's default width before #736 (IDM's), as saved lists have it.
const OLD_STATUS_WIDTH: f32 = 65.0;
/// A cell's text starts 6 px in and ends 3 px before the column's separator, its last pixel.
pub const CELL_PAD: f32 = 6.0 + 3.0 + 1.0;
/// The Status cell's text starts after its status icon (#2008): 16 px more than a cell's.
pub const STATUS_ICON: f32 = 16.0;

/// The Status column's default width (#736) in the interface language `code`, whose 100 % is
/// written `full`: [`DEFAULT_WIDTHS`]'s, or wider where `measure` (the list's font) needs it
/// for the widest of what the cell says while a file is checked or a video joined, after its
/// status icon.
pub fn status_width(code: &str, full: &str, measure: impl Fn(&str) -> f32) -> f32 {
    let need = finishing_texts(code, full)
        .iter()
        .map(|s| measure(s))
        .fold(0.0, f32::max);
    DEFAULT_WIDTHS[STATUS].max((need + CELL_PAD + STATUS_ICON).ceil())
}

/// What the Status cell says at its widest while a file is checked or a video joined, in
/// language `code` (`crate::model::checking` and `merging`): the word with 100 % (as `full`, and
/// as English writes it) and with "..." before MDM knows how far; and "Damaged", an archive its
/// test found damaged (#1661).
pub fn finishing_texts(code: &str, full: &str) -> Vec<String> {
    let Some(lang) = crate::i18n::i18n().from_code(code) else {
        return Vec::new();
    };
    let i18n = crate::i18n::i18n_with(lang);
    let mut texts = vec![i18n.t(lang, "Damaged").to_owned()];
    for template in ["Checking {percent}", "Merging {percent}"] {
        for percent in [full, "100%", "..."] {
            texts.push(crate::i18n::fmt(
                i18n.t(lang, template),
                &[("percent", percent)],
            ));
        }
    }
    texts
}
/// The "Added" column's data slot.
pub const ADDED: usize = 8;
/// The "Source" column's data slot: its cell is "Web" or "Torrent", painted as a chip.
pub const SOURCE: usize = 9;
/// The "Peers" column's data slot (a torrent's connected peers; blank for anything else).
pub const PEERS: usize = 10;
/// The "Share ratio" column's data slot (a torrent's sent over taken; blank otherwise).
pub const RATIO: usize = 11;
/// The "Upload speed" column's data slot (what a torrent sends; blank for anything else). The
/// last slot, so a layout saved before it existed still means what it meant.
pub const UPLOAD: usize = 12;
/// The "Save To" column's data slot: the folder the download is saved in. Shown by default after
/// Description.
pub const SAVE_TO: usize = 13;
/// The "Download duration" column's data slot (#2116): active time spent downloading (`MM:SS` or
/// `HH:MM:SS`). Hidden by default after Time left.
pub const DURATION: usize = 14;
/// The "Average speed" column's data slot (#2433): what came in over the download's active time
/// (Download duration). Last slot, hidden by default after Download duration.
pub const AVG_SPEED: usize = 15;
/// The "No." column's data slot: the row's place in the list as it is shown now, from 1. It
/// belongs to the place, not to the download, so it can't be sorted or filtered by. Hidden by
/// default, before every other column.
pub const NUMBER: usize = 16;

/// IDM's default column widths (and ours for Added, room for a 12-hour clock's
/// `Oct 28 9:05:01 AM 2026`, Source, Peers, Share ratio and Upload speed). Status is wider than
/// IDM's 65 px (#736): one word and a percentage while a file is checked or a video joined
/// ("Checking 45%", German's "Zusammenführen 100 %") after its status icon (#2008). 148 px is
/// the least it has (132 before the icon): while nobody
/// resized it, it grows to what the list's font needs in the interface language
/// ([`status_width`]). Linux draws with fontconfig's interface font, often DejaVu Sans, wider
/// than Windows' Segoe UI. Average speed has room for its title in DejaVu Sans (100 px cut it
/// to "Average spe…" on Linux).
pub const DEFAULT_WIDTHS: [f32; COLS] = [
    150.0, 20.0, 75.0, 148.0, 75.0, 95.0, 65.0, 200.0, 145.0, 62.0, 64.0, 92.0, 100.0, 220.0,
    150.0, 125.0, 52.0,
];
/// Default display order: No. and Source first, then IDM's (Download duration and Average speed after
/// Time left), a
/// torrent's three columns after its rate, and Added after Last Try Date.
const DEFAULT_ORDER: [usize; COLS] = [
    NUMBER, SOURCE, 0, 1, 2, 3, 4, DURATION, AVG_SPEED, 5, UPLOAD, PEERS, RATIO, 6, ADDED, 7,
    SAVE_TO,
];
/// Default visibility by data slot: every column shown except Download duration (#2116),
/// Average speed (#2433) and No.
const DEFAULT_VISIBLE: [bool; COLS] = [
    true, true, true, true, true, true, true, true, true, true, true, true, true, true, false,
    false, false,
];

use crate::columns::MIN_WIDTH;
/// Pointer travel before a header press becomes a column drag, and a press on a row a drag of its
/// files out of the list.
const DRAG_START: f32 = 5.0;

/// Can the list be sorted and filtered by this column? Not by No. (#3577): it counts whatever
/// rows are shown, in whatever order.
pub fn sortable(col: usize) -> bool {
    col != NUMBER
}

/// No.'s text in the list's row `idx` (from 0).
fn number_text(idx: usize) -> String {
    crate::i18n::integer(idx as u64 + 1)
}

/// A column filter (beyond IDM, user 2026-10-29): a few fixed values to keep, or text the cell
/// must contain (case-insensitive).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Filter {
    Values(Vec<&'static str>),
    Text(String),
}

/// The values a column filters by, for columns that have a few (None: a text search).
pub fn filter_values(col: usize) -> Option<&'static [&'static str]> {
    match col {
        // i18n: where a download comes from: Web (web or FTP server) or Torrent (BitTorrent)
        SOURCE => Some(&["Web", "Torrent"]),
        1 => Some(&["In a queue", "Not in a queue"]),
        // i18n: a download's status (state it is in, not a command)
        3 => Some(&["Downloading", "Stopped", "Waiting", "Complete", "Error"]),
        _ => None,
    }
}

/// Does the row pass every column filter? A hidden column's filter is kept but doesn't filter
/// (nothing on screen would say why rows are missing).
#[cfg(test)]
pub fn matches(st: &ListState, row: &Row) -> bool {
    matches_by(st, row.queue.is_some(), row.status_group, |c| {
        std::borrow::Cow::Borrowed(&row.cells[c])
    })
}

/// Does a row not made yet pass every column filter (#2726)? `queued` and `status_group` as its
/// [`Row`] would have them, and `cell` its text in a data slot, asked only for the columns
/// filtered. A hidden column's filter is kept but doesn't filter.
pub fn matches_by<'a>(
    st: &ListState,
    queued: bool,
    status_group: &str,
    cell: impl Fn(usize) -> std::borrow::Cow<'a, str>,
) -> bool {
    st.filters.iter().enumerate().all(|(c, f)| match f {
        _ if !st.visible[c] => true,
        None => true,
        // The value a row has for a value-list column.
        Some(Filter::Values(keep)) => match c {
            1 => keep.contains(&if queued {
                "In a queue"
            } else {
                "Not in a queue"
            }),
            3 => keep.contains(&status_group),
            c => keep.contains(&cell(c).as_ref()),
        },
        Some(Filter::Text(t)) => cell(c).to_lowercase().contains(&t.to_lowercase()),
    })
}

/// Does any column filter apply (one on a column shown)?
pub fn filtering(st: &ListState) -> bool {
    st.filters
        .iter()
        .enumerate()
        .any(|(c, f)| f.is_some() && st.visible[c])
}

/// A press on a header, and the move it becomes (a border's drag is [`columns::Resize`]).
#[derive(Clone, Copy)]
enum HeaderDrag {
    /// A press on column `col` at `x0`; becomes a move once it travels.
    Press {
        col: usize,
        x0: f32,
    },
    Move {
        col: usize,
        grab: f32,
    },
}

pub struct ListState {
    /// Display order: data slots, left to right.
    pub order: Vec<usize>,
    pub widths: [f32; COLS],
    pub visible: [bool; COLS],
    /// Sorted column (data slot) and ascending?
    pub sort: Option<(usize, bool)>,
    /// Vertical scroll in px (shown snapped to whole rows, as a Win32 list view scrolls).
    pub scroll: f32,
    /// Horizontal scroll in px.
    pub hscroll: f32,
    drag: Option<HeaderDrag>,
    /// A column border being dragged (the shared header borders, columns.rs).
    resize: Option<columns::Resize>,
    /// The list has the keys: the selection in its colour (grey while it hasn't).
    focused: bool,
    /// Bring this row into view on the next frame (Find).
    pub scroll_to: Option<usize>,
    /// Column filters, by data slot (kept for the session).
    pub filters: Vec<Option<Filter>>,
    /// The open filter box: column and its top-left.
    filter_open: Option<(usize, Pos2)>,
    /// The sideways scroll when it opened (it closes when the list moves).
    filter_hscroll: f32,
    /// A selection box being dragged: where it started (x in content, y in rows' space) and
    /// whether Ctrl adds it to the selection.
    marquee: Option<(Pos2, bool)>,
    /// A press on this row, held: where it went down (English). A drag of the rows' files once
    /// the pointer is [`DRAG_START`] away from there (egui calls a long press a drag too).
    row_press: Option<(usize, Pos2)>,
    /// Type-ahead: the letters typed so far and when the last one came (seconds).
    typed: String,
    /// A menu is open: its keys (and letters) are its own, not the list's.
    pub menu_open: bool,
    typed_at: f64,
    /// Status keeps its default width, fitted to the list's font and the interface language on
    /// every frame ([`status_width`]), until someone resizes it.
    status_fits: bool,
}

impl Default for ListState {
    fn default() -> Self {
        ListState {
            order: DEFAULT_ORDER.to_vec(),
            widths: DEFAULT_WIDTHS,
            visible: DEFAULT_VISIBLE,
            sort: None,
            scroll: 0.0,
            hscroll: 0.0,
            drag: None,
            resize: None,
            // The list has the keys from the start (as Explorer's does), not after a click.
            focused: true,
            scroll_to: None,
            filters: vec![None; COLS],
            filter_open: None,
            filter_hscroll: 0.0,
            marquee: None,
            row_press: None,
            typed: String::new(),
            menu_open: false,
            typed_at: 0.0,
            status_fits: true,
        }
    }
}

/// The part of the column state that is saved with the download list.
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Layout {
    pub order: Vec<usize>,
    /// Lists (not fixed arrays), so layouts saved before a column was added still load.
    pub widths: Vec<f32>,
    pub visible: Vec<bool>,
    pub sort: Option<(usize, bool)>,
    /// Status keeps its default width (fitted to the font and language where it runs); `None`
    /// in a layout saved before #736, where a Status at IDM's 65 px means it was never resized.
    #[serde(default)]
    pub status_fits: Option<bool>,
    /// No.'s place, width and visibility, kept beside the lists above, which leave it out:
    /// MDM 0.6.1 drops a layout that names a column it doesn't know, and the user's columns
    /// would go back to their first order there. `None` in a layout saved before it existed.
    #[serde(default)]
    pub number: Option<NumberColumn>,
}

/// No. in a saved [`Layout`].
#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NumberColumn {
    /// Its place among all the columns, hidden ones too.
    pub at: usize,
    pub width: f32,
    pub visible: bool,
}

impl ListState {
    /// Does the list have the keys? (A click elsewhere, or Tab to the Categories tree,
    /// takes them.)
    pub fn has_keys(&self) -> bool {
        self.focused
    }

    /// Give the list the keys, or take them (the tree has them).
    pub fn set_keys(&mut self, on: bool) {
        self.focused = on;
    }

    /// Columns as they first were: default order, widths and visibility.
    pub fn reset_columns(&mut self) {
        let fresh = ListState::default();
        self.order = fresh.order;
        self.widths = fresh.widths;
        self.visible = fresh.visible;
        self.status_fits = fresh.status_fits;
        self.hscroll = 0.0;
    }

    pub fn layout(&self) -> Layout {
        // The last slot, so the lists without it are the slots before it.
        const { assert!(NUMBER == COLS - 1) };
        Layout {
            order: self
                .order
                .iter()
                .copied()
                .filter(|c| *c != NUMBER)
                .collect(),
            widths: self.widths[..NUMBER].to_vec(),
            visible: self.visible[..NUMBER].to_vec(),
            sort: self.sort,
            status_fits: Some(self.status_fits),
            number: Some(NumberColumn {
                at: self.order.iter().position(|c| *c == NUMBER).unwrap_or(0),
                width: self.widths[NUMBER],
                visible: self.visible[NUMBER],
            }),
        }
    }

    /// Restore a saved layout. One saved before "Added" existed gets it after Last Try Date,
    /// one saved before "Source" gets it first, one saved before the torrent's columns gets them
    /// after Transfer rate, in this order: Upload speed, Peers, Share ratio. A layout that
    /// doesn't name every column exactly once is ignored.
    pub fn apply(&mut self, mut l: Layout) {
        if !l.order.contains(&SOURCE) {
            l.order.insert(0, SOURCE);
        }
        if !l.order.contains(&ADDED) {
            let at = l
                .order
                .iter()
                .position(|c| *c == 6)
                .map_or(l.order.len(), |p| p + 1);
            l.order.insert(at, ADDED);
        }
        if !l.order.contains(&PEERS) {
            let at = l
                .order
                .iter()
                .position(|c| *c == 5)
                .map_or(l.order.len(), |p| p + 1);
            l.order.insert(at, PEERS);
        }
        if !l.order.contains(&RATIO) {
            let at = l
                .order
                .iter()
                .position(|c| *c == PEERS)
                .map_or(l.order.len(), |p| p + 1);
            l.order.insert(at, RATIO);
        }
        // Last, and so before the two already there: a layout from before #357's second half
        // keeps Transfer rate, then Upload speed, Peers, Share ratio.
        if !l.order.contains(&UPLOAD) {
            let at = l
                .order
                .iter()
                .position(|c| *c == 5)
                .map_or(l.order.len(), |p| p + 1);
            l.order.insert(at, UPLOAD);
        }
        // A layout from before "Save To" gets it last, shown, at its default width.
        if !l.order.contains(&SAVE_TO) {
            l.order.push(SAVE_TO);
        }
        // A layout from before "Download duration" (#2116) gets it after Time left, hidden by
        // default, at its default width without altering any saved column.
        if !l.order.contains(&DURATION) {
            let at = l
                .order
                .iter()
                .position(|c| *c == 4)
                .map_or(l.order.len(), |p| p + 1);
            l.order.insert(at, DURATION);
        }
        // A layout from before "Average speed" (#2433) gets it after Download duration, hidden
        // by default, at its default width.
        if !l.order.contains(&AVG_SPEED) {
            let at = l
                .order
                .iter()
                .position(|c| *c == DURATION)
                .map_or(l.order.len(), |p| p + 1);
            l.order.insert(at, AVG_SPEED);
        }
        // No. (#3577) where it was saved, beside the lists; first and hidden before that.
        let number = l.number.unwrap_or(NumberColumn {
            at: 0,
            width: DEFAULT_WIDTHS[NUMBER],
            visible: DEFAULT_VISIBLE[NUMBER],
        });
        if !l.order.contains(&NUMBER) {
            l.order.insert(number.at.min(l.order.len()), NUMBER);
        }
        let mut seen = l.order.clone();
        seen.sort_unstable();
        if seen != (0..COLS).collect::<Vec<_>>() {
            return;
        }
        self.order = l.order;
        for (c, default) in DEFAULT_WIDTHS.iter().enumerate() {
            self.widths[c] = l.widths.get(c).copied().unwrap_or(*default).max(MIN_WIDTH);
            self.visible[c] = l.visible.get(c).copied().unwrap_or(DEFAULT_VISIBLE[c]);
        }
        self.widths[NUMBER] = number.width.max(MIN_WIDTH);
        self.visible[NUMBER] = number.visible;
        // Status at IDM's 65 px, as every list was saved before it widened (#736), was never
        // made wider or narrower: the new default, fitted to the font when the list is drawn. A
        // width someone chose stays.
        self.status_fits = l
            .status_fits
            .unwrap_or(self.widths[STATUS] == OLD_STATUS_WIDTH);
        if self.status_fits {
            self.widths[STATUS] = DEFAULT_WIDTHS[STATUS].max(self.widths[STATUS]);
        }
        self.visible[0] = true;
        self.sort = l.sort.filter(|(c, _)| *c < COLS && sortable(*c));
    }

    /// Set the order and which columns show (the Columns dialog). An order that doesn't name
    /// every column exactly once is ignored; File Name always shows. Widths stay.
    pub fn set_columns(&mut self, order: Vec<usize>, visible: [bool; COLS]) {
        let mut seen = order.clone();
        seen.sort_unstable();
        if seen != (0..COLS).collect::<Vec<_>>() {
            return;
        }
        self.order = order;
        self.visible = visible;
        self.visible[0] = true;
    }

    /// Visible columns in display order.
    fn shown(&self) -> Vec<usize> {
        self.order
            .iter()
            .copied()
            .filter(|c| self.visible[*c])
            .collect()
    }
}

#[derive(Clone)]
pub struct Row {
    /// What the Status filter sees: Downloading, Stopped, Waiting, Complete or Error.
    pub status_group: &'static str,
    /// The icon before the Status text (#2008): the theme's own, or MDM's.
    pub status_icon: crate::icons::StatusIcon,
    /// Complete with a warning (#2064: its server's checksum didn't match the file kept): the
    /// warning mark stands in for its status icon, in every theme.
    pub warned: bool,
    /// Under way with nothing to measure yet (a video before its first byte: its page read, its
    /// streams chosen): a turning ring stands in for its status icon.
    pub busy: bool,
    pub icon: IconKey,
    /// The queue it is in: the Q column shows that queue's own icon (#3611), its name in the
    /// cell's tip and for a screen reader.
    pub queue: Option<(crate::queue::QueueMark, String)>,
    pub cells: [String; COLS],
    /// The Status cell's whole text when the cell shows it short ("Checking 45%" for
    /// "Verifying... (45%)", #736): the cell's tip starts with it, and a screen reader says it.
    pub status_whole: Option<String>,
    /// The speed limit holding the download back (#1191), said by the Transfer rate cell's tip:
    /// the column is too narrow for it beside the speed.
    pub rate_tip: Option<String>,
    /// How far the download is, 0..=1, when the model knows (a file with a known size): a screen
    /// reader gets it as the row's own progress bar (#1190).
    pub progress: Option<f64>,
    /// From a private (incognito) window (#1581): the Status cell starts with a mask, and its
    /// tip, and what a screen reader says of the row, with this (whether the list keeps it).
    pub private: Option<String>,
    /// Completed download whose file is missing from disk while its save folder still exists (#2574).
    pub missing: bool,
}

/// The rows the list shows, made as it draws them (#2726): a frame makes the rows on screen and
/// those a screen reader reaches ([`winui::reachable_rows`]), never one for every download, so a
/// list of thousands draws as fast as a short one.
pub trait Rows {
    /// How many rows the list has.
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Row `i`, made now.
    fn row(&self, i: usize) -> Row;
    /// Row `i`'s File Name (typing a name looks through every row's).
    fn name(&self, i: usize) -> std::borrow::Cow<'_, str>;
    /// Row `i`'s text in data slot `col`, blank for [`NUMBER`], which the list writes itself (fitting a column to its widest text measures every
    /// row's).
    fn cell(&self, i: usize, col: usize) -> String {
        std::mem::take(&mut self.row(i).cells[col])
    }
}

impl Rows for Vec<Row> {
    fn len(&self) -> usize {
        Vec::len(self)
    }
    fn row(&self, i: usize) -> Row {
        self[i].clone()
    }
    fn name(&self, i: usize) -> std::borrow::Cow<'_, str> {
        std::borrow::Cow::Borrowed(&self[i].cells[0])
    }
    fn cell(&self, i: usize, col: usize) -> String {
        self[i].cells[col].clone()
    }
}

#[derive(Default)]
pub struct ListResponse {
    /// The rows' area (under the header, inside the scroll bars), English: where an empty
    /// list's message goes.
    pub body: Option<Rect>,
    /// Indices of rows visible in the current viewport (used for lazy missing-file checks, #2574).
    pub visible_rows: std::ops::Range<usize>,
    /// How the selection changes (a click, a key, a selection box).
    pub pick: Option<Pick>,
    /// Double-click on this row.
    pub double_clicked: Option<usize>,
    /// The selected rows were dragged, from this one: onto a queue in the Categories pane while
    /// the pointer stays in the window (#2692), their files out of it as Explorer's go once it
    /// leaves (#1210). The app follows the drag from here. A row not selected is selected first.
    pub drag_rows: Option<usize>,
    /// Enter on the focused row (Open, as its menu says, whatever a double-click does).
    pub enter: Option<usize>,
    /// Alt+Enter: the focused row's Properties.
    pub properties: Option<usize>,
    /// Right-click: the row (None = blank space) and where its menu opens.
    pub context: Option<(Option<usize>, Pos2)>,
    /// The header was right-clicked here (column chooser).
    pub header_context: Option<Pos2>,
    /// The sort column or direction changed.
    pub sort_changed: bool,
}

/// A Windows list view's keys while the list has the focus (and no text box does), with its
/// multiple selection. Up / Down, Page Up / Page Down (a page of rows) and Home / End move the
/// focus: alone they select that row, with Shift they select from the anchor to it, with Ctrl
/// they only move the focus, with Ctrl+Shift they add that range. Space selects the focused row,
/// Ctrl+Space puts it in or out, Ctrl+A selects all (also before the list was clicked). Enter is
/// a double-click on the focused row, Alt+Enter opens its Properties. Typing selects the next
/// file whose name starts with the letters typed (within a second of each other; one letter
/// again and again goes through the names starting with it). Returns true for Shift+F10 / the
/// Menu key: the focused row's context menu.
fn keyboard(
    ui: &Ui,
    st: &mut ListState,
    rows: &dyn Rows,
    focus: Option<usize>,
    client_h: f32,
    out: &mut ListResponse,
) -> bool {
    let n = rows.len();
    if n == 0 || st.menu_open || ui.ctx().memory(|m| m.focused().is_some()) {
        return false;
    }
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
        st.focused = true;
        out.pick = Some(Pick::All);
        return false;
    }
    if !st.focused {
        return false;
    }
    let page = ((client_h - row_h()) / row_h()).floor().max(1.0) as isize;
    // The first row in view (the list scrolls by whole rows).
    let top = (st.scroll / row_h()).round() as isize;
    let last = n as isize - 1;
    let cur = focus.map(|s| s as isize);
    let (to, mods) = ui.input(|i| {
        let k = |key| i.key_pressed(key) && !i.modifiers.alt;
        let to = if k(egui::Key::ArrowDown) {
            Some(cur.map_or(0, |c| c + 1))
        } else if k(egui::Key::ArrowUp) {
            Some(cur.map_or(0, |c| c - 1))
        // As Explorer: first to the last (first) row in view, then a page on.
        } else if k(egui::Key::PageDown) {
            let bottom = top + page - 1;
            Some(cur.map_or(0, |c| if c < bottom { bottom } else { c + page }))
        } else if k(egui::Key::PageUp) {
            Some(cur.map_or(0, |c| if c > top { top } else { c - page }))
        } else if k(egui::Key::Home) {
            Some(0)
        } else if k(egui::Key::End) {
            Some(last)
        } else {
            None
        };
        (to, i.modifiers)
    });
    if let Some(to) = to {
        let to = to.clamp(0, last) as usize;
        out.pick = Some(match (mods.command, mods.shift) {
            (false, false) => Pick::Only(to),
            (true, false) => Pick::Focus(to),
            (ctrl, true) => Pick::Range { to, add: ctrl },
        });
        st.scroll_to = Some(to);
        st.typed.clear();
        return false;
    }
    let (menu, enter, alt_enter, space) = ui.input(|i| {
        (
            i.key_pressed(egui::Key::Menu)
                || (i.key_pressed(egui::Key::F10) && i.modifiers.shift_only()),
            i.key_pressed(egui::Key::Enter) && i.modifiers.is_none(),
            i.key_pressed(egui::Key::Enter) && i.modifiers.alt,
            i.key_pressed(egui::Key::Space),
        )
    });
    if let Some(f) = focus {
        if enter {
            out.enter = Some(f);
        } else if alt_enter {
            out.properties = Some(f);
        }
    }
    // Type-ahead (a Space while typing is part of the name).
    let now = ui.input(|i| i.time);
    if now - st.typed_at > 1.0 {
        st.typed.clear();
    }
    let typed: String = ui.input(|i| {
        if i.modifiers.command || i.modifiers.alt {
            return String::new();
        }
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect()
    });
    let typing = !typed.is_empty() && !(typed == " " && st.typed.is_empty());
    if typing {
        st.typed.push_str(&typed.to_lowercase());
        st.typed_at = now;
        let one_letter = st.typed.chars().all(|c| st.typed.starts_with(c));
        let (prefix, from) = if one_letter {
            // The same letter again: the next name starting with it.
            (
                st.typed.chars().take(1).collect::<String>(),
                focus.map_or(0, |f| f + 1),
            )
        } else {
            (st.typed.clone(), focus.unwrap_or(0))
        };
        if let Some(i) = (0..n)
            .map(|k| (from + k) % n)
            .find(|i| rows.name(*i).to_lowercase().starts_with(&prefix))
        {
            out.pick = Some(Pick::Only(i));
            st.scroll_to = Some(i);
        }
    } else if space && let Some(f) = focus {
        out.pick = Some(match (mods.command, mods.shift) {
            (true, _) => Pick::Toggle(f),
            (false, true) => Pick::Range { to: f, add: false },
            (false, false) => Pick::Only(f),
        });
    }
    menu
}

/// Paint the list inside `outer` (its 1 px #828790 border rect). `selected`: each row's
/// selection; `focus`: the focused row (the dotted outline, where keys move from).
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    outer: Rect,
    st: &mut ListState,
    rows: &dyn Rows,
    selected: &[bool],
    focus: Option<usize>,
    icons: &mut ShellIcons,
    // The Status cell's tip for row `i` (asked for the row under the pointer only).
    status_tip: &dyn Fn(usize) -> String,
) -> ListResponse {
    let mut out = ListResponse::default();
    // `outer` and everything below are English (the main window's layout): each part is made where
    // it is on screen (`screen`, `fill`, `text_font`), and the pointer is read in English to find
    // the column or row under it.
    let screen = winui::rect;
    let english = |q: Pos2| pos2(winui::mx(q.x), q.y);
    // Focus follows the last press: inside the list focuses it, anywhere else unfocuses it.
    if ui.input(|i| i.pointer.any_pressed()) {
        st.focused = ui
            .ctx()
            .pointer_interact_pos()
            .is_some_and(|p| screen(outer).contains(p));
    }
    let p = ui.painter_at(screen(outer));
    let (l, t, r, b) = (
        outer.left(),
        outer.top(),
        outer.right() - 1.0,
        outer.bottom() - 1.0,
    );
    winui::solid(&p, screen(outer), FRAME());
    fill(&p, l + 1.0, t + 1.0, r - 1.0, b - 1.0, BG());
    let (cl, ct, cr, cb) = (l + 2.0, t + 2.0, r - 2.0, b - 2.0);
    let font = winui::tahoma();
    // Status at its default width follows the font and the language (#736): a few words to
    // measure, kept by egui from frame to frame.
    if st.status_fits {
        st.widths[STATUS] = status_width(crate::i18n::code(), &crate::i18n::percent(1.0, 0), |s| {
            winui::text_width_font(&p, font.clone(), s)
        });
    }
    // A CJK interface's 12 px headers get a little more room in columns the user hasn't resized
    // (#837: Korean "Time left" was ellipsized at its Latin-era default width). Applied before
    // the widths are summed, and only to a width still at its default, so a resize stays.
    let shown_now = st.shown();
    widen_cjk_headers(
        &mut st.widths,
        &shown_now,
        crate::i18n::cjk(),
        st.sort,
        |c| winui::text_width_font(&p, font.clone(), crate::i18n::tc("column", TITLES[c])),
    );

    // Scroll bars (notes/ui-spec/scrollbars.md), decided like Win32: each one shows when the
    // content overflows the room the other one leaves.
    let content_w: f32 = st.shown().iter().map(|c| st.widths[*c]).sum();
    let (client_w, client_h) = (cr - cl + 1.0, cb - ct + 1.0);
    let rows_h = rows.len() as f32 * row_h();
    let menu_key = keyboard(ui, st, rows, focus, client_h, &mut out);
    let (mut need_v, mut need_h) = (false, false);
    for _ in 0..2 {
        // An empty list has nothing to scroll to (its empty state is centred in the view).
        need_h =
            !rows.is_empty() && content_w > client_w - if need_v { scrollbar::THICK } else { 0.0 };
        need_v = rows_h > client_h - header_h() - if need_h { scrollbar::THICK } else { 0.0 };
    }
    // Inclusive right edge of the header and rows, and bottom of the rows.
    let rr = cr - if need_v { scrollbar::THICK } else { 0.0 };
    let rb = cb - if need_h { scrollbar::THICK } else { 0.0 };
    let row_w = rr - cl + 1.0;
    st.hscroll = st.hscroll.clamp(0.0, (content_w - row_w).max(0.0)).round();

    // Column spans in display order: (slot, x, right) with the separator on the last pixel.
    let spans = |st: &ListState| {
        let mut v = Vec::new();
        let mut x = cl - st.hscroll;
        for c in st.shown() {
            v.push((c, x, x + st.widths[c] - 1.0));
            x += st.widths[c];
        }
        v
    };

    // ---- header interaction ----------------------------------------------------------------
    let header = Rect::from_min_max(pos2(cl, ct), pos2(rr + 1.0, ct + header_h()));
    let hresp = ui.interact(
        screen(header),
        egui::Id::unique("list-header"),
        winui::pointer_drag(),
    );
    let pointer = ui.ctx().pointer_interact_pos().map(english);
    let cols = spans(st);
    // Its borders (the shared piece, columns.rs): a drag resizes, a double-click fits the column
    // to the widest of its title and cells (as in Explorer).
    let borders = columns::borders(
        ui,
        "downloads",
        &hresp,
        &cols,
        &mut st.widths,
        &mut st.resize,
        |col| fit_width(&p, &font, col, rows),
    );
    if let Some(col) = borders.changed() {
        st.status_fits &= col != STATUS;
    }
    if borders.fitted.is_some() {
        st.drag = None;
    }
    // A press off a border may become a move. Resize or move is decided where the button went
    // down: a drag is only recognised after the pointer has travelled a few pixels, by then off a
    // border's grip (user report 2026-10-29: dragging a border moved the column instead of
    // resizing it).
    if hresp.drag_started()
        && !borders.started
        && let Some(pp) = ui
            .input(|i| i.pointer.press_origin())
            .map(english)
            .or(pointer)
    {
        st.drag = cols
            .iter()
            .find(|(_, x0, x1)| pp.x >= *x0 && pp.x <= *x1)
            .map(|(col, _, _)| HeaderDrag::Press {
                col: *col,
                x0: pp.x,
            });
    }
    if let (Some(HeaderDrag::Press { col, x0 }), Some(pp)) = (st.drag, pointer)
        && (pp.x - x0).abs() >= DRAG_START
    {
        let start = cols.iter().find(|s| s.0 == col).map_or(x0, |s| s.1);
        st.drag = Some(HeaderDrag::Move {
            col,
            grab: x0 - start,
        });
    }
    if hresp.drag_stopped() {
        if let (Some(HeaderDrag::Move { col, .. }), Some(pp)) = (st.drag, pointer) {
            move_column(st, &cols, col, pp.x);
        }
        st.drag = None;
    }
    // A click on a header's funnel opens its filter box instead of sorting.
    let funnel_hit = |st: &ListState, pp: Pos2| {
        cols.iter()
            .filter(|(c, ..)| sortable(*c))
            .find(|(c, x0, x1)| funnel_rect(st, *c, *x0, *x1, ct).contains(pp))
            .map(|(c, x0, x1)| (*c, funnel_rect(st, *c, *x0, *x1, ct).left_bottom(), *x1))
    };
    let funnel_click = hresp
        .clicked()
        .then_some(pointer)
        .flatten()
        .and_then(|pp| funnel_hit(st, pp));
    if let Some((col, at, _)) = funnel_click {
        st.filter_open = match st.filter_open {
            Some((c, _)) if c == col => None,
            _ => Some((
                col,
                pos2(at.x.min(outer.right() - FILTER_W), ct + header_h()),
            )),
        };
        st.filter_hscroll = st.hscroll;
    }
    if hresp.clicked()
        && funnel_click.is_none()
        && let Some(pp) = pointer
        && columns::border_at(&cols, pp.x).is_none()
        && let Some((col, ..)) = cols.iter().find(|(_, x0, x1)| pp.x >= *x0 && pp.x <= *x1)
        && sortable(*col)
    {
        // Ascending → descending → unsorted (order of addition).
        st.sort = match st.sort {
            Some((c, true)) if c == *col => Some((c, false)),
            Some((c, false)) if c == *col => None,
            _ => Some((*col, true)),
        };
        out.sort_changed = true;
    }
    if hresp.secondary_clicked() {
        out.header_context = ui.ctx().pointer_interact_pos();
    }

    // ---- header painting -------------------------------------------------------------------
    let cols = spans(st);
    let p_all = p.clone();
    let p = p.with_clip_rect(screen(header));
    fill(&p, cl, ct, rr, ct + header_h() - 1.0, HEADER_BG());
    winui::header_shade(&p, cl, rr, ct + header_h() - 1.0, false);
    for (c, x0, x1) in &cols {
        let hovered = hresp
            .hover_pos()
            .map(english)
            .is_some_and(|h| h.x >= *x0 && h.x <= *x1 && st.drag.is_none() && st.resize.is_none());
        // The column under the pointer, and pressed while the mouse button is held on it (as
        // Windows' headers); the shared tint (winui::subtle_fill).
        // No. does nothing on a click, and doesn't look as if it did.
        let state = match (hovered && sortable(*c), hresp.is_pointer_button_down_on()) {
            (false, _) => winui::State::Normal,
            (true, false) => winui::State::Hot,
            (true, true) => winui::State::Pressed,
        };
        let tint = winui::subtle_fill(state, crate::theme::colors());
        // The sorted column: highlighted header and a chevron at its right edge (▲ ascending,
        // ▼ descending).
        if let Some((sc, asc)) = st.sort
            && sc == *c
        {
            fill(
                &p,
                *x0,
                ct,
                x1 - 1.0,
                ct + header_h() - 1.0,
                tint.unwrap_or(SORTED_BG()),
            );
            // At the cell's right edge, vertically centred in the header.
            let cx = x1 - 9.0;
            let mid = ct + (header_h() / 2.0).floor() - 2.0;
            for i in 0..4 {
                let y = mid + if asc { i as f32 } else { 3.0 - i as f32 };
                let half = i as f32;
                fill(&p, cx - half, y, cx + half, y, SORT_ARROW());
            }
        } else if let Some(t) = tint {
            fill(&p, *x0, ct, x1 - 1.0, ct + header_h() - 1.0, t);
        }
        // Windows XP's headers: the shaded bottom (orange under the pointer) over the tints.
        if state != winui::State::Normal || st.sort.is_some_and(|(sc, _)| sc == *c) {
            winui::header_shade(&p, *x0, x1 - 1.0, ct + header_h() - 1.0, hovered);
        }
        winui::header_divider(&p, *x1, ct, ct + header_h() - 1.0, HEADER_SEP());
        let mut arrow_room = if st.sort.is_some_and(|(sc, _)| sc == *c) {
            14.0
        } else {
            0.0
        };
        // The funnel (user, 2026-10-30): always shown, faint; darker under the pointer or while
        // its box is open; blue while the column is filtered. A column too narrow for a label
        // and the funnel (Q) shows it only under the pointer.
        let filtered = st.filters[*c].is_some();
        let open = st.filter_open.is_some_and(|(fc, _)| fc == *c);
        let roomy = x1 - x0 >= 44.0;
        if sortable(*c) && (roomy || filtered || hovered || open) {
            let fr = funnel_rect(st, *c, *x0, *x1, ct);
            let color = if filtered {
                FILTER_ON()
            } else if hovered || open {
                SORT_ARROW()
            } else {
                SORT_ARROW().gamma_multiply(0.45)
            };
            if !roomy {
                p.rect_filled(screen(fr), crate::theme::metrics().part_radius, HEADER_BG());
            }
            funnel(&p, fr, color);
            if roomy {
                arrow_room += 14.0;
            }
        }
        let full = crate::i18n::tc("column", TITLES[*c]);
        let label = winui::ellipsize(&p, &font, full, x1 - x0 - 10.0 - arrow_room);
        // A cut title shows whole under the pointer; the one-letter Q says what it is.
        if hovered {
            let tip = if TITLES[*c] == "Q" {
                // i18n: tooltip of the narrow "Q" column's title
                Some(crate::i18n::tc("column", "Queue"))
            } else {
                (label != full).then_some(full)
            };
            if let Some(tip) = tip {
                hresp.clone().on_hover_text_at_pointer(tip);
            }
        }
        let clip = p.with_clip_rect(screen(Rect::from_x_y_ranges(
            *x0..=*x1,
            ct..=ct + header_h(),
        )));
        text_font(
            &clip,
            font.clone(),
            x0 + 6.0,
            ct + columns::TITLE_BASELINE,
            &label,
            TEXT(),
        );
    }

    // ---- body ------------------------------------------------------------------------------
    let p = p_all;
    let body_top = ct + header_h();
    let body = Rect::from_min_max(pos2(cl, body_top), pos2(rr + 1.0, rb + 1.0));
    out.body = Some(body);
    let resp = ui.interact(
        screen(body),
        egui::Id::unique("download-list"),
        winui::pointer_drag(),
    );
    // For screen readers: the list, its rows below, and the row with the dotted outline
    // as the one they read (the list keeps its keys itself, not egui's focus).
    winui::expose(
        &resp,
        egui::Role::ListBox,
        crate::i18n::t("Downloads"),
        true,
        None,
    );
    if let Some(f) = focus {
        let row = egui::Id::unique(("download-row", f));
        ui.ctx()
            .accesskit_node_builder(resp.id, |n| n.set_active_descendant(row.accesskit_id()));
    }
    // A screen reader can move the focus to the list (and its rows, below): it takes the keys
    // (#1190). Named for UI Automation's scripts too.
    ui.ctx()
        .accesskit_node_builder(resp.id, |n| n.set_author_id("downloads"));
    if winui::focus_target(ui.ctx(), resp.id) {
        st.focused = true;
    }
    let bp = p.with_clip_rect(screen(body));
    // Fully visible rows; the list scrolls by whole rows until the last one is fully shown.
    let page_rows = (body.height() / row_h()).floor().max(1.0);
    let max_scroll = (rows.len() as f32 - page_rows).max(0.0) * row_h();
    if resp.hovered() {
        st.scroll += winui::wheel_rows(ui, row_h(), page_rows) * row_h();
        st.hscroll -= ui.input(|i| i.smooth_scroll_delta.x);
    }
    // Rows out of view are there for screen readers too (#111), as many as `reachable_rows`
    // gives around the view; one asked to scroll into view shows from this frame on.
    let row_id = |idx: usize| egui::Id::unique(("download-row", idx));
    // The number of rows is the list's (UI Automation reads a row's "of M" from its list).
    let a11y = ui
        .ctx()
        .accesskit_node_builder(resp.id, |n| n.set_size_of_set(rows.len()))
        .is_some();
    let page = (body.height() / row_h()).floor().max(1.0) as usize;
    let reach = winui::reachable_rows(rows.len(), (st.scroll / row_h()).round() as usize, page);
    if a11y && let Some(idx) = winui::row_asked_for(ui, reach.clone(), row_id) {
        st.scroll_to = Some(idx);
    }
    // A row a screen reader selects (UI Automation's Select, AccessKit's click) or moves the
    // focus to: selected alone, as a click selects it; the focus also gives the list the keys
    // (#1190).
    if a11y {
        use egui::accesskit::Action;
        let focused = winui::row_asked(ui, reach.clone(), row_id, &[Action::Focus]);
        if let Some(idx) =
            focused.or_else(|| winui::row_asked(ui, reach.clone(), row_id, &[Action::Click]))
        {
            out.pick = Some(Pick::Only(idx));
            ui.ctx().request_repaint();
        }
        if focused.is_some() {
            st.focused = true;
        }
    }
    if let Some(row) = st.scroll_to.take() {
        let top = row as f32 * row_h();
        if top < st.scroll {
            st.scroll = top;
        } else if top + row_h() > st.scroll + page_rows * row_h() {
            st.scroll = top + row_h() - page_rows * row_h();
        }
    }
    st.scroll = st.scroll.clamp(0.0, max_scroll);
    st.hscroll = st.hscroll.clamp(0.0, (content_w - row_w).max(0.0)).round();
    let shown_scroll = (st.scroll / row_h()).round() * row_h();
    let first = (shown_scroll / row_h()).floor() as usize;
    let offset = 0.0;
    let visible = (body.height() / row_h()).ceil() as usize + 1;
    out.visible_rows = first.min(rows.len())..(first + visible).min(rows.len());
    let last_right = cols.last().map_or(cl, |s| s.2);
    let mut cut_under_pointer = None;
    let keys_in_use = winui::keyboard_in_use(ui.ctx());
    // A screen reader's row: the name, then Status, Size and its queue, selected or not, its place among all
    // the rows, where it is (out of view: above or below the list).
    let ppp = ui.ctx().pixels_per_point();
    // The rows are the list's children (UI Automation reads "12 of 40" from the list, and finds
    // them under it): made as widgets of a Ui whose parent is the list, clipped to nothing so
    // they take no pointer from it.
    let mut rows_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(screen(body))
            .accessibility_parent(resp.id),
    );
    rows_ui.set_clip_rect(Rect::NOTHING);
    let expose_row = |idx: usize, row: &Row, picked: bool| {
        let top = body_top + (idx as f32 - first as f32) * row_h() - offset;
        let bounds = screen(Rect::from_min_size(
            pos2(cl, top),
            egui::vec2(rr - cl, row_h()),
        ));
        rows_ui.interact(bounds, row_id(idx), egui::Sense::hover());
        // The Size column pads its unit for the columns' looks ("200.00  MB"); said, the size
        // has one space — and the status can be a size too (a download with no known total)
        // (#1407). The name is the user's and is never touched.
        let spoken = [0usize, 3, 2]
            .iter()
            .map(|c| match &row.status_whole {
                Some(whole) if *c == 3 => whole.clone(),
                _ if *c == 3 || *c == 2 => row.cells[*c].replacen("  ", " ", 1),
                _ => row.cells[*c].clone(),
            })
            .chain(row.queue.as_ref().map(|(_, name)| name.clone()))
            .chain(row.private.clone())
            .chain(
                row.missing
                    // i18n: spoken by a screen reader and shown in tooltips for a completed download whose file is missing on disk
                    .then(|| crate::i18n::t("File is missing").to_owned()),
            )
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        ui.ctx().accesskit_node_builder(row_id(idx), |n| {
            n.set_role(egui::Role::ListBoxOption);
            n.set_label(spoken);
            n.set_selected(picked);
            // AccessKit counts from 0 (UI Automation and AT-SPI say idx + 1).
            n.set_position_in_set(idx);
            n.set_size_of_set(rows.len());
            n.add_action(egui::accesskit::Action::ScrollIntoView);
            // Selected by a screen reader's Select (a click), and a place for its focus
            // (#1190: no row could take it): both handled above.
            n.add_action(egui::accesskit::Action::Click);
            n.add_action(egui::accesskit::Action::Focus);
            n.set_bounds(egui::accesskit::Rect {
                x0: (bounds.left() * ppp) as f64,
                y0: (bounds.top() * ppp) as f64,
                x1: (bounds.right() * ppp) as f64,
                y1: (bounds.bottom() * ppp) as f64,
            });
        });
    };
    // In the list's order: those above the view, those in it (below, as they are drawn), then
    // those under it.
    let reach = if a11y {
        winui::reachable_rows(rows.len(), first, page)
    } else {
        0..0
    };
    // The rows this frame needs, made once: those in view and those a screen reader reaches.
    let needed = if reach.is_empty() {
        first..first + visible
    } else {
        reach.start.min(first)..reach.end.max(first + visible)
    };
    let needed = needed.start.min(rows.len())..needed.end.min(rows.len());
    let made: Vec<Row> = needed.clone().map(|i| rows.row(i)).collect();
    let row_at = |idx: usize| idx.checked_sub(needed.start).and_then(|k| made.get(k));
    let expose_out_of_view = |range: std::ops::Range<usize>| {
        for idx in range {
            if let Some(row) = row_at(idx) {
                expose_row(idx, row, selected.get(idx).copied().unwrap_or(false));
            }
        }
    };
    expose_out_of_view(reach.start..reach.end.min(first));
    for k in 0..visible {
        let idx = first + k;
        let top = body_top + k as f32 * row_h() - offset;
        if let Some(row) = row_at(idx) {
            let picked = selected.get(idx).copied().unwrap_or(false);
            expose_row(idx, row, picked);
            // The download's progress as a progress bar of its own (#1190, #1406): the same node
            // the Download status page carries, so a reader's progress reporting follows it
            // without anyone moving the focus (winui::expose_progress).
            if let Some(frac) = row.progress {
                let bar = row_id(idx).with("progress");
                let bar_rc = screen(Rect::from_min_size(
                    pos2(cl, top),
                    egui::vec2(rr - cl, row_h()),
                ));
                winui::expose_progress(&rows_ui, bar_rc, bar, frac);
            }
            let sel = picked && st.focused;
            // The focused row's dotted outline only once the keyboard is in use, as every
            // control's focus (winui::keyboard_in_use).
            let has_focus = focus == Some(idx) && st.focused && keys_in_use;
            if sel || has_focus {
                // The row above its grid line; the focused row has a dotted outline (every other
                // pixel), in the fill's inverse on a selected row. Both modes alike.
                let (right, bottom) = (last_right - 1.0, top + row_h() - 2.0);
                if sel {
                    fill(&bp, cl, top, right, bottom, SELECTED());
                }
                if has_focus {
                    let dot = if sel {
                        crate::theme::colors().selection_focus
                    } else {
                        TEXT()
                    };
                    dotted(&bp, cl, top, right, bottom, dot);
                }
            } else if picked {
                // Unfocused (Find, Properties, a menu has the keys): still shown, in the inactive
                // selection grey, as Explorer shows it, so what a command acts on stays visible.
                let bottom = top + row_h() - 2.0;
                fill(
                    &bp,
                    cl,
                    top,
                    last_right - 1.0,
                    bottom,
                    winui::SELECTED_INACTIVE(),
                );
            }
            for (c, x0, x1) in &cols {
                // The file-type icon sits in the File Name column, wherever it is.
                let tx = if *c == 0 {
                    icons.paint_in(ui, &bp, row.icon.clone(), pos2(x0 + 4.0, top));
                    x0 + 22.0
                } else if *c == STATUS {
                    let cell = Rect::from_min_max(pos2(*x0, top), pos2(*x1 - 1.0, top + row_h()));
                    let clip = bp.with_clip_rect(screen(cell.intersect(body)));
                    let mut x = x0 + 4.0;
                    // A private window's download (#1581): a mask before its status, in the
                    // row's text colour, kept to the cell.
                    if row.private.is_some() {
                        let ink = if sel {
                            winui::SELECTION_TEXT()
                        } else if row.missing {
                            MUTED()
                        } else {
                            TEXT()
                        };
                        crate::chrome::paint_image(
                            ui,
                            &clip,
                            crate::icons::private_mark(ink),
                            screen(Rect::from_min_size(pos2(x, top), egui::vec2(16.0, 16.0))),
                        );
                        x += 18.0;
                    }
                    // Its status icon before the text (#2008), in every theme; a warning's
                    // mark where it completed with one (#2064).
                    if row.warned {
                        winui::status_mark(ui, &clip, crate::icons::Mark::Warn, pos2(x, top), sel);
                    } else if row.busy {
                        let at = screen(Rect::from_min_size(pos2(x, top), egui::vec2(16.0, 16.0)));
                        crate::torrentdlg::spinner_on(&clip, at.center(), 5.0, sel);
                    } else {
                        winui::status_icon(ui, &clip, row.status_icon, pos2(x, top), sel);
                    }
                    x + 18.0
                } else {
                    x0 + 6.0
                };
                if *c == 1
                    && let Some((mark, _)) = &row.queue
                {
                    icons.paint_in(ui, &bp, IconKey::Queue(*mark), pos2(x0 + 2.0, top));
                }
                let cell = Rect::from_min_max(pos2(*x0, top), pos2(*x1 - 1.0, top + row_h()));
                if *c == SOURCE {
                    let cut = chip(
                        &bp.with_clip_rect(screen(cell.intersect(body))),
                        &font,
                        (*x0, *x1),
                        top,
                        &row.cells[*c],
                    );
                    let hovered = resp
                        .hover_pos()
                        .map(english)
                        .is_some_and(|h| cell.contains(h));
                    if cut && hovered {
                        cut_under_pointer = Some(crate::i18n::t(&row.cells[*c]).to_owned());
                    }
                    continue;
                }
                let number = (*c == NUMBER).then(|| number_text(idx));
                let text = number.as_ref().unwrap_or(&row.cells[*c]);
                let value = cell_text(*c, text);
                let s = winui::ellipsize(&bp, &font, &value, x1 - tx - 3.0);
                // A cut cell shows its whole text on hover (Windows' list label tip); the
                // Status cell shows the download's recent events.
                if resp
                    .hover_pos()
                    .map(english)
                    .is_some_and(|h| cell.contains(h))
                {
                    let tip = if *c == STATUS {
                        // Private window's mark first (#1581), missing notice (#2574), the whole status, the events.
                        let missing_note = row
                            .missing
                            .then(|| crate::i18n::t("File is missing").to_owned());
                        let events = status_tip(idx);
                        row.private
                            .iter()
                            .chain(missing_note.as_ref())
                            .chain(&row.status_whole)
                            .chain(Some(&events))
                            .filter(|t| !t.is_empty())
                            .cloned()
                            .collect::<Vec<_>>()
                            .join("\n")
                    } else if *c == 0 && row.missing {
                        let note = crate::i18n::t("File is missing");
                        if s != value {
                            format!("{}\n{}", row.cells[*c], note)
                        } else {
                            note.to_owned()
                        }
                    } else if *c == 1 {
                        row.queue.as_ref().map_or(String::new(), |(_, q)| q.clone())
                    } else if *c == RATE && !row.cells[*c].is_empty() {
                        row.rate_tip.clone().unwrap_or_default()
                    } else {
                        String::new()
                    };
                    if !tip.is_empty() {
                        cut_under_pointer = Some(tip);
                    } else if s != value {
                        cut_under_pointer = Some(text.clone());
                    }
                }
                let clip = bp.with_clip_rect(screen(cell.intersect(body)));
                // A failed download's Status and Description (the reason) in the error colour.
                let failed = row.status_group == "Error" && (*c == 3 || *c == 7);
                let ink = if sel {
                    winui::SELECTION_TEXT()
                } else if row.missing {
                    MUTED()
                } else if failed {
                    winui::ERROR()
                } else {
                    TEXT()
                };
                text_font(&clip, font.clone(), tx, top + 12.0, &s, ink);
            }
        }
        // The grid line is the item's own last row (top + 16), so icons are not clipped; in
        // both modes (dark changes only colours).
        let gy = top + row_h() - 1.0;
        // An empty list has no grid (the empty state stands alone).
        if !rows.is_empty() {
            fill(&bp, cl, gy, rr, gy, GRID_H());
        }
    }
    expose_out_of_view(reach.start.max(first + visible)..reach.end);
    // While the list has the keys (no menu open, no text box focused), its focused row is what a
    // screen reader says has the focus, and follows as the keys move it; the list itself while
    // it has no rows (#1190: the reader never went into the list).
    if st.focused && !st.menu_open && ui.ctx().memory(|m| m.focused().is_none()) {
        let shown = |f: &usize| reach.contains(f) || (first..first + visible).contains(f);
        let item = focus
            .filter(|f| *f < rows.len() && shown(f))
            .map_or(resp.id, row_id);
        winui::keys_with(ui.ctx(), item);
    }
    if let Some(full) = cut_under_pointer {
        // At the pointer: the list is one widget, and a tip placed by it showed under its
        // bottom edge, far from the row.
        resp.clone().on_hover_text_at_pointer(full);
    }
    filter_box(ui, st);
    for (_, _, x1) in cols.iter().filter(|_| !rows.is_empty()) {
        // On the column's last pixel, under its header's divider: one straight line from the
        // header down (#924: it sat a pixel to the right, on the next column's first).
        fill(&bp, *x1, body_top, *x1, rb, GRID_V_RIGHT());
    }
    // While a column is dragged: a translucent copy of its header follows the pointer, and a
    // 2 px mark shows where it will land.
    if let (Some(HeaderDrag::Move { col, grab }), Some(pp)) = (st.drag, pointer) {
        let w = st.widths[col];
        let ghost = Rect::from_min_size(pos2(pp.x - grab, ct), egui::vec2(w, header_h()));
        let top = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::unique("col-ghost"),
        ));
        top.rect_filled(screen(ghost), 0.0, crate::theme::colors().drag_ghost);
        text_font(
            &top,
            font.clone(),
            ghost.left() + 6.0,
            ct + columns::TITLE_BASELINE,
            crate::i18n::tc("column", TITLES[col]),
            TEXT(),
        );
        let mark = drop_x(&cols, pp.x);
        fill(
            &top,
            mark - 1.0,
            ct,
            mark,
            ct + header_h() - 1.0,
            winui::accent(),
        );
    }

    // ---- scroll bars -----------------------------------------------------------------------
    // Vertical: beside the header too (client top to the corner), in rows.
    if need_v {
        // At the trailing edge: the left in RTL.
        let track = screen(Rect::from_min_max(
            pos2(rr + 1.0, ct),
            pos2(cr + 1.0, rb + 1.0),
        ));
        let mut pos_rows = shown_scroll / row_h();
        if scrollbar::bar(
            ui,
            egui::Id::unique("list-vbar"),
            track,
            true,
            rows.len() as f32,
            page_rows,
            1.0,
            &mut pos_rows,
        ) {
            st.scroll = pos_rows.round() * row_h();
            ui.ctx().request_repaint();
        }
    }
    // Horizontal: under the rows, in pixels.
    if need_h {
        let track = screen(Rect::from_min_max(
            pos2(cl, rb + 1.0),
            pos2(rr + 1.0, cb + 1.0),
        ));
        let mut x = st.hscroll;
        if scrollbar::bar(
            ui,
            egui::Id::unique("list-hbar"),
            track,
            false,
            content_w,
            row_w,
            15.0,
            &mut x,
        ) {
            st.hscroll = x.round();
            ui.ctx().request_repaint();
        }
    }
    if need_v && need_h {
        scrollbar::corner(ui, rr + 1.0, rb + 1.0);
    }

    // ---- row hit testing -------------------------------------------------------------------
    let row_at = |pos: Pos2| -> Option<usize> {
        if !body.contains(pos) || pos.x > last_right {
            return None;
        }
        let idx = ((pos.y - body_top + shown_scroll) / row_h()).floor() as usize;
        (idx < rows.len()).then_some(idx)
    };
    let mods = click_modifiers(ui);
    if let Some(on_screen) = resp.interact_pointer_pos()
        && let pos = english(on_screen)
        && body.contains(pos)
    {
        if resp.clicked() {
            // Windows: Ctrl+click puts a row in or out, Shift+click selects from the anchor,
            // Ctrl+Shift+click adds that range; a click on blank space clears (not with Ctrl).
            out.pick = match (row_at(pos), mods.command, mods.shift) {
                (Some(i), false, false) => Some(Pick::Only(i)),
                (Some(i), true, false) => Some(Pick::Toggle(i)),
                (Some(to), ctrl, true) => Some(Pick::Range { to, add: ctrl }),
                (None, false, _) => Some(Pick::Clear),
                (None, true, _) => None,
            };
        }
        if resp.double_clicked() {
            out.double_clicked = row_at(pos);
        }
        if resp.secondary_clicked() {
            // A right-click inside the selection keeps it (the menu acts on all of it); outside,
            // the row alone is selected; on blank space the selection is cleared. The menu opens
            // at the pointer (IDM opens the blank-space one at the list's centre; user decision).
            let row = row_at(pos);
            out.pick = Some(match row {
                Some(i) if selected.get(i).copied().unwrap_or(false) => Pick::Focus(i),
                Some(i) => Pick::Only(i),
                None => Pick::Clear,
            });
            out.context = Some((row, on_screen));
        }
    }
    // Shift+F10 / the Menu key: the focused row's menu, under it.
    if menu_key {
        let at = focus.map_or(body.left_top() + egui::vec2(20.0, 4.0), |f| {
            pos2(
                cl + 20.0,
                (body_top + (f as f32 + 1.0) * row_h() - shown_scroll)
                    .clamp(body.top(), body.bottom()),
            )
        });
        // `at` is English; the menu opens at its screen point.
        out.context = Some((focus, pos2(winui::mx(at.x), at.y)));
    }

    // A drag from a row takes the selected rows onto a queue (#2692), or their files out of the
    // window as from Explorer's list (#1210): from a row not selected, that row is selected first
    // (Ctrl adds it), as a list view selects on the press. It goes once the pointer has moved a few pixels with the button
    // held, so a click still selects and a double-click opens.
    if resp.drag_started()
        && let Some(origin) = ui.input(|i| i.pointer.press_origin()).map(english)
        && body.contains(origin)
        && let Some(row) = row_at(origin)
    {
        st.row_press = Some((row, origin));
        if !selected.get(row).copied().unwrap_or(false) {
            out.pick = Some(if mods.command {
                Pick::Toggle(row)
            } else {
                Pick::Only(row)
            });
        }
    }
    if let Some((row, origin)) = st.row_press {
        if !ui.input(|i| i.pointer.primary_down()) {
            st.row_press = None;
        } else if pointer.is_some_and(|pp| pp.distance(origin) >= DRAG_START) {
            st.row_press = None;
            out.drag_rows = Some(row);
        }
    }

    // A selection box, dragged from blank space (below the rows or right of the columns), as in
    // Explorer: the rows it touches are selected, Ctrl adds them; dragging past the top or bottom
    // scrolls.
    if resp.drag_started()
        && let Some(origin) = ui.input(|i| i.pointer.press_origin()).map(english)
        && body.contains(origin)
        && row_at(origin).is_none()
    {
        st.marquee = Some((
            pos2(origin.x + st.hscroll, origin.y - body_top + shown_scroll),
            mods.command,
        ));
    }
    if let Some((start, add)) = st.marquee {
        if let Some(pp) = pointer {
            let dt = ui.input(|i| i.stable_dt).min(0.1);
            let step = 30.0 * row_h() * dt;
            if pp.y < body.top() {
                st.scroll = (st.scroll - step).max(0.0);
                ui.ctx().request_repaint();
            } else if pp.y > body.bottom() {
                st.scroll = (st.scroll + step).min(max_scroll);
                ui.ctx().request_repaint();
            }
            let now = pos2(pp.x + st.hscroll, pp.y - body_top + st.scroll);
            let (y0, y1) = (start.y.min(now.y), start.y.max(now.y));
            let (x0, x1) = (start.x.min(now.x), start.x.max(now.x));
            let touches_columns = x0 <= last_right + st.hscroll && x1 >= cl + st.hscroll;
            let picked: Vec<usize> = if touches_columns {
                let first = (y0.max(0.0) / row_h()).floor() as usize;
                let last = (y1.max(0.0) / row_h()).floor() as usize;
                (first..=last.min(rows.len().saturating_sub(1)))
                    .filter(|i| *i < rows.len())
                    .collect()
            } else {
                Vec::new()
            };
            out.pick = Some(Pick::Rows { rows: picked, add });
            let screen = Rect::from_min_max(
                pos2(x0 - st.hscroll, y0 + body_top - st.scroll),
                pos2(x1 - st.hscroll, y1 + body_top - st.scroll),
            );
            let bp = p.with_clip_rect(winui::rect(body));
            let screen = winui::rect(screen);
            bp.rect_filled(screen, 0.0, crate::theme::colors().marquee);
            bp.rect_stroke(
                screen,
                0.0,
                egui::Stroke::new(1.0, crate::theme::colors().marquee_border),
                egui::StrokeKind::Inside,
            );
        }
        if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
            st.marquee = None;
            out.pick = Some(Pick::BoxDone);
        }
    }
    out
}

/// A cell's text as drawn in column `col`: data keeps its own direction in the interface's — a
/// file name or a description as a first-strong isolate (an Arabic name reads right to left in
/// an English window, a Latin one left to right in an Arabic window), a date left to right. The
/// cut happens inside the isolate, so the "..." ends the name.
/// The width that shows column `col`'s title and every cell whole (its icon, its padding).
fn fit_width(p: &egui::Painter, font: &egui::FontId, col: usize, rows: &dyn Rows) -> f32 {
    let measure = |s: &str| winui::text_width_font(p, font.clone(), s);
    // The title, with room for the sort arrow and the filter funnel.
    let title = measure(crate::i18n::tc("column", TITLES[col])) + 6.0 + 24.0;
    if col == NUMBER {
        // No funnel or arrow; and the widest number is one with as many digits as the last.
        let digits = rows.len().max(1).ilog10() + 1;
        let widest = (1..=9u64)
            .map(|d| d * (10u64.pow(digits) - 1) / 9)
            .map(|n| measure(&crate::i18n::integer(n)))
            .fold(measure(crate::i18n::tc("column", TITLES[col])), f32::max);
        return (6.0 + widest + 8.0).ceil().max(MIN_WIDTH);
    }
    let lead = if col == 0 { 22.0 } else { 6.0 };
    let cells = (0..rows.len())
        .map(|i| lead + measure(&cell_text(col, crate::i18n::t(&rows.cell(i, col)))) + 8.0)
        .fold(0.0, f32::max);
    match col {
        // The queue icon and the source chip have their own sizes.
        1 | SOURCE => DEFAULT_WIDTHS[col],
        _ => title.max(cells).ceil().max(MIN_WIDTH),
    }
}

/// Widen the default-width columns of a CJK interface so each header title fits beside its
/// filter funnel and, when sorted, the sort arrow (#837). Only a column still at its
/// [`DEFAULT_WIDTHS`] value is touched: a width the user dragged (or a saved layout with another
/// width) is theirs, even if that leaves the title ellipsized. After the first widening the width
/// is no longer the default, so later frames leave it alone and the user can shrink it again.
fn widen_cjk_headers(
    widths: &mut [f32; COLS],
    shown: &[usize],
    cjk: bool,
    sort: Option<(usize, bool)>,
    mut title_width: impl FnMut(usize) -> f32,
) {
    if !cjk {
        return;
    }
    for &c in shown {
        // The queue icon and the source chip have their own fixed widths.
        if c == 1 || c == SOURCE || (widths[c] - DEFAULT_WIDTHS[c]).abs() >= 0.5 {
            continue;
        }
        // The title's pen is 6 px in and it ends 4 px before the column's inclusive right edge,
        // one px left of the separator (11 px together); the funnel reserves 14 px (as the
        // header painter does for a roomy column), the sort arrow another 14.
        let arrow_room = if sortable(c) { 14.0 } else { 0.0 }
            + if sort.is_some_and(|(col, _)| col == c) {
                14.0
            } else {
                0.0
            };
        let need = (title_width(c) + 11.0 + arrow_room).ceil();
        if need > widths[c] {
            widths[c] = need;
        }
    }
}

fn cell_text(col: usize, s: &str) -> String {
    match col {
        0 | 7 => crate::i18n::isolate(s),
        // Dates, rates, peer counts, ratios and compact durations (02:35) read left to right.
        6 | ADDED | UPLOAD | PEERS | RATIO | DURATION | AVG_SPEED => crate::i18n::ltr(s),
        _ => s.to_owned(),
    }
}

/// A focus outline: every other pixel of the rectangle's edge (inclusive pixel bounds).
fn dotted(p: &egui::Painter, l: f32, t: f32, r: f32, b: f32, color: Color32) {
    let mut x = l;
    while x <= r {
        fill(p, x, t, x, t, color);
        fill(p, x, b, x, b, color);
        x += 2.0;
    }
    let mut y = t;
    while y <= b {
        fill(p, l, y, l, y, color);
        fill(p, r, y, r, y, color);
        y += 2.0;
    }
}

/// A Source chip: a rounded pill, green "Web" or purple "Torrent", white text, at the cell's
/// left of the cell `x0..x1`. A label too long for the cell (a translation in a narrow column)
/// is cut with "..."; returns whether it was.
fn chip(
    p: &egui::Painter,
    font: &egui::FontId,
    (x0, x1): (f32, f32),
    top: f32,
    label: &str,
) -> bool {
    if label.is_empty() {
        return false;
    }
    let fill = if label == "Torrent" {
        crate::theme::colors().chip_torrent
    } else {
        crate::theme::colors().chip_web
    };
    // The cell holds the English key (filters match on it); the chip shows it translated.
    let full = crate::i18n::t(label);
    // Room: the pill starts 5 px in, pads its text 6 px each side, and ends 3 px before the cell.
    let label = &winui::ellipsize(p, font, full, (x1 - x0 - 5.0 - 12.0 - 3.0).max(0.0));
    let w = winui::text_width_font(p, font.clone(), label).round();
    let pill = Rect::from_min_size(
        pos2(x0 + 5.0, top + 2.0),
        egui::vec2(w + 12.0, row_h() - 4.0),
    );
    p.rect_filled(winui::rect(pill), (row_h() - 4.0) / 2.0, fill);
    text_font(
        p,
        font.clone(),
        pill.left() + 6.0,
        top + 12.0,
        label,
        crate::theme::colors().chip_text,
    );
    label != full
}

/// Where a column's funnel sits in its header: at the right, left of the sort chevron.
fn funnel_rect(st: &ListState, col: usize, x0: f32, x1: f32, ct: f32) -> Rect {
    let sorted = st.sort.is_some_and(|(sc, _)| sc == col);
    let right = x1 - if sorted { 18.0 } else { 4.0 };
    let left = (right - 12.0).max(x0 + 2.0);
    Rect::from_min_max(pos2(left, ct + 6.0), pos2(right, ct + header_h() - 6.0))
}

/// A small funnel: a triangle over a stem, in English rect `rc`.
fn funnel(p: &egui::Painter, rc: Rect, color: Color32) {
    let rc = winui::rect(rc);
    let (cx, top) = (rc.center().x, rc.top() + 1.0);
    p.add(egui::Shape::convex_polygon(
        vec![
            pos2(cx - 5.0, top),
            pos2(cx + 5.0, top),
            pos2(cx + 1.0, top + 5.0),
            pos2(cx - 1.0, top + 5.0),
        ],
        color,
        egui::Stroke::NONE,
    ));
    winui::fill(p, cx - 1.0, top + 5.0, cx, top + 10.0, color);
}

const FILTER_W: f32 = 230.0;

/// The open filter box under a header: a checkbox per value, or a "contains" search box; it
/// filters as you change it. Escape or a click elsewhere closes it.
fn filter_box(ui: &mut Ui, st: &mut ListState) {
    let Some((col, at)) = st.filter_open else {
        return;
    };
    let values = filter_values(col);
    let h = match values {
        Some(v) => 58.0 + 18.0 * v.len() as f32,
        None => 92.0,
    };
    // Laid out in English under its header (`at`); shown where that is on screen.
    let rect = Rect::from_min_size(at, egui::vec2(FILTER_W, h));
    let shown = winui::rect(rect);
    let r = winui::rect;
    let mut close = ui.input(|i| i.key_pressed(egui::Key::Escape));
    // A press anywhere else closes it (the toolbar, the menu bar, another header too), except
    // on its own funnel, whose click toggles it; so does the list scrolling sideways (it
    // stayed where the column was).
    let on_funnel =
        |pp: Pos2| pp.y <= at.y && pp.y >= at.y - header_h() && (pp.x - at.x).abs() <= 24.0;
    if ui.input(|i| i.pointer.any_pressed())
        && ui
            .ctx()
            .pointer_interact_pos()
            .is_some_and(|pp| !shown.contains(pp) && !on_funnel(pp))
    {
        close = true;
    }
    if st.hscroll != st.filter_hscroll {
        close = true;
    }
    egui::Area::new(egui::Id::unique(("list-filter", col)))
        .order(egui::Order::Foreground)
        .fixed_pos(shown.min)
        .show(ui.ctx(), |ui| {
            let (_, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
            let p = ui.painter().clone();
            crate::chrome::popup_surface(&p, shown);
            let o = rect.min;
            match values {
                Some(vals) => {
                    // i18n: verb: label before the filter's list, i.e. show the rows that…
                    winui::text(
                        &p,
                        o.x + 10.0,
                        o.y + 20.0,
                        crate::i18n::t("Show"),
                        winui::TEXT(),
                    );
                    let mut keep: Vec<&'static str> = match &st.filters[col] {
                        Some(Filter::Values(k)) => k.clone(),
                        _ => vals.to_vec(),
                    };
                    for (i, v) in vals.iter().enumerate() {
                        let mut on = keep.contains(v);
                        let y = o.y + 28.0 + 18.0 * i as f32;
                        if winui::checkbox(ui, pos2(o.x + 12.0, y), &mut on, v, true).clicked() {
                            keep.retain(|k| k != v);
                            if on {
                                keep.push(v);
                            }
                        }
                    }
                    st.filters[col] = (keep.len() < vals.len()).then(|| {
                        Filter::Values(vals.iter().copied().filter(|v| keep.contains(v)).collect())
                    });
                    // As wide as its label in this language (#192), short of Close.
                    let w = winui::button_fit_width(
                        ui.painter(),
                        "Show all",
                        90.0,
                        FILTER_W - 90.0 - 8.0 - 10.0,
                    );
                    if winui::button(
                        ui,
                        r(Rect::from_min_size(
                            pos2(o.x + 10.0, o.y + h - 28.0),
                            egui::vec2(w, 21.0),
                        )),
                        "Show all",
                        winui::ButtonKind::Normal,
                        false,
                        None,
                    )
                    .clicked()
                    {
                        st.filters[col] = None;
                    }
                }
                None => {
                    let label = crate::i18n::fmt(
                        crate::i18n::t("{column} contains"),
                        &[("column", crate::i18n::tc("column", TITLES[col]))],
                    );
                    winui::text(&p, o.x + 10.0, o.y + 20.0, &label, winui::TEXT());
                    let mut t = match &st.filters[col] {
                        Some(Filter::Text(t)) => t.clone(),
                        _ => String::new(),
                    };
                    let edit = winui::edit(
                        ui,
                        r(Rect::from_min_size(
                            pos2(o.x + 10.0, o.y + 28.0),
                            egui::vec2(FILTER_W - 20.0, 21.0),
                        )),
                        &mut t,
                        true,
                        false,
                    );
                    if !edit.has_focus() && !ui.ctx().memory(|m| m.focused().is_some()) {
                        edit.request_focus();
                    }
                    st.filters[col] = (!t.is_empty()).then_some(Filter::Text(t));
                    if winui::button(
                        ui,
                        r(Rect::from_min_size(
                            pos2(o.x + 10.0, o.y + h - 30.0),
                            egui::vec2(90.0, 21.0),
                        )),
                        // i18n: verb: clears this filter
                        "Clear",
                        winui::ButtonKind::Normal,
                        false,
                        None,
                    )
                    .clicked()
                    {
                        st.filters[col] = None;
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        close = true;
                    }
                }
            }
            if winui::button(
                ui,
                r(Rect::from_min_size(
                    pos2(
                        o.x + FILTER_W - 90.0,
                        o.y + h - if values.is_some() { 28.0 } else { 30.0 },
                    ),
                    egui::vec2(80.0, 21.0),
                )),
                // i18n: verb: closes the filter box
                "Close",
                winui::ButtonKind::Default,
                false,
                None,
            )
            .clicked()
            {
                close = true;
            }
        });
    if close {
        st.filter_open = None;
    }
}

/// The x of the column boundary nearest to `x` (where a dragged column would be inserted).
fn drop_x(cols: &[(usize, f32, f32)], x: f32) -> f32 {
    let mut best = cols.first().map_or(x, |c| c.1);
    for (_, x0, x1) in cols {
        for edge in [*x0, x1 + 1.0] {
            if (edge - x).abs() < (best - x).abs() {
                best = edge;
            }
        }
    }
    best
}

/// Move column `col` to the boundary nearest `x` (within the visible columns' order).
fn move_column(st: &mut ListState, cols: &[(usize, f32, f32)], col: usize, x: f32) {
    let edge = drop_x(cols, x);
    // Insertion index among visible columns: number of columns whose start is left of the edge.
    let mut target = cols.iter().filter(|(_, x0, _)| *x0 < edge).count();
    let from = cols.iter().position(|c| c.0 == col).unwrap_or(0);
    if target > from {
        target -= 1;
    }
    let mut shown: Vec<usize> = cols.iter().map(|c| c.0).collect();
    let moved = shown.remove(from);
    shown.insert(target.min(shown.len()), moved);
    // Hidden columns keep their place after the visible ones.
    let hidden: Vec<usize> = st
        .order
        .iter()
        .copied()
        .filter(|c| !st.visible[*c])
        .collect();
    st.order = shown.into_iter().chain(hidden).collect();
}

/// Ctrl, Shift and Alt as a click had them: as the primary button went down, even when that was
/// in an earlier frame than the release (as a Windows list view takes them on the press), else
/// as they are now. A slow frame (software rendering, a loaded machine) can take the key going
/// down, the click and the key going up all at once, and the frame's own modifiers then miss the
/// key the click was made with (#1734). The press's keys are kept per window until the next
/// press: every list that reads clicks calls this in each frame it's drawn, so it sees its own
/// presses.
pub(crate) fn click_modifiers(ui: &Ui) -> egui::Modifiers {
    let id = egui::Id::unique(("list-click-press-modifiers", ui.ctx().viewport_id()));
    let held = ui.data(|d| d.get_temp::<egui::Modifiers>(id));
    let (mods, press) =
        ui.input(|i| modifiers_of_click(&i.events, i.modifiers, held, i.pointer.primary_down()));
    if let Some(press) = press {
        ui.data_mut(|d| d.insert_temp(id, press));
    }
    mods
}

/// The click's modifiers from this frame's `events`, the last press's from an earlier frame
/// (`held`) and the frame's (`now`); and the last press's in this frame, to keep.
/// - The button went up in this frame: the keys of the press that went before it.
/// - It went down in this frame (a drag about to start): that press's.
/// - Nothing this frame but the button is held (a drag starting later): the held press's.
/// - Otherwise (a key moved the selection): the keys as they are.
fn modifiers_of_click(
    events: &[egui::Event],
    now: egui::Modifiers,
    held: Option<egui::Modifiers>,
    down: bool,
) -> (egui::Modifiers, Option<egui::Modifiers>) {
    let (mut press, mut fresh, mut release) = (held, None, None);
    for e in events {
        if let egui::Event::PointerButton {
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
            ..
        } = e
        {
            if *pressed {
                press = Some(*modifiers);
                fresh = Some(*modifiers);
            } else {
                release = Some(press.unwrap_or(*modifiers));
            }
        }
    }
    let mods = release.or(fresh).or(press.filter(|_| down)).unwrap_or(now);
    (mods, fresh)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #1734: a slow frame takes Ctrl going down, the click and Ctrl going up at once: the click
    /// still has its Ctrl.
    #[test]
    fn a_click_keeps_the_keys_it_was_made_with() {
        let click = |pressed, modifiers| egui::Event::PointerButton {
            pos: Pos2::ZERO,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
        };
        let (none, ctrl, shift) = (
            egui::Modifiers::NONE,
            egui::Modifiers::COMMAND,
            egui::Modifiers::SHIFT,
        );
        let at =
            |events: &[egui::Event], now, held, down| modifiers_of_click(events, now, held, down).0;
        assert_eq!(
            at(&[click(true, ctrl), click(false, ctrl)], none, None, false),
            ctrl
        );
        // Pressed with Shift, which went up before the button: the press's.
        assert_eq!(
            at(&[click(true, shift), click(false, none)], none, None, false),
            shift
        );
        // Pressed with Ctrl in an earlier frame, the key let go before a later frame took the
        // release: still the press's.
        assert_eq!(at(&[click(false, none)], none, Some(ctrl), false), ctrl);
        // A release with no press known (the press went to another window): the release's.
        assert_eq!(at(&[click(false, shift)], none, None, false), shift);
        // A press in this frame is kept for the frame of its release.
        assert_eq!(
            modifiers_of_click(&[click(true, ctrl)], none, Some(shift), true),
            (ctrl, Some(ctrl))
        );
        // A drag that starts frames after its press: the press's.
        assert_eq!(at(&[], none, Some(ctrl), true), ctrl);
        // No click in this frame and the button up (a key moved the selection): the keys as
        // they are, whatever an old press had.
        assert_eq!(at(&[], ctrl, Some(shift), false), ctrl);
        assert_eq!(at(&[], shift, None, false), shift);
    }

    #[test]
    fn data_cells_keep_their_own_direction() {
        const FSI: char = '\u{2068}';
        const LRI: char = '\u{2066}';
        const PDI: char = '\u{2069}';
        // A file name and a description: first-strong isolates, whatever their script.
        assert_eq!(cell_text(0, "تقرير.pdf"), format!("{FSI}تقرير.pdf{PDI}"));
        assert_eq!(cell_text(0, "report.zip"), format!("{FSI}report.zip{PDI}"));
        assert_eq!(cell_text(7, "ملاحظة"), format!("{FSI}ملاحظة{PDI}"));
        // Dates read left to right.
        assert_eq!(
            cell_text(ADDED, "Oct 29 2026 20:00:00"),
            format!("{LRI}Oct 29 2026 20:00:00{PDI}")
        );
        assert_eq!(cell_text(6, "Oct 29"), format!("{LRI}Oct 29{PDI}"));
        assert_eq!(cell_text(DURATION, "02:35"), format!("{LRI}02:35{PDI}"));
        assert_eq!(
            cell_text(DURATION, "01:12:35"),
            format!("{LRI}01:12:35{PDI}")
        );
        // Interface text (a status) is laid out in the interface's direction as it is.
        assert_eq!(cell_text(3, "Complete"), "Complete");
        // A cut keeps the "..." inside the isolate: the closing mark goes, the dots follow the
        // name, not the paragraph.
        let cut: String = cell_text(0, "abcdef").chars().take(4).collect::<String>() + "...";
        assert_eq!(cut, format!("{FSI}abc..."));
    }

    fn spans(st: &ListState) -> Vec<(usize, f32, f32)> {
        let mut x = 0.0;
        st.shown()
            .into_iter()
            .map(|c| {
                let s = (c, x, x + st.widths[c] - 1.0);
                x += st.widths[c];
                s
            })
            .collect()
    }

    #[test]
    fn cjk_headers_only_widen_untouched_default_columns() {
        // Korean "Time left" needs 70 px of text at 12 px: 70 + 11 + the funnel's 14.
        let time_left = |c: usize| if c == 4 { 70.0 } else { 10.0 };
        let mut widths = DEFAULT_WIDTHS;
        widen_cjk_headers(&mut widths, &[0, 4], true, None, time_left);
        assert_eq!(widths[4], 95.0);
        assert_eq!(
            widths[0], DEFAULT_WIDTHS[0],
            "a fitting header keeps its width"
        );

        // The user dragged the column elsewhere: nothing is forced back.
        widths[4] = 120.0;
        widen_cjk_headers(&mut widths, &[4], true, None, time_left);
        assert_eq!(widths[4], 120.0);
        widths[4] = 60.0;
        widen_cjk_headers(&mut widths, &[4], true, None, time_left);
        assert_eq!(widths[4], 60.0, "a narrowed column is the user's");

        // English keeps every default width.
        let mut english = DEFAULT_WIDTHS;
        widen_cjk_headers(
            &mut english,
            &(0..COLS).collect::<Vec<_>>(),
            false,
            None,
            |_| 200.0,
        );
        assert_eq!(english, DEFAULT_WIDTHS);

        // A sorted column also needs its arrow's 14 px.
        let mut sorted = DEFAULT_WIDTHS;
        widen_cjk_headers(&mut sorted, &[4], true, Some((4, true)), time_left);
        assert_eq!(sorted[4], 109.0);

        // The queue icon and the source chip have fixed widths.
        let mut fixed = DEFAULT_WIDTHS;
        widen_cjk_headers(&mut fixed, &[1, SOURCE], true, None, |_| 200.0);
        assert_eq!(fixed[1], DEFAULT_WIDTHS[1]);
        assert_eq!(fixed[SOURCE], DEFAULT_WIDTHS[SOURCE]);
    }

    #[test]
    fn moving_a_column_right_and_left() {
        let mut st = ListState::default();
        let cols = spans(&st);
        // Drop "File Name" (slot 0) at the boundary after "Size" (x = 62 + 150 + 20 + 75 = 307).
        move_column(&mut st, &cols, 0, 308.0);
        assert_eq!(st.order[..5], [SOURCE, 1, 2, 0, 3]);
        let cols = spans(&st);
        // And to the very left.
        move_column(&mut st, &cols, 0, 1.0);
        assert_eq!(st.order[..3], [0, SOURCE, 1]);
    }

    fn row(source: &str, status: &'static str, name: &str, queued: bool) -> Row {
        let mut cells: [String; COLS] = Default::default();
        cells[0] = name.into();
        cells[SOURCE] = source.into();
        Row {
            status_group: status,
            status_icon: crate::icons::StatusIcon::Complete,
            warned: false,
            busy: false,
            icon: IconKey::Silk("page_white"),
            queue: queued.then(|| (crate::queue::QueueMark::Main, "Main".to_owned())),
            cells,
            status_whole: None,
            private: None,
            missing: false,
            rate_tip: None,
            progress: None,
        }
    }

    #[test]
    fn filters_by_values_and_text() {
        let mut st = ListState::default();
        let rows = [
            row("Web", "Complete", "Setup.EXE", false),
            row("Torrent", "Downloading", "debian.iso", true),
            row("Web", "Error", "notes.pdf", false),
        ];
        let shown = |st: &ListState| rows.iter().filter(|r| matches(st, r)).count();
        assert_eq!(shown(&st), 3);
        st.filters[SOURCE] = Some(Filter::Values(vec!["Torrent"]));
        assert_eq!(shown(&st), 1);
        st.filters[SOURCE] = None;
        st.filters[3] = Some(Filter::Values(vec!["Complete", "Error"]));
        assert_eq!(shown(&st), 2);
        st.filters[0] = Some(Filter::Text("setup".into()));
        assert_eq!(shown(&st), 1, "case-insensitive, combined with the others");
        st.filters = vec![None; COLS];
        st.filters[1] = Some(Filter::Values(vec!["In a queue"]));
        assert_eq!(shown(&st), 1);
    }

    /// The slots are fixed, so a title inserted in the middle of [`TITLES`] would name the wrong
    /// column — the screenshots caught exactly that.
    #[test]
    fn each_titles_slot_names_its_own_column() {
        assert_eq!(TITLES[0], "File Name");
        assert_eq!(TITLES[6], "Last Try Date");
        assert_eq!(TITLES[7], "Description");
        assert_eq!(TITLES[ADDED], "Added");
        assert_eq!(TITLES[SOURCE], "Source");
        assert_eq!(TITLES[UPLOAD], "Upload speed");
        assert_eq!(TITLES[SAVE_TO], "Save To");
        assert_eq!(TITLES[DURATION], "Download duration");
        assert_eq!(TITLES[PEERS], "Peers");
        assert_eq!(TITLES[RATIO], "Share ratio");
    }

    #[test]
    fn hidden_columns_keep_their_place() {
        let mut st = ListState::default();
        st.visible[1] = false; // hide "Q"
        let cols = spans(&st);
        move_column(&mut st, &cols, 7, 0.0); // Description to the front
        assert_eq!(st.order[0], 7);
        assert!(st.order.contains(&1));
        assert_eq!(st.order.len(), COLS);
    }

    #[test]
    fn set_columns_rejects_a_bad_order_and_keeps_file_name() {
        let mut st = ListState::default();
        let before = st.order.clone();
        st.set_columns(vec![0, 0, 1], [true; COLS]);
        assert_eq!(st.order, before, "bad order ignored");
        let mut order = before.clone();
        order.reverse();
        let mut vis = [true; COLS];
        vis[0] = false;
        st.set_columns(order.clone(), vis);
        assert_eq!(st.order, order);
        assert!(st.visible[0], "File Name stays");
    }

    #[test]
    fn a_layout_saved_before_save_to_gets_it_last_and_shown() {
        let mut st = ListState::default();
        st.apply(Layout {
            order: vec![SOURCE, 0, 1, 2, 3, 4, 5, UPLOAD, PEERS, RATIO, 6, ADDED, 7],
            widths: DEFAULT_WIDTHS[..SAVE_TO].to_vec(),
            visible: vec![true; SAVE_TO],
            sort: None,
            status_fits: None,
            number: None,
        });
        assert_eq!(st.order.last(), Some(&SAVE_TO));
        assert!(st.visible[SAVE_TO]);
        assert_eq!(st.widths[SAVE_TO], DEFAULT_WIDTHS[SAVE_TO]);
        assert!(!st.visible[DURATION], "Download duration starts hidden");
        assert!(!st.visible[AVG_SPEED], "Average speed starts hidden");
    }

    /// #2433: a layout saved before "Average speed" (15 slots) keeps everything it had and gets
    /// the new column after Download duration, hidden, at its default width.
    #[test]
    fn a_layout_saved_before_average_speed_gets_it_hidden_after_duration() {
        let mut st = ListState::default();
        st.apply(Layout {
            order: vec![
                SOURCE, 0, 1, 2, 3, 4, DURATION, 5, UPLOAD, PEERS, RATIO, 6, ADDED, 7, SAVE_TO,
            ],
            widths: DEFAULT_WIDTHS[..AVG_SPEED].to_vec(),
            visible: vec![true; AVG_SPEED],
            sort: Some((DURATION, true)),
            status_fits: None,
            number: None,
        });
        assert_eq!(st.order, DEFAULT_ORDER.to_vec());
        assert!(
            st.visible[DURATION],
            "the saved layout showed Download duration"
        );
        assert!(!st.visible[AVG_SPEED]);
        assert_eq!(st.widths[AVG_SPEED], DEFAULT_WIDTHS[AVG_SPEED]);
        assert_eq!(st.sort, Some((DURATION, true)));
        assert_eq!(TITLES[AVG_SPEED], "Average speed");
    }

    #[test]
    fn a_layout_saved_before_duration_preserves_user_config_and_hides_duration() {
        let mut vis = vec![true; DURATION];
        vis[PEERS] = false;
        vis[SAVE_TO] = false;
        let mut widths = DEFAULT_WIDTHS[..DURATION].to_vec();
        widths[0] = 240.0;
        widths[4] = 88.0;
        let custom_order = vec![
            0, SOURCE, 2, 1, 3, 5, 4, UPLOAD, PEERS, RATIO, 6, ADDED, 7, SAVE_TO,
        ];
        let mut st = ListState::default();
        st.apply(Layout {
            order: custom_order,
            widths,
            visible: vis,
            sort: Some((2, false)),
            status_fits: Some(false),
            number: None,
        });
        assert_eq!(
            st.order,
            [
                NUMBER, 0, SOURCE, 2, 1, 3, 5, 4, DURATION, AVG_SPEED, UPLOAD, PEERS, RATIO, 6,
                ADDED, 7, SAVE_TO
            ]
        );
        assert_eq!(st.widths[0], 240.0);
        assert_eq!(st.widths[4], 88.0);
        assert_eq!(st.widths[DURATION], DEFAULT_WIDTHS[DURATION]);
        assert!(!st.visible[PEERS], "user's hidden columns stay hidden");
        assert!(!st.visible[SAVE_TO], "user's hidden columns stay hidden");
        assert!(
            !st.visible[DURATION],
            "Download duration is hidden by default"
        );
        assert_eq!(st.sort, Some((2, false)), "user's sort stays");

        // Once the user turns Download duration on, saving and reloading keeps it shown.
        st.visible[DURATION] = true;
        let saved = st.layout();
        let mut reloaded = ListState::default();
        reloaded.apply(saved);
        assert!(reloaded.visible[DURATION]);
        reloaded.reset_columns();
        assert!(!reloaded.visible[DURATION]);
    }

    #[test]
    fn a_layout_saved_before_the_added_columns_still_loads() {
        let old = Layout {
            order: vec![0, 2, 1, 3, 4, 5, 6, 7],
            widths: vec![200.0, 20.0, 75.0, 65.0, 75.0, 95.0, 65.0, 300.0],
            visible: vec![true; 8],
            sort: Some((2, false)),
            status_fits: None,
            number: None,
        };
        let mut st = ListState::default();
        st.apply(old);
        // Source first, Download duration after Time left, the three torrent columns after
        // Transfer rate, Added after Last Try Date.
        assert_eq!(
            st.order,
            [
                NUMBER, SOURCE, 0, 2, 1, 3, 4, DURATION, AVG_SPEED, 5, UPLOAD, PEERS, RATIO, 6,
                ADDED, 7, SAVE_TO
            ]
        );
        assert_eq!(st.widths[0], 200.0, "the saved widths stay");
        assert_eq!(st.widths[ADDED], DEFAULT_WIDTHS[ADDED]);
        assert!(st.visible[ADDED]);
        assert!(st.visible[SOURCE]);
        assert!(!st.visible[DURATION]);
        // A layout saved before they existed gets their defaults, shown.
        assert_eq!(st.widths[UPLOAD], DEFAULT_WIDTHS[UPLOAD]);
        assert_eq!(st.widths[PEERS], DEFAULT_WIDTHS[PEERS]);
        assert_eq!(st.widths[RATIO], DEFAULT_WIDTHS[RATIO]);
        assert!(st.visible[UPLOAD] && st.visible[PEERS] && st.visible[RATIO]);
        assert_eq!(st.sort, Some((2, false)));
    }

    /// #736: a list saved with Status at IDM's 65 px (never resized) gets the wider default;
    /// a width someone chose stays.
    #[test]
    fn status_at_the_old_default_widens() {
        let saved = |status: f32| Layout {
            order: DEFAULT_ORDER.to_vec(),
            widths: vec![
                150.0, 20.0, 75.0, status, 75.0, 95.0, 65.0, 200.0, 145.0, 62.0, 64.0, 92.0, 100.0,
            ],
            visible: vec![true; COLS],
            sort: None,
            status_fits: None,
            number: None,
        };
        let mut st = ListState::default();
        st.apply(saved(65.0));
        assert_eq!(st.widths[STATUS], DEFAULT_WIDTHS[STATUS]);
        assert!(st.status_fits, "and it follows the font from now on");
        assert_eq!(st.layout().status_fits, Some(true));
        // Last Try Date's 65 px is its own default, not Status's.
        assert_eq!(st.widths[6], 65.0);
        for chosen in [80.0, 64.0, 200.0] {
            let mut st = ListState::default();
            st.apply(saved(chosen));
            assert_eq!(st.widths[STATUS], chosen);
            assert!(!st.status_fits);
        }
        // Saved since: the layout says whether Status keeps its default, whatever its width.
        let mut st = ListState::default();
        st.apply(Layout {
            status_fits: Some(false),
            ..saved(65.0)
        });
        assert_eq!(st.widths[STATUS], 65.0, "chosen, if at IDM's width");
        let mut st = ListState::default();
        st.apply(Layout {
            status_fits: Some(true),
            ..saved(163.0)
        });
        assert!(st.status_fits);
        assert_eq!(st.widths[STATUS], 163.0, "as fitted where it was saved");
        // A layout saved before #736 has no such field.
        let old: Layout = serde_json::from_str(
            r#"{"order":[0,1,2,3,4,5,6,7],"widths":[200,20,75,65,75,95,65,300],
                "visible":[true,true,true,true,true,true,true,true],"sort":null}"#,
        )
        .unwrap();
        assert_eq!(old.status_fits, None);
        // Columns as they first were: Status fits again.
        let mut st = ListState::default();
        st.apply(saved(80.0));
        st.reset_columns();
        assert!(st.status_fits);
    }

    /// #736: Status's default is 148 px (#2008: 132 and its icon), or what the font needs
    /// where that is more.
    #[test]
    fn status_width_grows_with_the_font() {
        let texts = finishing_texts("de", "100\u{a0}%");
        assert!(texts.iter().any(|t| t.contains("100\u{a0}%")));
        assert!(texts.iter().any(|t| t.contains("...")));
        // As narrow as no text: the default.
        assert_eq!(status_width("de", "100 %", |_| 0.0), DEFAULT_WIDTHS[STATUS]);
        // A wide font: the widest text, its padding, whole pixels.
        let wide = |s: &str| s.chars().count() as f32 * 7.3;
        let widest = texts.iter().map(|t| wide(t)).fold(0.0, f32::max);
        // After the status icon (#2008).
        assert_eq!(
            status_width("de", "100\u{a0}%", wide),
            (widest + CELL_PAD + STATUS_ICON).ceil()
        );
    }

    /// #357: a layout saved between "Source" and the torrent columns gets them in the same
    /// place, and a layout that names a column twice is still ignored.
    #[test]
    fn a_layout_saved_before_the_torrent_columns_gets_them() {
        let old = Layout {
            order: vec![SOURCE, 0, 1, 2, 3, 4, 5, 6, ADDED, 7],
            widths: vec![
                62.0, 150.0, 20.0, 75.0, 65.0, 75.0, 95.0, 65.0, 125.0, 300.0,
            ],
            visible: vec![true; 10],
            sort: None,
            status_fits: None,
            number: None,
        };
        let mut st = ListState::default();
        st.apply(old);
        assert_eq!(
            st.order,
            [
                NUMBER, SOURCE, 0, 1, 2, 3, 4, DURATION, AVG_SPEED, 5, UPLOAD, PEERS, RATIO, 6,
                ADDED, 7, SAVE_TO
            ]
        );
        assert!(st.widths[UPLOAD] > 0.0 && st.widths[PEERS] > 0.0 && st.widths[RATIO] > 0.0);
        // None of the torrent columns were in that layout, so all three get their defaults.
        assert_eq!(st.widths[UPLOAD], DEFAULT_WIDTHS[UPLOAD]);
        assert!(!st.visible[DURATION]);
        // A layout that names one column twice (and so misses another) is ignored whole.
        let bad = Layout {
            order: vec![SOURCE, 0, 1, 2, 3, 4, 5, 6, ADDED, 7, PEERS, PEERS],
            widths: vec![62.0; 12],
            visible: vec![true; 12],
            sort: None,
            status_fits: None,
            number: None,
        };
        let mut st = ListState::default();
        st.apply(bad);
        assert_eq!(st.order, DEFAULT_ORDER.to_vec(), "the default stands");
    }

    /// A layout saved by 0.5.2 (12 slots: Peers at 10, Share ratio at 11, sorted by Peers) must
    /// keep meaning what it meant: Peers is still Peers, with its own width and its sort. Upload
    /// speed takes the new, free slot and gets its default.
    #[test]
    fn a_layout_saved_by_052_keeps_peers_as_peers() {
        let old = Layout {
            order: vec![SOURCE, 0, 1, 2, 3, 4, 5, PEERS, RATIO, 6, ADDED, 7],
            widths: vec![
                150.0, 20.0, 75.0, 65.0, 75.0, 95.0, 65.0, 300.0, 145.0, 62.0, 64.0, 92.0,
            ],
            visible: vec![true; 12],
            sort: Some((PEERS, true)),
            status_fits: None,
            number: None,
        };
        let mut st = ListState::default();
        st.apply(old);
        assert_eq!(
            st.order,
            [
                NUMBER, SOURCE, 0, 1, 2, 3, 4, DURATION, AVG_SPEED, 5, UPLOAD, PEERS, RATIO, 6,
                ADDED, 7, SAVE_TO
            ]
        );
        assert_eq!(
            st.widths[PEERS], 64.0,
            "Peers keeps the width 0.5.2 saved for it"
        );
        assert_eq!(st.widths[RATIO], 92.0, "Share ratio keeps its own");
        assert_eq!(
            st.widths[UPLOAD], DEFAULT_WIDTHS[UPLOAD],
            "the new slot gets its default"
        );
        assert_eq!(
            st.sort,
            Some((PEERS, true)),
            "a list sorted by Peers is still sorted by Peers"
        );
        assert_eq!(st.widths[SOURCE], 62.0, "the saved widths stay");
        assert_eq!(st.widths[ADDED], 145.0);
    }

    /// #1190: the download list and its rows take a screen reader's focus (a row's focus selects
    /// it and gives the list the keys, its Select selects it), the keys move the selection, and
    /// while the list has the keys its focused row is what the reader says has the focus.
    #[test]
    fn the_download_list_takes_and_tells_the_focus() {
        use crate::chrome::{IconKey, ShellIcons};
        use egui::accesskit::{Action, ActionRequest, NodeId, Role, TreeId, TreeUpdate};
        let ctx = egui::Context::default();
        let mut defs = egui::FontDefinitions::default();
        winui::install_fonts(&mut defs, None);
        ctx.set_fonts(defs);
        ctx.enable_accesskit();
        let rows: Vec<Row> = (0..3)
            .map(|i| Row {
                status_group: "Complete",
                status_icon: crate::icons::StatusIcon::Complete,
                warned: false,
                busy: false,
                icon: IconKey::Silk("page_white"),
                queue: None,
                cells: std::array::from_fn(|c| match c {
                    0 => format!("file-{i}.zip"),
                    2 => "1.00  MB".to_owned(),
                    STATUS if i == 2 => "1.25  MB".to_owned(),
                    STATUS => "Complete".to_owned(),
                    _ => String::new(),
                }),
                status_whole: None,
                private: None,
                missing: false,
                rate_tip: None,
                progress: None,
            })
            .collect();
        let mut icons = ShellIcons;
        let mut pass = |st: &mut ListState, focus: Option<usize>, events: Vec<egui::Event>| {
            let mut selected = vec![false; rows.len()];
            if let Some(f) = focus {
                selected[f] = true;
            }
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 400.0))),
                events,
                ..Default::default()
            };
            let mut r = ListResponse::default();
            let mut out = ctx.run_ui(input, |ui| {
                let outer = Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(860.0, 300.0));
                r = show(ui, outer, st, &rows, &selected, focus, &mut icons, &|_| {
                    String::new()
                });
                crate::chrome::tell_screen_readers(ui.ctx());
            });
            out.textures_delta.clear();
            let update: TreeUpdate = out
                .platform_output
                .accesskit_update
                .expect("AccessKit is on");
            (r, update)
        };
        let said = |u: &TreeUpdate| {
            let by_id: std::collections::HashMap<_, _> =
                u.nodes.iter().map(|(id, n)| (*id, n)).collect();
            let focus = by_id[&u.focus];
            let node = focus.active_descendant().map_or(focus, |d| by_id[&d]);
            (node.role(), node.label().unwrap_or_default().to_owned())
        };
        let ask = |target: NodeId, action| {
            egui::Event::AccessKitActionRequest(ActionRequest {
                action,
                target_tree: TreeId::ROOT,
                target_node: target,
                data: None,
            })
        };
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let row_id = |i: usize| egui::Id::unique(("download-row", i)).accesskit_id();
        let mut st = ListState::default();
        // The list has the keys from the start: its focused row is said. The Size column's
        // unit padding is the columns' looks; said, the size has one space (#1407).
        let (_, u) = pass(&mut st, Some(1), vec![]);
        assert_eq!(
            said(&u),
            (
                Role::ListBoxOption,
                "file-1.zip, Complete, 1.00 MB".to_owned()
            )
        );
        // A download with no known total carries its size in the status: one space there too.
        let (_, u) = pass(&mut st, Some(2), vec![]);
        assert_eq!(said(&u).1, "file-2.zip, 1.25 MB, 1.00 MB".to_owned());
        let focusable = |role| {
            u.nodes
                .iter()
                .filter(|(_, n)| n.role() == role)
                .map(|(_, n)| n.supports_action(Action::Focus) && n.supports_action(Action::Click))
                .collect::<Vec<_>>()
        };
        assert_eq!(focusable(Role::ListBoxOption), [true, true, true]);
        assert!(
            u.nodes
                .iter()
                .any(|(_, n)| n.role() == Role::ListBox && n.supports_action(Action::Focus))
        );
        // The keys move the selection (Down, Home, End).
        assert_eq!(
            pass(&mut st, Some(1), vec![key(egui::Key::ArrowDown)])
                .0
                .pick,
            Some(Pick::Only(2))
        );
        assert_eq!(
            pass(&mut st, Some(1), vec![key(egui::Key::Home)]).0.pick,
            Some(Pick::Only(0))
        );
        assert_eq!(
            pass(&mut st, Some(0), vec![key(egui::Key::End)]).0.pick,
            Some(Pick::Only(2))
        );
        // Enter opens the focused row.
        assert_eq!(
            pass(&mut st, Some(2), vec![key(egui::Key::Enter)]).0.enter,
            Some(2)
        );
        // The keys elsewhere (the tree, the toolbar): the list says nothing, and its keys do
        // nothing.
        st.set_keys(false);
        let (r, u) = pass(&mut st, Some(1), vec![key(egui::Key::ArrowDown)]);
        assert_eq!(r.pick, None);
        assert_ne!(said(&u).0, Role::ListBoxOption);
        // A screen reader's focus on a row: selected, and the list has the keys again.
        let (r, _) = pass(&mut st, Some(1), vec![ask(row_id(2), Action::Focus)]);
        assert_eq!(r.pick, Some(Pick::Only(2)));
        assert!(st.has_keys());
        // Its Select (a click) selects without taking the keys.
        st.set_keys(false);
        let (r, _) = pass(&mut st, Some(2), vec![ask(row_id(0), Action::Click)]);
        assert_eq!(r.pick, Some(Pick::Only(0)));
        assert!(!st.has_keys());
        // Its focus on the list: the list takes the keys.
        let list = egui::Id::unique("download-list").accesskit_id();
        pass(&mut st, Some(0), vec![ask(list, Action::Focus)]);
        assert!(st.has_keys());
    }

    /// A list of 10,000 rows makes only the rows it draws in a frame (#2726), and those a screen
    /// reader reaches when one is on: never every row. Scrolled to its end, it draws the last.
    #[test]
    fn a_long_list_makes_only_the_rows_it_draws() {
        use crate::chrome::{IconKey, ShellIcons};
        use std::cell::RefCell;
        struct Counted {
            made: RefCell<Vec<usize>>,
        }
        impl Rows for Counted {
            fn len(&self) -> usize {
                10_000
            }
            fn row(&self, i: usize) -> Row {
                self.made.borrow_mut().push(i);
                Row {
                    status_group: "Complete",
                    status_icon: crate::icons::StatusIcon::Complete,
                    warned: false,
                    busy: false,
                    icon: IconKey::Silk("page_white"),
                    queue: None,
                    cells: std::array::from_fn(|c| match c {
                        0 => format!("file-{i:05}.zip"),
                        STATUS => "Complete".to_owned(),
                        _ => String::new(),
                    }),
                    status_whole: None,
                    private: None,
                    missing: false,
                    rate_tip: None,
                    progress: None,
                }
            }
            fn name(&self, i: usize) -> std::borrow::Cow<'_, str> {
                format!("file-{i:05}.zip").into()
            }
        }
        for reader in [false, true] {
            let ctx = egui::Context::default();
            let mut defs = egui::FontDefinitions::default();
            winui::install_fonts(&mut defs, None);
            ctx.set_fonts(defs);
            if reader {
                ctx.enable_accesskit();
            }
            let rows = Counted {
                made: RefCell::new(Vec::new()),
            };
            let selected = vec![false; rows.len()];
            let mut st = ListState::default();
            let mut icons = ShellIcons;
            let mut visible = 0..0;
            for scroll in [0.0, f32::MAX] {
                st.scroll = scroll;
                rows.made.borrow_mut().clear();
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 400.0))),
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| {
                    let outer = Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(860.0, 300.0));
                    let r = show(
                        ui,
                        outer,
                        &mut st,
                        &rows,
                        &selected,
                        None,
                        &mut icons,
                        &|_| String::new(),
                    );
                    visible = r.visible_rows;
                });
                out.textures_delta.clear();
                let made = rows.made.borrow();
                let most = if reader {
                    winui::A11Y_ROWS + visible.len()
                } else {
                    visible.len()
                };
                assert!(!visible.is_empty(), "reader {reader}: no rows drawn");
                assert!(
                    made.len() <= most,
                    "reader {reader}: {} rows made for {} drawn",
                    made.len(),
                    visible.len()
                );
                assert!(visible.clone().all(|i| made.contains(&i)), "{visible:?}");
            }
            assert_eq!(
                visible.end, 10_000,
                "scrolled to the end, the last row shows"
            );
        }
    }

    /// A layout as 0.6.1 saved it: 16 columns, moved, resized, hidden and sorted.
    fn saved_by_061() -> Layout {
        let mut widths = DEFAULT_WIDTHS[..NUMBER].to_vec();
        widths[0] = 240.0;
        let mut visible = vec![true; NUMBER];
        visible[PEERS] = false;
        Layout {
            order: vec![
                0, SOURCE, 2, 1, 3, 4, DURATION, AVG_SPEED, 5, UPLOAD, PEERS, RATIO, 6, ADDED, 7,
                SAVE_TO,
            ],
            widths,
            visible,
            sort: Some((2, false)),
            status_fits: Some(true),
            number: None,
        }
    }

    /// A list saved by 0.6.1 keeps everything it had; No. comes first in it, hidden.
    #[test]
    fn a_layout_saved_by_061_keeps_its_columns_and_gets_no_hidden() {
        let old = saved_by_061();
        let mut st = ListState::default();
        st.apply(old.clone());
        assert_eq!(st.order[0], NUMBER);
        assert_eq!(st.order[1..], old.order);
        assert_eq!(st.widths[..NUMBER], old.widths);
        assert_eq!(st.visible[..NUMBER], old.visible);
        assert!(!st.visible[NUMBER], "off until someone turns it on");
        assert_eq!(st.widths[NUMBER], DEFAULT_WIDTHS[NUMBER]);
        assert_eq!(st.sort, old.sort);
    }

    /// 0.6.1 throws a saved layout away unless it names its 16 columns, each once: a layout saved
    /// now passes that wherever No. stands, and comes back here as it was.
    #[test]
    fn a_layout_saved_now_opens_in_061_and_comes_back_whole() {
        for at in [0, 1, 7, COLS - 1] {
            for on in [false, true] {
                let mut st = ListState::default();
                st.apply(saved_by_061());
                st.order.retain(|c| *c != NUMBER);
                st.order.insert(at, NUMBER);
                st.visible[NUMBER] = on;
                st.widths[NUMBER] = 77.0;
                let json = serde_json::to_string(&st.layout()).unwrap();

                // What 0.6.1 reads: the fields it knows, and its own check of the order.
                #[derive(serde::Deserialize)]
                struct Layout061 {
                    order: Vec<usize>,
                    widths: Vec<f32>,
                    visible: Vec<bool>,
                    sort: Option<(usize, bool)>,
                    status_fits: Option<bool>,
                }
                let then: Layout061 = serde_json::from_str(&json).unwrap();
                let was = saved_by_061();
                assert_eq!(then.order, was.order, "No. at {at}");
                assert_eq!(then.widths, was.widths);
                assert_eq!(then.visible, was.visible);
                assert_eq!(then.sort, was.sort);
                assert_eq!(then.status_fits, was.status_fits);

                let mut back = ListState::default();
                back.apply(serde_json::from_str(&json).unwrap());
                assert_eq!(back.order, st.order);
                assert_eq!(back.widths, st.widths);
                assert_eq!(back.visible, st.visible);
            }
        }
    }

    /// No. shows each row's place, from 1 at the top, in a list of 10,000 too, and only for the
    /// rows on screen. A click on its title doesn't sort, and it has no filter to open; File
    /// Name's title beside it has both.
    #[test]
    fn no_counts_the_rows_and_takes_no_sort_or_filter() {
        let rows: Vec<Row> = (0..10_000)
            .map(|i| row("Web", "Complete", &format!("file-{i:05}.zip"), false))
            .collect();
        let mut st = ListState::default();
        st.set_columns(st.order.clone(), {
            let mut v = [false; COLS];
            v[NUMBER] = true;
            v
        });
        let screen = test_draw::Screen::new();
        let (_, drawn) = screen.list_frame(&mut st, &rows, vec![]);
        assert!(drawn.len() > 5, "{drawn:?}");
        for (i, (number, name)) in drawn.iter().enumerate() {
            assert_eq!(number, &(i + 1).to_string());
            assert_eq!(name, &format!("file-{i:05}.zip"));
        }
        st.scroll = f32::MAX;
        let (_, drawn) = screen.list_frame(&mut st, &rows, vec![]);
        assert_eq!(
            drawn.last(),
            Some(&("10000".to_owned(), "file-09999.zip".to_owned()))
        );

        // The titles: No.'s middle and its funnel's place, then File Name's.
        let (w, y) = (st.widths[NUMBER], 12.0 + header_h() / 2.0);
        for x in [12.0 + w / 2.0, 12.0 + w - 9.0] {
            let r = screen.click(&mut st, &rows, pos2(x, y));
            assert!(!r.sort_changed, "No. at {x}");
            assert_eq!(st.sort, None);
            assert!(st.filter_open.is_none(), "No. at {x}");
        }
        let r = screen.click(&mut st, &rows, pos2(12.0 + w + 40.0, y));
        assert!(r.sort_changed);
        assert_eq!(st.sort, Some((0, true)));
        // A saved sort by it is not taken either.
        st.apply(Layout {
            sort: Some((NUMBER, true)),
            ..st.layout()
        });
        assert_eq!(st.sort, None);
    }
}

/// The list drawn without a window, for tests of what it shows.
#[cfg(test)]
pub(crate) mod test_draw {
    use super::*;

    pub(crate) struct Screen(egui::Context);

    impl Screen {
        pub(crate) fn new() -> Self {
            let ctx = egui::Context::default();
            let mut defs = egui::FontDefinitions::default();
            winui::install_fonts(&mut defs, None);
            ctx.set_fonts(defs);
            Screen(ctx)
        }

        /// One frame of the list: its answer, and each row's No. and File Name as drawn, from
        /// the top (No. before File Name, no other column shown).
        pub(crate) fn list_frame(
            &self,
            st: &mut ListState,
            rows: &dyn Rows,
            events: Vec<egui::Event>,
        ) -> (ListResponse, Vec<(String, String)>) {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 400.0))),
                events,
                ..Default::default()
            };
            let mut r = ListResponse::default();
            let selected = vec![false; rows.len()];
            let mut out = self.0.run_ui(input, |ui| {
                let outer = Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(860.0, 300.0));
                r = show(
                    ui,
                    outer,
                    st,
                    rows,
                    &selected,
                    None,
                    &mut ShellIcons,
                    &|_| String::new(),
                );
            });
            out.textures_delta.clear();
            let body = r.body.unwrap();
            let mut texts: Vec<(i32, f32, String)> = Vec::new();
            for s in &out.shapes {
                if let egui::Shape::Text(t) = &s.shape
                    && body.contains(t.pos)
                {
                    let text = t.galley.text();
                    let text = text.trim_matches(|c| ('\u{2066}'..='\u{2069}').contains(&c));
                    let line = ((t.pos.y - body.top()) / row_h()).floor() as i32;
                    texts.push((line, t.pos.x, text.to_owned()));
                }
            }
            texts.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
            let drawn = texts
                .chunk_by(|a, b| a.0 == b.0)
                .map(|line| match line {
                    [number, name] => (number.2.clone(), name.2.clone()),
                    other => (String::new(), format!("{other:?}")),
                })
                .collect();
            (r, drawn)
        }

        /// A click at `at`: the answer of the frame the button came up in.
        pub(crate) fn click(&self, st: &mut ListState, rows: &dyn Rows, at: Pos2) -> ListResponse {
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            self.list_frame(st, rows, vec![egui::Event::PointerMoved(at)]);
            self.list_frame(st, rows, vec![button(true)]);
            self.list_frame(st, rows, vec![button(false)]).0
        }
    }
}
