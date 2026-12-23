//! Tasks → Download video from a page… (M9, ours: IDM's video panel is fed by its browser
//! module, which comes with M8). Paste a page, look it up with yt-dlp, pick a quality, choose
//! where it goes. yt-dlp is installed (verified, D-011) from here on first use, and ffmpeg (the
//! LGPL build) when the best qualities need merging. It follows the app's mode, like Add torrent.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use egui::{Pos2, Ui, pos2};
use mdm_tools::declared::Declared;
use mdm_tools::resolve::{Choice, Looked, SoundLanguage, SubChoice, Video};
use mdm_tools::video::{ALL_UPLOADERS, Container, InfoSlot, Preloaded, Subs};

use crate::dialogs::Outcome;
use crate::model::Category;
use crate::winui::{self, ButtonKind, r, text};

type Slot<T> = Arc<Mutex<Option<Result<T, String>>>>;

/// What Download Now or Later adds: a video, or a playlist's (#69). Both boxed: each is large,
/// and they differ in size.
pub enum VideoOut {
    One(Box<VideoAdd>),
    Many(Box<crate::playlistdlg::PlaylistAdd>),
}

/// What OK adds.
pub struct VideoAdd {
    pub page: url::Url,
    pub selector: String,
    pub dest: PathBuf,
    /// The category it is listed under: Music for a sound-only choice (#611), else Video.
    pub category: Category,
    pub size: Option<u64>,
    pub start_now: bool,
    /// What the browser's request for the page carried (its button), for yt-dlp to ask the
    /// same; none for an address typed or edited here.
    pub context: mdm_ipc::Command,
    /// The subtitles to save with it (#68; none for a sound-only choice).
    pub subs: Subs,
    /// The Subtitles choice to remember for the next video (settings.video_subs); none when
    /// the page had no subtitles to choose from (the last real choice stays).
    pub remember: Option<Subs>,
    /// A lookup from the browser's quality menu or this window, for the download's first run
    /// (videolookup.rs and the dialog's Helpers refresh).
    pub preloaded: Option<mdm_tools::video::Preloaded>,
    /// The user typed the file name (#1102): kept as typed; else it is the page's title, which
    /// is shortened to fit the path limits.
    pub named: bool,
    /// The video's length (whole seconds) as looked up, for the duplicate check
    /// ([`whole_seconds`], `model::VideoSpec::duration`).
    pub duration: Option<u32>,
    /// Only this part of it (#1662); none for the whole video.
    pub part: Option<mdm_tools::part::Part>,
    /// The file it is saved in (#2667): MKV only for a video with ffmpeg ([`container_for`]).
    pub container: Container,
}

/// A looked-up length (`resolve::Video::duration`, seconds) as a video download keeps it: whole
/// seconds; none under a second, or not a number.
pub fn whole_seconds(length: Option<f64>) -> Option<u32> {
    length
        .filter(|s| s.is_finite() && *s >= 1.0 && *s < f64::from(u32::MAX))
        .map(|s| s.round() as u32)
}

/// A helper change can alter only a selector's fallback after its exact format ID. Keep that
/// exact choice when the ID and the visible stream it describes are still the same.
fn same_refreshed_choice(old: &Choice, new: &Choice) -> bool {
    old.selector == new.selector
        || (old.selector.split('/').next() == new.selector.split('/').next()
            && old.height == new.height
            && old.fps == new.fps
            && old.codec == new.codec
            && old.range == new.range
            && mdm_tools::resolve::is_compatible(old) == mdm_tools::resolve::is_compatible(new)
            && mdm_tools::resolve::is_audio(old) == mdm_tools::resolve::is_audio(new)
            && (!mdm_tools::resolve::is_audio(old) || old.ext == new.ext))
}

fn refreshed_choice_index(old: &Choice, choices: &[Choice]) -> Option<usize> {
    choices
        .iter()
        .position(|choice| choice.selector == old.selector)
        .or_else(|| {
            choices
                .iter()
                .position(|choice| same_refreshed_choice(old, choice))
        })
}

/// Which helper is being installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    YtDlp,
    Ffmpeg,
    /// The JavaScript runtime YouTube needs (#1448, #1470): MDM's own Node.js (#1570).
    JsRuntime,
    /// Windows 7: Microsoft's update the yt-dlp built for Windows 7 needs (winupdate.rs), not a
    /// helper: its button asks, then installs it with Windows' own installer.
    WindowsUpdate,
}

impl Tool {
    /// The program's name, in messages.
    fn name(self) -> &'static str {
        match self {
            Tool::YtDlp => "yt-dlp",
            Tool::Ffmpeg => "ffmpeg",
            Tool::JsRuntime => "Node.js",
            Tool::WindowsUpdate => "Windows",
        }
    }
}

pub struct VideoDialog {
    /// Send to (#2141): the paired MDMs' names (the app sets them each frame). A video goes as
    /// its file: downloaded here, then handed over.
    pub peers: Vec<String>,
    /// The MDM picked in Send to, by its place in `peers`.
    pub send_to: Option<usize>,
    page: String,
    /// The browser's request context for `page` as it came (VideoAdd::context).
    context: mdm_ipc::Command,
    from_browser: String,
    /// Save to.
    folder: String,
    /// The Video and Music categories' folders MDM puts in Save to (#611): Music's while a
    /// sound-only choice is chosen, as long as Save to holds one of them (a folder typed or
    /// picked stays). No Music folder: the Music category was deleted, all goes as video.
    video_dir: String,
    music_dir: Option<String>,
    /// Save to was last set for a sound-only choice.
    sound: bool,
    name: String,
    lookup: Option<Slot<(Looked, Option<Declared>)>>,
    /// A browser hover lookup reused when this dialog opens.
    shared: Option<crate::videolookup::Shared>,
    /// yt-dlp's answer to the last Look up, as it gave it, for the download chosen from it
    /// (#2201): its first run starts from it instead of reading the page again
    /// (`mdm_tools::video::Preloaded`, as the browser's quality menu does).
    info: Option<InfoSlot>,
    /// The video the page looked up declares its own (#1076): what the download is added with
    /// (its address, the page as its Referer), while the address is still the one looked up.
    declared: Option<Declared>,
    /// The yt-dlp and the browser's context the look-up ran with (a list is listed with them).
    looking: Option<(PathBuf, mdm_tools::proc::FromBrowser)>,
    /// The page is a playlist or a channel: its videos (#69).
    list: Option<crate::playlistdlg::PlaylistView>,
    /// Adding that many was answered Yes: Download Now (true) or Later goes ahead.
    confirmed: Option<bool>,
    install: Option<(Tool, Slot<mdm_tools::Installed>)>,
    /// How far the helper installing has come (its bytes and its size), shown on the phone.
    install_progress: Arc<mdm_tools::update::Progress>,
    /// The helper whose install failed last: the phone's page offers Try again for it.
    install_failed: Option<Tool>,
    /// The helpers found, from the shared status read beside the window (helperstatus.rs);
    /// None while it is first being read ("Checking helpers...").
    tools: Option<Tools>,
    /// The status's ticket `tools` came from (None: set by a test, kept as set).
    tools_seen: Option<u64>,
    /// The ask a newer status must answer before it is taken (an install that ended, Helpers
    /// closed): until then `tools` stays None.
    tools_wanted: u64,
    /// The address the choices were looked up for (an edited one needs Look up again).
    looked_up: String,
    video: Option<(Video, Vec<Choice>)>,
    preloaded: Option<mdm_tools::video::Preloaded>,
    chosen: usize,
    /// The user picked a quality; automatic defaults may move when helpers change.
    quality_explicit: bool,
    /// First choice shown (the list scrolls by whole rows).
    /// The choices list's scroll and selection.
    rows: winui::RowList,
    error: Option<String>,
    /// The error is yt-dlp's look-up finding no format for want of a JavaScript runtime
    /// (#3108, `mdm_tools::proc::runtime_missing_failure`): the runtime is offered with it.
    runtime_failed: bool,
    /// The error is yt-dlp's look-up failing with words that usually mean yt-dlp is out of date
    /// (#2973, #2731, `mdm_tools::autoupdate::outdated`): when MDM ran the system's copy (which
    /// MDM never updates automatically), MDM's own copy is offered with it.
    outdated_failed: bool,
    focused: bool,
    /// Download Now (true) or Later, once chosen.
    start_now: Option<bool>,
    /// Look the page up as soon as yt-dlp is there (opened from Add URL).
    auto_look: bool,
    /// Asking to create a missing folder.
    asking: crate::dialogs::FolderGate<()>,
    /// Helpers...: where yt-dlp and ffmpeg come from (#51).
    helpers: Option<crate::helpers::Programs>,
    /// The looked-up video's subtitle languages (#68) and the one chosen in the Subtitles list
    /// (0: none, then "All the uploader's" when offered, then `subs` in order).
    subs: Vec<SubChoice>,
    sub_pick: usize,
    /// Subtitles only (#2731) was chosen when the choice was last followed
    /// ([`Self::follow_subtitles_only`]), and the Subtitles list's choice from before it picked
    /// a language by itself, with the one it picked: restored when a video is chosen again, if
    /// the list still holds what MDM picked (a language changed by hand stays).
    subs_only_was: bool,
    subs_before_only: Option<(usize, usize)>,
    /// Put the subtitles into the video rather than beside it.
    embed: bool,
    /// Embed chapters (#827; settings.video_chapters).
    chapters: bool,
    /// Split into chapters (settings.video_split_chapters).
    split_chapters: bool,
    /// Split into chapters has a row of its own under Embed chapters (its caption doesn't fit
    /// beside it in this language): measured as the row is drawn.
    split_wraps: bool,
    /// The video's thumbnail as the cover of a sound alone (#1962; settings.video_cover).
    cover: bool,
    /// The file a video goes into (#2667; settings.video_container): MP4 or MKV, beside File
    /// name (a playlist's Quality).
    container: Container,
    /// The file name template a playlist's videos are named with (#2653;
    /// settings.playlist_name_template): handed to the list when one is looked up.
    playlist_template: String,
    /// The languages the looked-up video's sound comes in (#1961; none for one language) and
    /// the one its choices are in.
    sound_langs: Vec<SoundLanguage>,
    sound_pick: usize,
    /// The last video's choice (settings.video_subs), applied to each video looked up.
    pref: Subs,
    /// The clipboard's page address, read off the window's thread (#661).
    clip: crate::clipboard::Prefill,
    /// Part (#1662): only from one time to another, as typed, cut quickly at the keyframes or
    /// exactly.
    part_on: bool,
    part_from: String,
    part_to: String,
    part_exact: bool,
    /// From the browser's quality menu: Part ticked, From where the player was (seconds), for
    /// the video looked up.
    part_at: Option<u32>,
    /// The file name MDM last gave (the choice's, with the part's words): File name follows the
    /// choice and the part while it still holds it.
    auto_name: String,
    /// The file name an automation request gave, without its type (the MCP server's
    /// add_download, #3163): File name is this instead of the video's title, and its type
    /// follows the choice as the title's would.
    given_stem: Option<String>,
    /// Drawn in a phone's layout (set each frame): the qualities are a sheet over the page.
    phone: bool,
    /// On a phone: the qualities' sheet is open ([`Self::quality_sheet`]), over the page's
    /// options; opened by a look-up, closed by Back, back to the page as it was.
    qualities: bool,
    /// The sheet's list was brought to the choice made, once for each video.
    sheet_scrolled: bool,
    /// On a phone: the video's thumbnail, the look-up it was fetched for, and its fetch.
    thumb: Option<egui::TextureHandle>,
    thumb_for: String,
    thumb_slot: Option<Slot<egui::ColorImage>>,
    /// On a phone: the page built from phonekit's parts (videophone.rs), its dialogs and the
    /// site being signed in to.
    phone_ui: phonepage::PhoneUi,
    /// How much taller than its least the user made the window (#2848), set each frame: the
    /// list of choices (or of a playlist's videos) takes it, the rows under it go lower.
    grown: f32,
    /// The window as the user last left it, for its next opening (settings.video_size, #2848):
    /// its client's width and how much taller than its least it was, in the layout's points.
    /// Kept as the height it gains, not as a height: its least changes with the rows a video or
    /// a playlist shows (Sound, Split into chapters'), which the next opening may not have.
    size: [f32; 2],
}

// The phone's Download video page, built from phonekit's parts.
#[path = "videophone.rs"]
mod phonepage;

/// How much lower than before Part (#1662) the rows under Subtitles are: its two lines.
const PART_ROWS: f32 = 52.0;

/// The top of the window's bottom row of buttons (Helpers..., Download Now, Later, Cancel),
/// under Embed chapters (and Split into chapters, when it has a row of its own:
/// [`VideoDialog::split_row`]).
const BUTTONS_Y: f32 = 389.0 + PART_ROWS;

/// The window's least width on the desktop (it opens at it).
const LEAST_W: f32 = 500.0;

/// The window's width: the desktop's, as wide as the user made it (#2848), or on a phone
/// (phone.rs) the page's: the address, the list and the fields take what it leaves.
fn width(ctx: &egui::Context) -> f32 {
    let now = ctx
        .data(|d| d.get_temp::<f32>(width_key()))
        .unwrap_or(LEAST_W)
        .max(LEAST_W);
    crate::app::phone::layout_width(ctx, now)
}

/// The box a long error scrolls in, inside the empty list `list` (#2848), its words from `x`
/// (after the error's mark) to 8 px before the list's edge, the first line's baseline 18 px
/// under its top: where they were when the list cut them off ([`winui::scroll_paragraph`] keeps
/// 6 px before the words and puts the first baseline 16 px under the box's top).
fn error_area(list: egui::Rect, x: f32) -> egui::Rect {
    egui::Rect::from_min_max(
        pos2(x - 6.0, list.top() + 2.0),
        pos2(list.right() - 2.0, list.bottom() - 1.0),
    )
}

/// Where the window's width now is kept, for [`width`]: set by each pass of the window.
fn width_key() -> egui::Id {
    egui::Id::unique("video-page-width")
}

/// On a phone (phone.rs), how much taller the window is for its big buttons: Download Now on
/// its own row, Later and Cancel, then Helpers..., where the desktop has one row.
fn phone_buttons_extra(ctx: &egui::Context) -> f32 {
    if crate::app::phone::active(ctx) {
        3.0 * crate::app::phone::BUTTON_H + 2.0 * 8.0 - 21.0
    } else {
        0.0
    }
}

/// The desktop's bottom row at the right: Download Now's, Later's and Cancel's (x, width), each
/// as wide as its label in this language (#172), at [`VideoDialog::buttons_y`].
fn bottom_buttons(p: &egui::Painter, ctx: &egui::Context) -> [(f32, f32); 3] {
    let [now, later, cancel] = winui::buttons_to_right(
        p,
        width(ctx) - 11.0,
        8.0,
        &[("Download Now", 105.0), ("Later", 73.0), ("Cancel", 73.0)],
        160.0,
    )[..] else {
        unreachable!("three buttons")
    };
    [now, later, cancel]
}

/// The row Split into chapters takes under Embed chapters when the two captions don't fit
/// side by side in the interface's language: the window grows by it.
const SPLIT_ROW: f32 = 19.0;

/// The cover's row (#1962), under Embed chapters (and Split into chapters).
const COVER_ROW: f32 = 19.0;

/// A playlist's Subtitles row (#2670), under its File names and their preview line: the rows
/// under it go lower and the window grows by it.
const SUBS_ROW: f32 = 31.0;

/// The Sound row (#1961) under File name, for a video whose sound comes in several languages:
/// the rows under it go that much lower, and the window grows by it.
const SOUND_ROW: f32 = 31.0;

/// The line under a playlist's file name template that shows the first file's name (#2653): the
/// rows under it go that much lower, and the window grows by it.
const PREVIEW_ROW: f32 = 20.0;

/// What is installed in the tools folder: (folder, yt-dlp, ffmpeg, MDM's own Node.js).
type Tools = (
    Option<PathBuf>,
    Option<mdm_tools::Installed>,
    Option<mdm_tools::Installed>,
    Option<mdm_tools::Installed>,
);

/// The helpers as the shared status found them (helperstatus.rs: read beside the window, #2728).
fn tools_of(s: &crate::helperstatus::Status) -> Tools {
    (
        s.dir.clone(),
        s.found.ytdlp.clone(),
        s.found.ffmpeg.clone(),
        s.found.node.clone(),
    )
}

impl VideoDialog {
    /// Opened from the menu: a video page's address on the clipboard is taken (read off the
    /// window's thread, put in the box on the frame it comes).
    pub fn new(folder: PathBuf) -> Self {
        VideoDialog {
            clip: crate::clipboard::Prefill::ask(),
            ..Self::blank(folder)
        }
    }

    /// The clipboard's text as the page, when it is a web address and the box is still empty
    /// (nothing typed meanwhile).
    fn fill_from_clipboard(&mut self, clip: &str) {
        let clip = clip.trim();
        if self.page.is_empty()
            && url::Url::parse(clip).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
        {
            self.page = clip.to_owned();
        }
    }

    /// No address yet, saving into `folder` (the Video category's).
    fn blank(folder: PathBuf) -> Self {
        let folder = folder.display().to_string();
        VideoDialog {
            peers: Vec::new(),
            send_to: None,
            page: String::new(),
            context: Default::default(),
            from_browser: String::new(),
            video_dir: folder.clone(),
            music_dir: None,
            sound: false,
            folder,
            name: String::new(),
            lookup: None,
            shared: None,
            info: None,
            declared: None,
            looking: None,
            list: None,
            confirmed: None,
            install: None,
            install_progress: Default::default(),
            install_failed: None,
            tools: None,
            tools_seen: None,
            tools_wanted: 0,
            looked_up: String::new(),
            video: None,
            preloaded: None,
            chosen: 0,
            quality_explicit: false,
            rows: Default::default(),
            error: None,
            runtime_failed: false,
            outdated_failed: false,
            focused: false,
            start_now: None,
            auto_look: false,
            asking: Default::default(),
            helpers: None,
            subs: Vec::new(),
            sub_pick: 0,
            subs_only_was: false,
            subs_before_only: None,
            embed: false,
            chapters: true,
            split_chapters: false,
            split_wraps: false,
            cover: true,
            container: Container::Mp4,
            playlist_template: mdm_tools::playlist::TEMPLATE.into(),
            sound_langs: Vec::new(),
            sound_pick: 0,
            pref: Subs::default(),
            clip: Default::default(),
            part_on: false,
            part_from: String::new(),
            part_to: String::new(),
            part_exact: false,
            part_at: None,
            auto_name: String::new(),
            given_stem: None,
            phone: false,
            qualities: false,
            sheet_scrolled: false,
            thumb: None,
            thumb_for: String::new(),
            thumb_slot: None,
            phone_ui: Default::default(),
            grown: 0.0,
            size: [LEAST_W, 0.0],
        }
    }

    /// The window as the user last left it (settings.video_size, #2848): its client's width and
    /// the height it gained over its least; none: its least.
    pub fn with_size(mut self, size: Option<[u32; 2]>) -> Self {
        if let Some([w, extra]) = size {
            self.size = [(w as f32).max(LEAST_W), extra as f32];
        }
        self
    }

    /// The window's size to keep for its next opening ([`Self::with_size`]).
    pub fn size(&self) -> [u32; 2] {
        self.size.map(|v| v.max(0.0).round() as u32)
    }

    /// Embed chapters ticked or not (settings.video_chapters, #827).
    pub fn with_chapters(mut self, on: bool) -> Self {
        self.chapters = on;
        self
    }

    /// Split into chapters ticked or not (settings.video_split_chapters).
    pub fn with_split_chapters(mut self, on: bool) -> Self {
        self.split_chapters = on;
        self
    }

    /// The video's thumbnail as a sound's cover ticked or not (settings.video_cover, #1962).
    pub fn with_cover(mut self, on: bool) -> Self {
        self.cover = on;
        self
    }

    /// The file videos go into (settings.video_container, #2667).
    pub fn with_container(mut self, container: Container) -> Self {
        self.container = container;
        self
    }

    /// The file type chosen for a video, for the settings (`video_container`, #2667).
    pub fn container(&self) -> Container {
        self.container
    }

    /// A playlist's videos named with `template` (settings.playlist_name_template, #2653).
    pub fn with_playlist_template(mut self, template: &str) -> Self {
        self.playlist_template = template.to_owned();
        self
    }

    /// The playlist's file name template as the window has it, for the settings (none: no
    /// playlist).
    pub fn playlist_template(&self) -> Option<&str> {
        self.list.as_ref().map(|l| l.template())
    }

    /// Offer `pref` (the last video's subtitles, settings.video_subs) for the videos looked up.
    pub fn with_subs(mut self, pref: Subs) -> Self {
        self.embed = pref.embed;
        self.pref = pref;
        self
    }

    /// Save to switches to `dir`, the Music category's folder, while a sound-only choice is
    /// chosen (#611); None (the Music category was deleted): sound goes as video does.
    pub fn with_music_folder(mut self, dir: Option<PathBuf>) -> Self {
        self.music_dir = dir.map(|d| d.display().to_string());
        self
    }

    /// Save to and File name as an automation request gave them (the MCP server's add_download,
    /// #3163). The folder replaces the Video category's in Save to, and stays there for a
    /// sound-only choice, as a folder picked does. The name's stem names the file for whichever
    /// quality is chosen; a video or sound type at its end gives way to the choice's.
    pub fn with_given(mut self, folder: Option<&str>, name: Option<&str>) -> Self {
        if let Some(folder) = folder.map(str::trim).filter(|f| !f.is_empty()) {
            self.folder = folder.to_owned();
        }
        // A blank name is none: `sanitize` would make one up.
        self.given_stem = name.filter(|n| !n.trim().is_empty()).map(given_stem);
        self
    }

    #[cfg(test)]
    pub(crate) fn test_page(&self) -> &str {
        &self.page
    }

    /// Nothing asked in it yet: opened from the menu, with no address in it.
    pub(crate) fn is_empty(&self) -> bool {
        self.page.trim().is_empty() && self.lookup.is_none()
    }

    /// Whether it asks about the video that `page`, handed over with `context`, names.
    pub(crate) fn is_for(&self, page: &str, context: &mdm_ipc::Command) -> bool {
        self.page.trim() == page_context(page, context.clone()).0
    }

    /// Opened for `page` (Add URL was given a video's page, or the browser's button was
    /// clicked with `context`): looks it up at once.
    pub fn for_page(folder: PathBuf, page: &str, context: mdm_ipc::Command) -> Self {
        let (page, context) = page_context(page, context);
        // The browser's "Download a part from here..." (#1662): Part ticked, From there.
        let part_at = context.video_part_from;
        VideoDialog {
            page: page.clone(),
            from_browser: page,
            context,
            auto_look: true,
            part_at,
            ..Self::blank(folder)
        }
    }

    /// Shares a recent browser lookup for this page and request context.
    pub fn with_shared_lookup(
        mut self,
        shared: Option<(crate::videolookup::Shared, InfoSlot)>,
    ) -> Self {
        let Some((found, info)) = shared else {
            return self;
        };
        enum State {
            Looking,
            Video(Video),
            Retry,
        }
        let state = {
            let found = found.lock().unwrap_or_else(|e| e.into_inner());
            match &*found {
                crate::videolookup::Found::Looking => State::Looking,
                crate::videolookup::Found::Video(video, _) => State::Video(video.clone()),
                crate::videolookup::Found::List
                | crate::videolookup::Found::Failed(_)
                | crate::videolookup::Found::NotLooked(..) => State::Retry,
            }
        };
        match state {
            State::Looking => {
                self.info = Some(info);
                self.auto_look = false;
                self.looked_up = self.page.clone();
                self.shared = Some(found);
            }
            State::Video(video) => {
                self.info = Some(info);
                self.auto_look = false;
                self.looked_up = self.page.clone();
                self.set_video(video);
            }
            State::Retry => {}
        }
        self
    }

    /// What the window is busy with, for a status line (#2201): the video tool installed on
    /// its first use, or the page being looked up; None when it waits for the user.
    #[allow(dead_code)]
    pub fn stage(&self) -> Option<crate::model::Stage> {
        if self.install.is_some() {
            Some(crate::model::Stage::InstallingTool)
        } else if self.lookup.is_some() || self.shared.is_some() {
            Some(crate::model::Stage::GettingVideo)
        } else {
            None
        }
    }

    /// The browser's context, while the address is still the one it came with.
    fn context(&self) -> mdm_ipc::Command {
        if self.page.trim() == self.from_browser {
            self.context.clone()
        } else {
            mdm_ipc::Command::default()
        }
    }

    /// The choices for a looked-up video: merged qualities when ffmpeg is there.
    fn set_video(&mut self, v: Video) {
        // While the helpers are still being looked for: none merged yet, the choices made again
        // when they come (`follow_tools`).
        let merge = self.tools.as_ref().is_some_and(|t| t.2.is_some());
        self.set_video_with_merge(v, merge);
    }

    /// Refresh an existing lookup after helper state changes, retaining the user's choice and
    /// edits. A choice which disappeared is left unselected and cannot be added.
    fn refresh_video(&mut self) {
        let Some((v, old_choices)) = self.video.take() else {
            return;
        };
        let selected = self
            .quality_explicit
            .then(|| old_choices.get(self.chosen).cloned())
            .flatten();
        let name = self.name.clone();
        let auto_name = self.auto_name.clone();
        let name_is_auto = !auto_name.is_empty() && name == auto_name;
        let folder = self.folder.clone();
        let sound = self.sound;
        let part_on = self.part_on;
        let part_from = self.part_from.clone();
        let part_to = self.part_to.clone();
        let part_exact = self.part_exact;
        let selected_subs = self.chosen_subs();
        let subs_only = (self.subs_only_was, self.subs_before_only);
        self.set_video(v);
        if !name_is_auto {
            self.name = name;
            self.auto_name = auto_name;
        }
        self.folder = folder;
        self.sound = sound;
        self.part_on = part_on;
        self.part_from = part_from;
        self.part_to = part_to;
        self.part_exact = part_exact;
        self.sub_pick = pick_for(&self.subs, &selected_subs);
        self.embed = selected_subs.embed;
        (self.subs_only_was, self.subs_before_only) = subs_only;

        let offered = selected.as_ref().and_then(|selected| {
            self.video
                .as_ref()
                .and_then(|(_, choices)| refreshed_choice_index(selected, choices))
        });
        let merge = self.tools.as_ref().is_some_and(|t| t.2.is_some());
        if let Some(index) = offered {
            self.chosen = index;
            self.rows.selected = Some(index);
            self.rows.show_row(index, 8);
            // The cache is valid only for the same page and exact selector. A helper refresh
            // may change the available qualities, but cannot make a different cached stream safe.
            let selected_selector = self
                .video
                .as_ref()
                .and_then(|(_, choices)| choices.get(index))
                .map(|choice| choice.selector.as_str());
            if self
                .preloaded
                .as_ref()
                .is_some_and(|p| Some(p.selector.as_str()) != selected_selector || p.merge != merge)
            {
                self.preloaded = None;
            }
        } else if self.quality_explicit {
            self.chosen = self.video.as_ref().map_or(0, |(_, choices)| choices.len());
            self.rows.selected = None;
            self.preloaded = None;
            self.error = Some(
                crate::i18n::t(
                    "The selected quality is no longer available. Choose another quality.",
                )
                .into(),
            );
        } else {
            self.rows.selected = Some(self.chosen);
            self.preloaded = None;
        }
        if name_is_auto
            && self
                .video
                .as_ref()
                .is_some_and(|(_, choices)| choices.get(self.chosen).is_some())
        {
            self.name_from_choice();
        }
    }

    fn set_video_with_merge(&mut self, mut v: Video, merge: bool) {
        crate::videolookup::merge_external_subs(&mut v, &self.context.external_subs);
        // No page reader for this site: the page's own title rather than a hash (#345).
        if self.page.trim() == self.from_browser
            && let Some(title) = page_title(&self.context, &v, &self.page)
        {
            v.title = title.to_owned();
        }
        // Its sound's languages (#1961): the one Options prefers when it has it, else the
        // original; a language chosen here for an earlier look-up of it stays.
        let langs = mdm_tools::resolve::sound_languages(&v);
        let kept = self
            .sound_langs
            .get(self.sound_pick)
            .and_then(|l| langs.iter().position(|n| n.code == l.code));
        let preferred = crate::settings::sound_language()
            .and_then(|p| mdm_tools::resolve::pick_language(&langs, &p))
            .and_then(|l| langs.iter().position(|n| n.code == l.code));
        self.sound_pick = kept.or(preferred).unwrap_or(0);
        self.sound_langs = langs;
        // With Subtitles only last when the page has subtitles (#2542).
        let choices = mdm_tools::resolve::with_lines_alone(
            mdm_tools::resolve::choices_in(&v, merge, self.sound_code()),
            &v,
        );
        // The best, as `video-get` takes it by default (#1240); on a phone, 1080p or less in
        // H.264 when there is one ([`phone_default`]).
        self.chosen = if self.phone {
            phone_default(&choices, &v.formats)
        } else {
            mdm_tools::resolve::pick(&choices, None).map_or(0, |p| p.index)
        };
        self.sheet_scrolled = false;
        self.rows = Default::default();
        self.runtime_failed = false;
        self.outdated_failed = false;
        self.error = choices
            .is_empty()
            .then(|| crate::i18n::t("No video this can download on that page").into());
        self.subs = mdm_tools::resolve::sub_choices(&v, crate::i18n::code());
        self.sub_pick = pick_for(&self.subs, &self.pref);
        self.subs_only_was = false;
        self.subs_before_only = None;
        // Part's times (#1662): the whole video, From where the browser's player was when asked.
        let length = mdm_tools::part::length(v.duration);
        let hours = length.is_some_and(|l| l >= 3600);
        let at = self.part_at.take();
        self.part_from =
            mdm_tools::part::clock(at.unwrap_or(0).min(length.unwrap_or(u32::MAX)), hours);
        self.part_to = length.map_or_else(String::new, |l| mdm_tools::part::clock(l, hours));
        if at.is_some() && length.is_some() {
            self.part_on = true;
        }
        self.video = Some((v, choices));
        self.name_from_choice();
    }

    /// Seed the configured dialog with a browser choice already resolved by its lookup.
    /// The cached lookup remains attached only while its original page and selector are chosen.
    pub fn with_lookup(mut self, add: VideoAdd, video: Video) -> Option<Self> {
        let preloaded = add.preloaded?;
        if add.selector != preloaded.selector {
            return None;
        }
        self.page = add.page.to_string();
        self.looked_up = self.page.clone();
        self.from_browser = self.page.clone();
        self.context = add.context;
        self.auto_look = false;
        self.quality_explicit = true;
        self.set_video_with_merge(video, preloaded.merge);
        let (_, choices) = self.video.as_ref()?;
        self.chosen = choices
            .iter()
            .position(|choice| choice.selector == add.selector)?;
        // Subtitles only from the browser's video button (#2731): the language it asked for.
        if mdm_tools::resolve::subtitles_only(&add.selector) && !add.subs.langs.is_empty() {
            self.sub_pick = pick_for(&self.subs, &add.subs);
        }
        self.rows.selected = Some(self.chosen);
        self.rows.show_row(self.chosen, 8);
        self.name_from_choice();
        self.folder = add.dest.parent()?.display().to_string();
        self.preloaded = Some(preloaded);
        Some(self)
    }

    /// The sound language chosen (#1961), when the video has several.
    fn sound_code(&self) -> Option<&str> {
        self.sound_langs
            .get(self.sound_pick)
            .map(|l| l.code.as_str())
    }

    /// Another sound language chosen (#1961): the choices again in it, the same line chosen
    /// (its label, `1080p MP4 · AV1`) when it has one, else the best.
    fn choose_sound(&mut self, pick: usize) {
        if pick == self.sound_pick || pick >= self.sound_langs.len() {
            return;
        }
        self.sound_pick = pick;
        let merge = self.tools.as_ref().is_some_and(|t| t.2.is_some());
        let Some((v, choices)) = self.video.take() else {
            return;
        };
        let was = choices.get(self.chosen).map(|c| c.label.clone());
        let again = mdm_tools::resolve::with_lines_alone(
            mdm_tools::resolve::choices_in(&v, merge, self.sound_code()),
            &v,
        );
        self.chosen = was
            .and_then(|l| again.iter().position(|c| c.label == l))
            .or_else(|| mdm_tools::resolve::pick(&again, None).map(|p| p.index))
            .unwrap_or(0);
        self.rows.show_row(self.chosen, 8);
        self.video = Some((v, again));
        self.name_from_choice();
    }

    /// How much lower the rows under File name are, and how much taller the window: the Sound
    /// row's (#1961) while the video's sound comes in several languages.
    fn sound_row(&self) -> f32 {
        if self.list.is_none() && self.video.is_some() && self.sound_langs.len() > 1 {
            SOUND_ROW
        } else {
            0.0
        }
    }

    /// How much lower the rows under Subtitles (a playlist's File names) are, and how much
    /// taller the window: the Sound row's, or the line under a playlist's template (#2653).
    fn lower_rows(&self) -> f32 {
        let preview = if self.list.is_some() {
            PREVIEW_ROW + SUBS_ROW
        } else {
            0.0
        };
        self.sound_row() + preview
    }

    /// ffmpeg is there, as the helpers were last read: it merges, converts, cuts and moves.
    fn has_ffmpeg(&self) -> bool {
        self.tools.as_ref().is_some_and(|t| t.2.is_some())
    }

    /// The file choice `c` goes into (#2667): the one chosen, for a video with ffmpeg.
    fn container_of(&self, c: &Choice) -> Container {
        container_for(c, self.container, self.has_ffmpeg())
    }

    /// Subtitles only is chosen (#2542): the subtitles saved as files, no video.
    fn subtitles_only(&self) -> bool {
        self.list.is_none()
            && self
                .video
                .as_ref()
                .and_then(|(_, c)| c.get(self.chosen))
                .is_some_and(|c| mdm_tools::resolve::subtitles_only(&c.selector))
    }

    /// Thumbnail only is chosen (#3524): the video's picture saved as a file, no video.
    fn thumbnail_only(&self) -> bool {
        self.list.is_none()
            && self
                .video
                .as_ref()
                .and_then(|(_, c)| c.get(self.chosen))
                .is_some_and(|c| mdm_tools::resolve::thumbnail_only(&c.selector))
    }

    /// The choice downloads no video or sound: the subtitles or the picture alone.
    fn no_video(&self) -> bool {
        self.subtitles_only() || self.thumbnail_only()
    }

    /// Why Download Now is greyed while Thumbnail only is chosen for a video whose page names no
    /// picture (#3524), in English (`why_disabled` translates it).
    fn thumbnail_problem(&self) -> Option<&'static str> {
        (self.thumbnail_only() && !self.video.as_ref().is_some_and(|(v, _)| v.thumbnail))
            // i18n: why Download Now is greyed in Download video: "Thumbnail only" is chosen (the picture the site shows for the video), and the site has none
            .then_some(crate::i18n::mark(
                "The site gives no thumbnail for this video",
            ))
    }

    /// Why Download Now is greyed while Subtitles only is chosen without subtitles (#2542), in
    /// English (`why_disabled` translates it).
    fn subtitles_problem(&self) -> Option<&'static str> {
        (self.subtitles_only() && self.chosen_subs().langs.is_empty())
            // i18n: why Download Now is greyed in Download video: "Subtitles only" is chosen, and no subtitles are chosen in the Subtitles list
            .then_some(crate::i18n::mark("Choose the subtitles to save"))
    }

    /// The part as typed (#1662): none while Part isn't ticked; why it can't be, else.
    pub fn part(&self) -> Result<Option<mdm_tools::part::Part>, mdm_tools::part::Problem> {
        if !self.part_on || self.list.is_some() || self.no_video() {
            return Ok(None);
        }
        let duration = self.video.as_ref().and_then(|(v, _)| v.duration);
        mdm_tools::part::Part::checked(&self.part_from, &self.part_to, self.part_exact, duration)
            .map(Some)
    }

    /// Part (#1662) ticked with these times and cut (`/show video-part`: its screenshots).
    pub fn show_part(&mut self, from: &str, to: &str, exact: bool) {
        self.part_on = true;
        self.part_from = from.into();
        self.part_to = to.into();
        self.part_exact = exact;
        self.name_from_choice();
    }

    /// "All the uploader's" is in the Subtitles list: for a video whose uploader gave two
    /// languages or more, and always for a playlist (#2670), whose videos aren't looked up.
    fn offers_all(&self) -> bool {
        self.list.is_some() || all_offered(&self.subs)
    }

    /// A playlist was listed (#2670): its Subtitles list, the last video's choice picked.
    fn list_listed(&mut self) {
        self.subs = playlist_subs(&self.pref, crate::i18n::code());
        self.sub_pick = pick_in(&self.subs, &self.pref, true);
        self.embed = self.pref.embed;
    }

    /// The Subtitles list's choice as yt-dlp is asked for it.
    fn chosen_subs(&self) -> Subs {
        subs_at(&self.subs, self.sub_pick, self.embed, self.offers_all())
    }

    /// A looked-up video with subtitles in four languages, without yt-dlp or the network
    /// (`/show video-subs`: the window's check in every language, its screenshots).
    pub fn show_sample(&mut self) {
        // Its 4K in AV1 and VP9, HDR and SDR, each its own line (#755); 720p sized only
        // about (#801).
        const SAMPLE: &str = r#"{"title": "A conference talk about download managers, recorded in Lisbon",
            "duration": 1830, "language": "en", "thumbnail": "https://video.example/talk.jpg", "formats": [
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "quality": 3, "tbr": 129.5, "filesize": 29600000},
            {"format_id": "251", "ext": "webm", "vcodec": "none", "acodec": "opus", "quality": 3, "tbr": 121.8, "filesize": 27900000},
            {"format_id": "18", "ext": "mp4", "height": 360, "fps": 30, "vcodec": "avc1.42001E", "acodec": "mp4a.40.2", "filesize": 61000000},
            {"format_id": "701", "ext": "mp4", "height": 2160, "fps": 60, "vcodec": "av01.0.13M.10", "acodec": "none", "dynamic_range": "HDR10", "filesize": 1951000000},
            {"format_id": "337", "ext": "webm", "height": 2160, "fps": 60, "vcodec": "vp09.02.51.10", "acodec": "none", "dynamic_range": "HDR10", "filesize": 2248000000},
            {"format_id": "315", "ext": "webm", "height": 2160, "fps": 60, "vcodec": "vp9", "acodec": "none", "dynamic_range": "SDR", "filesize": 1870000000},
            {"format_id": "299", "ext": "mp4", "height": 1080, "fps": 60, "vcodec": "avc1.64002A", "acodec": "none", "dynamic_range": "SDR", "filesize": 412000000},
            {"format_id": "136", "ext": "mp4", "height": 720, "fps": 30, "vcodec": "avc1.4D401F", "acodec": "none", "dynamic_range": "SDR", "filesize_approx": 201000000}],
            "subtitles": {"de": [{"name": "German"}], "pt-PT": [{"name": "Portuguese (Portugal)"}],
                "ar": [{"name": "Arabic"}]},
            "automatic_captions": {"en-orig": [{"name": "English (Original)"}], "en": [{"name": "English"}]}}"#;
        if let Some(v) = mdm_tools::resolve::parse(SAMPLE.as_bytes()) {
            self.page = "https://video.example/talk".into();
            self.looked_up = self.page.clone();
            self.auto_look = false;
            self.set_video(v);
        }
    }

    /// The phone's quality sheet open over the page (`/show video-qualities`, its screenshots):
    /// over the sample video ([`Self::show_sample`]), or while a look-up that never answers
    /// waits (`loading`: its skeleton), as a phone (`phone`) or the desktop's preview of one
    /// lays it out.
    pub fn show_qualities(&mut self, phone: bool, loading: bool) {
        self.phone = phone;
        if loading {
            self.page = "https://video.example/talk".into();
            self.looked_up = self.page.clone();
            self.auto_look = false;
            self.lookup = Some(Arc::new(Mutex::new(None)));
        } else {
            self.show_sample();
        }
        self.qualities = phone;
    }

    /// A looked-up video whose sound comes in four languages (#1961: YouTube's dubbed tracks),
    /// without yt-dlp or the network (`/show video-dubbed`, its screenshots; `:<choice>` picks a
    /// choice as `/show video-subs:<choice>` does).
    pub fn show_sample_dubbed(&mut self) {
        const SAMPLE: &str = r#"{"title": "A conference talk about download managers, recorded in Lisbon",
            "duration": 1830, "language": "en", "formats": [
            {"format_id": "251-0", "ext": "webm", "vcodec": "none", "acodec": "opus", "language": "en", "language_preference": 10, "tbr": 121.8, "filesize": 27900000},
            {"format_id": "251-1", "ext": "webm", "vcodec": "none", "acodec": "opus", "language": "de", "language_preference": -1, "tbr": 124.1, "filesize": 28400000},
            {"format_id": "251-2", "ext": "webm", "vcodec": "none", "acodec": "opus", "language": "ar", "language_preference": -1, "tbr": 122.6, "filesize": 28100000},
            {"format_id": "251-3", "ext": "webm", "vcodec": "none", "acodec": "opus", "language": "es", "language_preference": -1, "tbr": 125.0, "filesize": 28600000},
            {"format_id": "140-0", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "language": "en", "language_preference": 10, "tbr": 129.5, "filesize": 29600000},
            {"format_id": "140-1", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "language": "de", "language_preference": -1, "tbr": 129.5, "filesize": 29600000},
            {"format_id": "140-2", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "language": "ar", "language_preference": -1, "tbr": 129.5, "filesize": 29600000},
            {"format_id": "140-3", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "language": "es", "language_preference": -1, "tbr": 129.5, "filesize": 29600000},
            {"format_id": "18", "ext": "mp4", "height": 360, "fps": 30, "vcodec": "avc1.42001E", "acodec": "mp4a.40.2", "language": "en", "filesize": 61000000},
            {"format_id": "134", "ext": "mp4", "height": 360, "fps": 30, "vcodec": "avc1.4D401E", "acodec": "none", "filesize": 31000000},
            {"format_id": "701", "ext": "mp4", "height": 2160, "fps": 60, "vcodec": "av01.0.13M.10", "acodec": "none", "dynamic_range": "HDR10", "filesize": 1951000000},
            {"format_id": "299", "ext": "mp4", "height": 1080, "fps": 60, "vcodec": "avc1.64002A", "acodec": "none", "filesize": 412000000},
            {"format_id": "136", "ext": "mp4", "height": 720, "fps": 30, "vcodec": "avc1.4D401F", "acodec": "none", "filesize": 201000000}],
            "subtitles": {"de": [{"name": "German"}]}}"#;
        if let Some(v) = mdm_tools::resolve::parse(SAMPLE.as_bytes()) {
            self.page = "https://video.example/talk".into();
            self.looked_up = self.page.clone();
            self.auto_look = false;
            self.set_video(v);
        }
    }

    /// The sound language at `code` chosen (`/show video-dubbed:de`), as its list does.
    pub fn pick_sound(&mut self, code: &str) {
        if let Some(i) = self.sound_langs.iter().position(|l| l.code == code) {
            self.choose_sound(i);
        }
    }

    /// A page like YouTube's when yt-dlp has no JavaScript runtime (#351): videos and sound
    /// apart, nothing carrying both (`/show video-adaptive`); `runtime_said`: yt-dlp said why
    /// (#852, `/show video-adaptive:runtime`).
    pub fn show_sample_adaptive(&mut self, runtime_said: bool) {
        const SAMPLE: &str = r#"{"title": "A conference talk about download managers, recorded in Lisbon",
            "duration": 1830, "language": "en", "formats": [
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "filesize": 29000000},
            {"format_id": "137", "ext": "mp4", "height": 1080, "vcodec": "avc1", "acodec": "none", "filesize": 412000000},
            {"format_id": "136", "ext": "mp4", "height": 720, "vcodec": "avc1", "acodec": "none", "filesize": 201000000}]}"#;
        if let Some(mut v) = mdm_tools::resolve::parse(SAMPLE.as_bytes()) {
            v.needs_js_runtime = runtime_said;
            self.page = "https://video.example/talk".into();
            self.looked_up = self.page.clone();
            self.auto_look = false;
            self.set_video(v);
        }
    }

    /// A listed playlist, as [`crate::playlistdlg::PlaylistView::sample`] makes it, its quality
    /// the one at position `pick` (`/show video-playlist:7`).
    pub fn show_sample_list(&mut self, pick: &str) {
        self.page = "https://video.example/playlist".into();
        self.looked_up = self.page.clone();
        self.auto_look = false;
        self.list = Some(
            crate::playlistdlg::PlaylistView::sample(pick).with_template(&self.playlist_template),
        );
        self.list_listed();
    }

    /// The sample's choice whose label starts with `prefix` (any case), chosen and scrolled into
    /// view (`/show video-subs:flac`: a screenshot of a choice below the list's first rows;
    /// `video-subs:most`, the most compatible one, #1439).
    pub fn pick(&mut self, prefix: &str) {
        let prefix = prefix.to_lowercase();
        let found = self.video.as_ref().and_then(|(_, choices)| {
            choices.iter().position(|c| {
                let label = c.label.to_lowercase();
                label.starts_with(&prefix)
                    || label
                        .strip_prefix("audio only ")
                        .is_some_and(|l| l.starts_with(&prefix))
            })
        });
        if let Some(i) = found {
            self.chosen = i;
            self.quality_explicit = true;
            // The list shows 8 rows.
            self.rows.show_row(i, 8);
            self.name_from_choice();
        }
    }

    /// Each frame: the helpers as the shared status has them now (helperstatus.rs), taken when a
    /// newer copy is in; the window's first frame asks for one when the latest is old. The
    /// choices are made again when ffmpeg came or went (the merged qualities). No file call.
    fn follow_tools(&mut self) {
        // A test's own helpers stay as it set them.
        if self.tools.is_some() && self.tools_seen.is_none() {
            return;
        }
        if self.tools_seen.is_none() && self.tools_wanted == 0 {
            crate::helperstatus::opened();
        }
        let Some(status) = crate::helperstatus::latest_after(self.tools_wanted) else {
            return;
        };
        if self.tools.is_some() && self.tools_seen == Some(status.ticket) {
            return;
        }
        // Read again after an install or Helpers: the choices are made again, as they were then.
        let again = self.tools.is_none() && self.tools_seen.is_some();
        let merged = self.tools.as_ref().is_some_and(|t| t.2.is_some());
        self.tools = Some(tools_of(&status));
        self.tools_seen = Some(status.ticket);
        if again || self.tools.as_ref().is_some_and(|t| t.2.is_some()) != merged {
            self.refresh_video();
        }
    }

    /// Helpers..., as its button does (`/show video-helpers`).
    pub fn open_helpers(&mut self) {
        if self.helpers.is_none() {
            self.helpers = Some(crate::helpers::Programs::new());
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, rt: &tokio::runtime::Handle) -> Outcome<VideoOut> {
        self.phone = crate::app::phone::active(ctx);
        self.follow_tools();
        if let Some(clip) = self.clip.take() {
            self.fill_from_clipboard(&clip);
        }
        if let Some(shared) = &self.shared {
            enum Action {
                Wait,
                Video(Video),
                Retry,
            }
            let action = match &*shared.lock().unwrap_or_else(|e| e.into_inner()) {
                crate::videolookup::Found::Looking => Action::Wait,
                crate::videolookup::Found::Video(video, _) => Action::Video(video.clone()),
                crate::videolookup::Found::List
                | crate::videolookup::Found::Failed(_)
                | crate::videolookup::Found::NotLooked(..) => Action::Retry,
            };
            match action {
                Action::Wait => ctx.request_repaint_after(std::time::Duration::from_millis(50)),
                Action::Video(video) => {
                    self.shared = None;
                    self.set_video(video);
                }
                Action::Retry => {
                    self.shared = None;
                    self.auto_look = true;
                }
            }
        }
        // Results from the background work.
        let looked = self.lookup.as_ref().and_then(|s| s.lock().unwrap().take());
        if let Some(res) = looked {
            self.lookup = None;
            self.declared = None;
            self.phone_ui.sign_in_error = matches!(&res, Err(e) if asks_sign_in(e));
            match res {
                Ok((Looked::Video(v), declared)) => {
                    self.declared = declared;
                    self.set_video(v);
                }
                Ok((Looked::List(l), _)) => {
                    if let Some((exe, browser)) = self.looking.take() {
                        self.list = Some(
                            crate::playlistdlg::PlaylistView::start(
                                &exe,
                                &self.looked_up,
                                browser,
                                l,
                            )
                            .with_template(&self.playlist_template),
                        );
                        self.list_listed();
                    }
                }
                Err(e) => self.look_up_failed(&e),
            }
        }
        let installed = self
            .install
            .as_ref()
            .and_then(|(t, s)| s.lock().unwrap().take().map(|r| (*t, r)));
        if let Some((tool, res)) = installed {
            self.install = None;
            // What is there now, read beside the window: "Checking helpers..." until it comes.
            self.tools = None;
            self.tools_wanted = crate::helperstatus::refresh();
            match res {
                Err(e) => {
                    tracing::info!("{} install failed: {e}", tool.name());
                    self.install_failed = Some(tool);
                    self.error = Some(crate::i18n::fmt(
                        // i18n: an error: {what} = a helper program (yt-dlp, ffmpeg), {error} = why
                        crate::i18n::t("{what} could not be installed: {error}"),
                        &[("what", tool.name()), ("error", &e)],
                    ));
                }
                // With a JavaScript runtime YouTube lists its qualities: the page is looked up
                // again (#1448). The same when yt-dlp is installed or switched to MDM's own copy
                // after an outdated system copy failed (#2973) for a page already typed.
                Ok(_) if tool == Tool::JsRuntime => self.auto_look = true,
                Ok(_) if tool == Tool::YtDlp => {
                    self.outdated_failed = false;
                    if !self.page.trim().is_empty() {
                        self.auto_look = true;
                    }
                }
                // With ffmpeg the qualities that need merging appear (`follow_tools`, once the
                // helpers are read again).
                Ok(_) => {}
            }
        }
        // A playlist's question before adding many (#69): Yes goes ahead in the window's frame.
        if let Some(list) = &mut self.list
            && let Some(now) = list.answer(ctx)
        {
            self.confirmed = Some(now);
            ctx.request_repaint();
        }
        self.follow_thumbnail(ctx, rt);
        let height = 422.0
            + PART_ROWS
            + self.split_row()
            + self.lower_rows()
            + COVER_ROW
            + phone_buttons_extra(ctx);
        let out = if self.phone {
            // A phone: a page of its own, built from phonekit's parts (videophone.rs).
            self.phone_page(ctx, rt)
        } else {
            // The user resizes it (#2848): a long list, or an error too long for the list's box,
            // gets the room it needs; the width goes to the address, the list and the fields.
            crate::dialogs::sizable_window(
                ctx,
                "video-page",
                "Download video from a page",
                [LEAST_W, height],
                // It opens as the user last left it (#2848), as Link grabber and the Scheduler do.
                [self.size[0], height + self.size[1]],
                false,
                winui::BG(),
                |ui, o, size| {
                    ui.ctx().data_mut(|d| d.insert_temp(width_key(), size[0]));
                    self.grown = (size[1] - height).max(0.0);
                    // Maximized, it is still left at the size it was given (as Windows restores
                    // it), as Link grabber's is.
                    if ui.ctx().input(|i| i.viewport().maximized) != Some(true) {
                        self.size = [size[0], self.grown];
                    }
                    self.body(ui, o, rt)
                },
            )
        };
        // A playlist's quality chosen, a list or a video looked up: Save to follows (#611).
        self.follow_sound();
        // Helpers... open: on Close, the helpers are read again (another program, or MDM's own).
        if let Some(h) = &mut self.helpers
            && !matches!(h.show(ctx, rt), Outcome::Open)
        {
            self.helpers = None;
            self.tools = None;
            self.tools_wanted = crate::helperstatus::refresh();
        }
        let folder = crate::dialogs::resolve_path(&self.folder);
        let out = crate::dialogs::ensure_folder(ctx, &mut self.asking, out, &folder);
        match out {
            Outcome::Open => Outcome::Open,
            Outcome::Closed => Outcome::Closed,
            Outcome::Done(()) => self.added().map_or(Outcome::Closed, Outcome::Done),
        }
    }

    /// What Download Now or Later adds: a playlist's videos, each its own download, or the
    /// video looked up (none when there is nothing to add).
    fn added(&self) -> Option<VideoOut> {
        let folder = self.save_folder();
        let start_now = self.start_now.unwrap_or(true);
        if let Some(list) = &self.list {
            let merge = self.tools.as_ref().is_some_and(|t| t.2.is_some());
            let mut add = list.add(
                &folder,
                merge,
                start_now,
                &self.context(),
                self.category(),
                self.container,
            );
            // The Subtitles row's choice for every video (#2670), none for the sound alone; put
            // into the videos with ffmpeg.
            let chosen = self.chosen_subs();
            if !list.sound_only() {
                add.subs = Subs {
                    embed: chosen.embed && merge,
                    ..chosen.clone()
                };
            }
            add.remember = Some(chosen);
            return Some(VideoOut::Many(Box::new(add)));
        }
        let (Some((_, choices)), Ok(page)) = (&self.video, url::Url::parse(self.page.trim()))
        else {
            return None;
        };
        let c = choices.get(self.chosen)?;
        let name = mdm_engine::naming::sanitize(self.name.trim());
        let part = self.part().ok()?;
        // Not the name the choice gave it (the page's title, with the part's words): the user's
        // (#1102).
        let given = file_name_in(&self.video.as_ref()?.0.title, c, self.container_of(c));
        let given = match &part {
            Some(p) => mdm_tools::part::named(&given, p),
            None => given,
        };
        let named = name != mdm_engine::naming::sanitize(given.trim());
        let duration = self.video.as_ref().and_then(|v| v.0.duration);
        let chosen = self.chosen_subs();
        // The video the page declares (#1076): its address, the page as its Referer.
        let declared = self
            .declared
            .as_ref()
            .filter(|d| self.looked_up == self.page.trim() && d.serves(&c.selector))
            .and_then(|d| Some((url::Url::parse(&d.address).ok()?, d)));
        let (page, context) = match declared {
            Some((address, d)) => (address, declared_context(&self.context(), d)),
            None => (page, self.context()),
        };
        Some(VideoOut::One(Box::new(VideoAdd {
            page,
            selector: c.selector.clone(),
            dest: folder.join(name),
            category: self.category(),
            // A part's: its share of the whole (#1662).
            size: match &part {
                Some(p) => p.estimate(c.size, duration),
                None => c.size,
            },
            start_now,
            context,
            subs: if part.is_some() {
                Subs::default()
            } else {
                let mut subs = subs_for_choice(c, &chosen);
                // An MKV holds them whatever the choice's own file is (#2667).
                if self.container_of(c) == Container::Mkv {
                    subs.embed = chosen.embed;
                }
                subs
            },
            remember: (!self.subs.is_empty()).then_some(chosen),
            // The browser's look-up for this choice (#1114), else the window's own (#2201).
            preloaded: self
                .preloaded
                .as_ref()
                .and_then(|preloaded| {
                    (self.page.trim() == self.looked_up && preloaded.selector == c.selector).then(
                        || mdm_tools::video::Preloaded {
                            slot: preloaded.slot.clone(),
                            selector: preloaded.selector.clone(),
                            label: preloaded.label.clone(),
                            merge: preloaded.merge,
                        },
                    )
                })
                .or_else(|| {
                    self.info
                        .as_ref()
                        .filter(|_| part.is_none() && self.declared.is_none())
                        .filter(|_| self.looked_up == self.page.trim())
                        .map(|slot| Preloaded {
                            slot: slot.clone(),
                            selector: c.selector.clone(),
                            label: c.label.clone(),
                            merge: self.tools.as_ref().is_some_and(|t| t.2.is_some()),
                        })
                }),
            named,
            duration: whole_seconds(duration),
            part,
            container: self.container_of(c),
        })))
    }

    /// The choice (or the playlist's quality) saves only the sound; None while there is none.
    fn sound_only(&self) -> Option<bool> {
        if let Some(list) = &self.list {
            return Some(list.sound_only());
        }
        let (_, choices) = self.video.as_ref()?;
        choices.get(self.chosen).map(mdm_tools::resolve::is_audio)
    }

    /// The category the download is listed under (#611), and whose folder "Change folder for
    /// this category on last selected" keeps: Music for a sound-only choice, else Video.
    pub fn category(&self) -> Category {
        if self.music_dir.is_some() && self.sound_only() == Some(true) {
            Category::Music
        } else {
            Category::Video
        }
    }

    /// Save to goes to the Music category's folder when the choice turns sound-only, back to
    /// Video's when it turns video again, but only while it holds the folder MDM put there: a
    /// folder the user typed or picked is theirs (#611).
    fn follow_sound(&mut self) {
        let Some(sound) = self.sound_only() else {
            return;
        };
        if sound == self.sound {
            return;
        }
        self.sound = sound;
        let Some(music) = &self.music_dir else {
            return;
        };
        let (from, to) = if sound {
            (&self.video_dir, music)
        } else {
            (music, &self.video_dir)
        };
        if crate::dialogs::resolve_path(&self.folder) == crate::dialogs::resolve_path(from) {
            self.folder = to.clone();
        }
    }

    /// The Save to folder: the one a playlist's own folder goes under, too.
    pub fn save_folder(&self) -> PathBuf {
        crate::dialogs::resolve_path(&self.folder)
    }

    /// Why File name can't be downloaded as typed, checked as it is typed: its stem, with the
    /// files saved beside it while it downloads, is past the folder's limit (#1102). None for a
    /// playlist (its names are fitted) or a name that fits.
    fn name_problem(&self) -> Option<String> {
        if self.list.is_some() || self.name.trim().is_empty() {
            return None;
        }
        let name = mdm_engine::naming::sanitize(self.name.trim());
        // The name MDM gave (the page's title) is shortened to fit when it is added; a typed
        // one is kept as typed, so it is the one checked.
        if let Some((v, choices)) = &self.video
            && let Some(c) = choices.get(self.chosen)
        {
            let given = file_name_in(&v.title, c, self.container_of(c));
            let given = match self.part() {
                Ok(Some(p)) => mdm_tools::part::named(&given, &p),
                _ => given,
            };
            if name == mdm_engine::naming::sanitize(given.trim()) {
                return None;
            }
        }
        let stem = std::path::Path::new(&name)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let dir = self.save_folder();
        if mdm_engine::naming::stem_fits(&dir, &stem) {
            return None;
        }
        let limits = mdm_engine::naming::Limits::here();
        let over = match mdm_engine::naming::stem_room(&dir) {
            Some(room) => limits.len(&stem).saturating_sub(room).max(1),
            None => limits.len(&stem),
        };
        Some(crate::i18n::fmt(
            // i18n: why Download Now is greyed in Download video (and the File name box is red): the name, with the temporary files saved beside it while it downloads, is longer than the system allows in this folder; {count} = how many characters to remove
            crate::i18n::t(
                "The file name is too long for this folder: shorten it by {count} characters",
            ),
            &[("count", &over.to_string())],
        ))
    }

    /// The file name, and Save to (#611), follow the choice, and the part's words its times
    /// (#1662).
    fn name_from_choice(&mut self) {
        if let Some((v, choices)) = &self.video
            && let Some(c) = choices.get(self.chosen)
        {
            let stem = self.given_stem.as_deref().unwrap_or(&v.title);
            self.name = file_name_in(stem, c, self.container_of(c));
            if self.error.as_deref()
                == Some(crate::i18n::t(
                    "The selected quality is no longer available. Choose another quality.",
                ))
            {
                self.error = None;
            }
            self.auto_name.clear();
            self.name_for_part();
        }
        self.follow_sound();
        self.follow_subtitles_only();
    }

    /// Subtitles only just chosen (#2731) with no subtitles chosen: a language at once
    /// ([`mdm_tools::resolve::subs_only_pick`]: the interface's, else the video's own, else the
    /// first), so Download Now takes it in one click; still changeable. A video chosen again
    /// after that: the Subtitles list back to what it was, unless the language MDM picked was
    /// changed by hand (that choice stays). Only on the change of choice, so
    /// None picked by hand while Subtitles only is chosen stays (Download Now then says why
    /// it is greyed, as for a video that has none to pick).
    fn follow_subtitles_only(&mut self) {
        let alone = self.subtitles_only();
        if alone == self.subs_only_was {
            return;
        }
        self.subs_only_was = alone;
        if !alone {
            if let Some((before, picked)) = self.subs_before_only.take()
                && self.sub_pick == picked
            {
                self.sub_pick = before;
            }
            return;
        }
        if self.sub_pick != 0 {
            return;
        }
        let spoken = self.video.as_ref().and_then(|(v, _)| v.language.as_deref());
        let Some(s) = mdm_tools::resolve::subs_only_pick(&self.subs, crate::i18n::code(), spoken)
        else {
            return;
        };
        let Some(at) = self
            .subs
            .iter()
            .position(|o| o.code == s.code && o.automatic == s.automatic)
        else {
            return;
        };
        let picked = at + 1 + usize::from(self.offers_all());
        self.subs_before_only = Some((self.sub_pick, picked));
        self.sub_pick = picked;
    }

    /// File name says the part (`Talk (1m30s-4m10s).mp4`, #1662) while it holds the name MDM
    /// gave (a name typed stays as typed): its words follow the times, and go with Part.
    fn name_for_part(&mut self) {
        if !self.auto_name.is_empty() && self.name != self.auto_name {
            return;
        }
        let bare = mdm_tools::part::unnamed(&self.name);
        let want = match self.part() {
            Ok(Some(p)) => mdm_tools::part::named(&bare, &p),
            // Times being typed: the name waits for them.
            Err(_) => return,
            Ok(None) => bare,
        };
        self.name = want.clone();
        self.auto_name = want;
    }

    /// Install a helper in the background.
    fn install(
        &mut self,
        tool: Tool,
        dir: PathBuf,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
    ) {
        let slot: Slot<mdm_tools::Installed> = Arc::new(Mutex::new(None));
        let (out, ctx) = (slot.clone(), ctx.clone());
        let net = crate::settings::own_net();
        let progress: Arc<mdm_tools::update::Progress> = Arc::default();
        self.install_progress = progress.clone();
        rt.spawn(async move {
            let p = Some(progress.as_ref());
            let res = match tool {
                Tool::YtDlp => mdm_tools::install_latest(&dir, &net, p).await,
                Tool::Ffmpeg => mdm_tools::ffmpeg::install_latest(&dir, &net, p).await,
                Tool::JsRuntime => mdm_tools::jsruntime::install_latest(&dir, &net, p).await,
                // Never installed here: its button starts winupdate.rs.
                Tool::WindowsUpdate => return,
            };
            let name = tool.name();
            // What failed and what to do (#816): wrapped in the empty list below. A phone has
            // no Options or Helpers window: what failed, and to try again (its button).
            let phone = crate::app::phone::active(&ctx);
            *out.lock().unwrap() = Some(res.map_err(|e| {
                if phone {
                    crate::i18n::fmt(
                        // i18n: the phone's Download video page: a helper's download failed; {problem} = why, in plain words
                        crate::i18n::t("{problem}. Check the phone's connection, then try again."),
                        &[("problem", &crate::errors::tools(&e))],
                    )
                } else {
                    crate::errors::tools_and_advice(&e, name)
                }
            }));
            ctx.request_repaint();
        });
        self.install = Some((tool, slot));
        self.install_failed = None;
        self.error = None;
    }

    fn body(&mut self, ui: &mut Ui, o: Pos2, rt: &tokio::runtime::Handle) -> Outcome<()> {
        let p = ui.painter().clone();
        let (dir, ytdlp, ffmpeg, _) = self.tools.clone().unwrap_or_default();
        text(
            &p,
            o.x + 11.0,
            o.y + 21.0,
            crate::i18n::t("Page address"),
            winui::TEXT(),
        );
        // Look up is as wide as its label in this language (#172); the address ends 8 px before.
        let (look_x, look_w) =
            winui::buttons_to_right(&p, width(ui.ctx()) - 11.0, 8.0, &[("Look up", 90.0)], 160.0)
                [0];
        let edit = winui::edit(
            ui,
            r(o, 11.0, 28.0, look_x - 8.0 - 11.0, 21.0),
            &mut self.page,
            true,
            false,
        );
        // Not on a phone: the keyboard it opens would cover the page (phone.rs).
        if !self.focused && !crate::app::phone::active(ui.ctx()) {
            edit.request_focus();
            self.focused = true;
        }
        let busy = self.lookup.is_some() || self.shared.is_some() || self.install.is_some();
        let page_ok =
            url::Url::parse(self.page.trim()).is_ok_and(|u| matches!(u.scheme(), "http" | "https"));
        let can_look = page_ok && !busy && ytdlp.is_some();
        let look = winui::button(
            ui,
            r(o, look_x, 28.0, look_w, 21.0),
            "Look up",
            if can_look {
                ButtonKind::Default
            } else {
                ButtonKind::Disabled
            },
            false,
            None,
        )
        .clicked()
            || (edit.has_focus()
                && can_look
                && winui::enter_pressed(ui)
                && winui::take_key(ui, egui::Key::Enter));
        // Opened for a page: look it up as soon as yt-dlp is there.
        let look = look || (can_look && std::mem::take(&mut self.auto_look));
        if look
            && can_look
            && let Some(tool) = &ytdlp
        {
            self.start_lookup(ui.ctx(), rt, tool.exe.clone());
        }
        self.status_rows(ui, o, rt, &dir, &ytdlp, &ffmpeg)
    }

    /// Looks the page's address up with yt-dlp (`exe`), in the background: a typed or pasted
    /// address too (#359), the box then showing what is looked up.
    fn start_lookup(&mut self, ctx: &egui::Context, rt: &tokio::runtime::Handle, exe: PathBuf) {
        {
            self.page = mdm_tools::pages::video_address(self.page.trim());
            // A phone: a site signed in to in MDM's browser lends its cookies (signin.rs).
            #[cfg(target_os = "android")]
            self.use_sign_in();
            let slot: Slot<(Looked, Option<Declared>)> = Arc::new(Mutex::new(None));
            let (out, exe, page, ctx, rt) = (
                slot.clone(),
                exe,
                self.page.trim().to_owned(),
                ctx.clone(),
                rt.clone(),
            );
            let browser = from_browser(&self.context());
            self.looking = Some((exe.clone(), browser.clone()));
            let info = InfoSlot::new(std::time::Instant::now());
            self.info = Some(info.clone());
            std::thread::spawn(move || {
                let res = look_up(&exe, &page, &browser, &rt, Some(&info));
                *out.lock().unwrap() = Some(res);
                ctx.request_repaint();
            });
            self.lookup = Some(slot);
            self.looked_up = self.page.trim().to_owned();
            self.quality_explicit = false;
            self.preloaded = None;
            self.video = None;
            // A phone: the qualities' sheet opens over the page, its skeleton while it waits.
            self.qualities = self.phone;
            self.thumb = None;
            self.thumb_for.clear();
            self.thumb_slot = None;
            // A list being listed stops (dropped).
            self.list = None;
            self.error = None;
            self.runtime_failed = false;
            self.outdated_failed = false;
        }
    }

    /// The window's rows under the address (its status line, the choices, the options and the
    /// buttons), drawn from `o`.
    fn status_rows(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        rt: &tokio::runtime::Handle,
        dir: &Option<PathBuf>,
        ytdlp: &Option<mdm_tools::Installed>,
        ffmpeg: &Option<mdm_tools::Installed>,
    ) -> Outcome<()> {
        let p = ui.painter().clone();
        let busy = self.lookup.is_some() || self.install.is_some();
        let (dir, ytdlp, ffmpeg) = (dir.clone(), ytdlp.clone(), ffmpeg.clone());
        // The status line: a helper missing or installing / looking up / the title.
        let line_y = o.y + 70.0;
        let installing = self.install.as_ref().map(|(t, _)| *t);
        // #852: YouTube looked up without a JavaScript runtime lists only some of its qualities
        // (on some days only the sound): said on the title's line and the one under it, with
        // the help page's section on installing one.
        let runtime_note = self.runtime_note();
        let outdated_note = self.outdated_note(&ytdlp);
        let offer = self.offer(&dir, &ytdlp, &ffmpeg);
        let install_at = offer
            .as_ref()
            .filter(|(_, label, _)| !label.is_empty() && installing.is_none())
            .map(|(_, label, _)| {
                winui::buttons_to_right(&p, width(ui.ctx()) - 11.0, 8.0, &[(label, 90.0)], 200.0)[0]
            });
        let status_right = install_at.map_or(width(ui.ctx()) - 11.0, |(x, _)| x - 9.0);
        // #351: a page whose better videos need ffmpeg says so in place of its title (still in
        // File name): YouTube without a JavaScript runtime leaves nothing but the sound to offer
        // here, and the list alone gives no reason.
        let merge_note = self
            .video
            .as_ref()
            .filter(|(v, _)| ffmpeg.is_none() && mdm_tools::resolve::needs_merging(v))
            .and(offer.as_ref())
            .filter(|(t, ..)| *t != Tool::WindowsUpdate)
            .map(|(_, _, msg)| *msg);
        if let Some(t) = installing {
            crate::torrentdlg::spinner(ui, pos2(o.x + 18.0, line_y - 4.0), 6.0);
            let msg = match t {
                Tool::YtDlp => crate::i18n::t("Downloading and verifying yt-dlp..."),
                Tool::Ffmpeg => crate::i18n::t("Downloading and verifying ffmpeg (about 7 MB)..."),
                // i18n: in Download video: MDM downloads Node.js (a program's name) and checks it against its signed checksums
                Tool::JsRuntime => {
                    crate::i18n::t("Downloading and verifying Node.js (40 to 60 MB)...")
                }
                Tool::WindowsUpdate => "",
            };
            text(&p, o.x + 31.0, line_y, msg, winui::TEXT());
        } else if self.lookup.is_some() {
            crate::torrentdlg::spinner(ui, pos2(o.x + 18.0, line_y - 4.0), 6.0);
            text(
                &p,
                o.x + 31.0,
                line_y,
                crate::i18n::t("Looking the page up..."),
                winui::TEXT(),
            );
        } else if self.list.is_some() {
            // The list draws its own (PlaylistView::middle).
        } else if runtime_note {
            let x = winui::note_mark(ui, &p, o.x + 11.0, line_y, Some(crate::icons::Mark::Fail));
            if winui::note_with_link(
                ui,
                &p,
                x,
                line_y,
                16.0,
                js_runtime_note(),
                winui::ERROR(),
                o.x + status_right,
                // i18n: link after the note that YouTube needs a JavaScript runtime: opens the help page that says how to install Node.js or Deno
                "How to install one",
                "video-runtime",
            ) {
                crate::help::open_page(JS_RUNTIME_HELP);
            }
        } else if outdated_note {
            let x = winui::note_mark(ui, &p, o.x + 11.0, line_y, Some(crate::icons::Mark::Fail));
            if winui::note_with_link(
                ui,
                &p,
                x,
                line_y,
                16.0,
                outdated_system_ytdlp_note(),
                winui::ERROR(),
                o.x + status_right,
                // i18n: link after the note that a failed video look-up used the system's yt-dlp: opens the help page that explains how MDM updates its own helpers
                "How to fix it",
                "video-outdated",
            ) {
                crate::help::open_page(HELPER_UPDATES_HELP);
            }
        } else if let Some(msg) = merge_note {
            winui::fit(
                ui,
                &p,
                o.x + 11.0,
                line_y,
                msg,
                winui::MUTED(),
                o.x + status_right,
                "video-offer",
            );
        } else if let Some((v, _)) = &self.video {
            let (rect, cut) = winui::text_fit(
                &p,
                o.x + 11.0,
                line_y,
                &v.title,
                winui::TEXT(),
                o.x + status_right,
            );
            if cut {
                winui::full_on_hover(ui, rect, "video-title", &v.title);
            }
        } else if self.tools.is_none() {
            // The helpers are being looked for, beside the window (helperstatus.rs): none is
            // said to be missing until they are known.
            winui::fit(
                ui,
                &p,
                o.x + 11.0,
                line_y,
                // i18n: Download video: MDM is still looking for its helper programs (yt-dlp, ffmpeg) on this computer; shown for a moment where a missing helper would be offered
                crate::i18n::t("Checking helpers..."),
                winui::MUTED(),
                o.x + status_right,
                "video-offer",
            );
        } else if let Some((tool, _, msg)) = offer {
            // Windows 7's update: why, or how it stands (its failure in the error colour).
            let (msg, color) = if tool == Tool::WindowsUpdate {
                let color = if crate::winupdate::failed() {
                    winui::ERROR()
                } else {
                    winui::MUTED()
                };
                (std::borrow::Cow::Owned(crate::winupdate::status()), color)
            } else {
                (std::borrow::Cow::Borrowed(msg), winui::MUTED())
            };
            winui::fit(
                ui,
                &p,
                o.x + 11.0,
                line_y,
                &msg,
                color,
                o.x + status_right,
                "video-offer",
            );
        }
        if let Some((tool, label, _)) = offer
            && let Some((x, w)) = install_at
            && winui::button(
                ui,
                r(o, x, 57.0, w, 21.0),
                label,
                if tool == Tool::WindowsUpdate && !crate::winupdate::offerable() {
                    ButtonKind::Disabled
                } else {
                    ButtonKind::Normal
                },
                false,
                None,
            )
            .clicked()
            && let Some(dir) = dir.clone()
        {
            if tool == Tool::WindowsUpdate {
                crate::winupdate::start(rt, ui.ctx());
            } else {
                self.install(tool, dir, rt, ui.ctx());
            }
        }
        // An error too long for its line, or below a two-line status note, with no choices below
        // it: read whole in their place.
        let error_in_list = self.video.is_none()
            && self.list.is_none()
            && self.error.as_ref().is_some_and(|e| {
                runtime_note || outdated_note || winui::text_width(&p, e) > (width(ui.ctx()) - 22.0)
            });
        if let Some(e) = self.error.as_ref().filter(|_| !error_in_list) {
            let x = winui::note_mark(
                ui,
                &p,
                o.x + 11.0,
                o.y + 86.0,
                Some(crate::icons::Mark::Fail),
            );
            let (rect, cut) = winui::text_fit(
                &p,
                x,
                o.y + 86.0,
                e,
                winui::ERROR(),
                o.x + (width(ui.ctx()) - 11.0),
            );
            if cut {
                winui::full_on_hover(ui, rect, "video-error", e);
            }
        } else if !runtime_note
            && self
                .video
                .as_ref()
                .and_then(|(_, c)| c.get(self.chosen))
                .is_some_and(|c| c.selector == mdm_tools::resolve::FLAC)
        {
            // The honest word on FLAC (#70): the site's sound is compressed with losses already.
            winui::fit(
                ui,
                &p,
                o.x + 11.0,
                o.y + 86.0,
                // i18n: a note in Download video while FLAC is chosen: FLAC keeps the site's (already lossy) sound exactly, it can't make it better, the file is only bigger
                crate::i18n::t(
                    "FLAC keeps the sound exactly, but it can't add quality the site's sound doesn't have: the file is only bigger.",
                ),
                winui::MUTED(),
                o.x + (width(ui.ctx()) - 11.0),
                "video-flac",
            );
        }

        // A playlist's or a channel's videos (#69), or the video's choices.
        if let Some(list) = &mut self.list {
            // The status line stops short of an Install button beside it.
            list.middle(
                ui,
                o,
                installing.is_none().then_some(status_right),
                width(ui.ctx()),
                self.grown,
            );
        } else if self.phone {
            // A phone: the qualities are a sheet over this page; here, the one chosen.
            self.phone_quality_button(ui, o, busy, error_in_list);
        } else {
            // The choices: the shared row list.
            // Taller by what the user gave the window (#2848).
            let list = r(o, 11.0, 94.0, width(ui.ctx()) - 22.0, 150.0 + self.grown);
            let mut picked = None;
            let choices = self.video.as_ref().map_or(&[][..], |(_, c)| c.as_slice());
            self.rows.selected = Some(self.chosen).filter(|c| *c < choices.len());
            // i18n: what a screen reader calls the list of a video's formats (1080p, 720p, audio only…)
            self.rows.name = crate::i18n::t("Quality");
            let ev = winui::row_list(
                ui,
                "video-choices",
                list,
                choices.len(),
                17.0,
                &mut self.rows,
                |ui, clip, i, row, look| {
                    let c = &choices[i];
                    // The icon of the file this choice gives, then the format ("2160p MP4 ·
                    // VP9 · 60 fps · HDR", left to right); its size at the trailing edge: exactly
                    // that of the streams it downloads, or "~" before an estimate (#801).
                    let file = format!("video.{}", c.ext);
                    let kind = crate::fileicons::Kind::File(&file);
                    crate::fileicons::paint_at(
                        ui,
                        clip,
                        kind,
                        pos2(row.left() + 4.0, row.top()),
                        16.0,
                    );
                    let label = choice_label(&c.label);
                    let x = row.left() + 4.0 + crate::fileicons::INDENT;
                    text(clip, x, row.top() + 12.0, &label, look.ink);
                    let (size, said) = choice_size(c);
                    // Read as the format and its size (#95: the choices were blank to a screen reader
                    // and alike to UI Automation), in the user's language, as drawn.
                    look.name = format!("{label}, {said}");
                    winui::text_right(clip, row.right() - 6.0, row.top() + 12.0, &size, look.ink);
                },
            );
            if ev.focused
                && self.rows.type_to(ui, "video-choices", choices.len(), |i| {
                    choices[i].label.clone()
                })
            {
                picked = self.rows.selected;
            }
            if let Some(i) = ev.picked {
                picked = Some(i);
            }
            if let Some(i) = picked {
                self.chosen = i;
                self.quality_explicit = true;
                self.name_from_choice();
            }
            // Wrapped in the empty list (#317), whole (#2848): a longer one scrolls there, with
            // the wheel or its scroll bar, and its right-click menu copies it.
            if let Some(e) = self.error.as_ref().filter(|_| error_in_list) {
                let clipped = p.with_clip_rect(list);
                let x = winui::note_mark(
                    ui,
                    &clipped,
                    list.left() + 8.0,
                    list.top() + 18.0,
                    Some(crate::icons::Mark::Fail),
                );
                winui::scroll_paragraph(
                    ui,
                    egui::Id::unique("video-error-scroll"),
                    error_area(list, x),
                    e,
                    winui::ERROR(),
                    16.0,
                );
            }
        }
        // The rows under the list, lower by what it grew (#2848).
        let o = pos2(o.x, o.y + self.grown);

        // The labels before the boxes: a column as wide as the longest of them in this
        // language (German's "Speichern unter" is past the English 59 px), up to 150 px, the
        // boxes after it; longer still, a label is cut and shown whole on hover.
        let labels = [
            crate::i18n::t("Save to"),
            if self.list.is_some() {
                // i18n: label before the quality chosen for all of a playlist's videos
                crate::i18n::t("Quality")
            } else {
                crate::i18n::t("File name")
            },
            if self.list.is_some() {
                // i18n: label in Download video before the template a playlist's files are named with ({number} - {title}...)
                crate::i18n::t("File names")
            } else {
                // i18n: label before the list of a video's subtitle languages
                crate::i18n::t("Subtitles")
            },
            // i18n: label in Download video before the choice to download only a part of the video or sound (from one time to another)
            crate::i18n::t("Part"),
            // i18n: label in Download video before the list of the languages a video's sound comes in (its original and the dubbed ones)
            crate::i18n::t("Sound"),
            // A playlist's Subtitles row (#2670), under its File names.
            crate::i18n::t("Subtitles"),
        ];
        // Sound only while its row is shown (#1961): a video in one language looks as before.
        let shown = if self.sound_row() > 0.0 { 5 } else { 4 };
        let list_subs = self.list.is_some().then_some(labels[5]);
        let widest = labels[..shown]
            .iter()
            .chain(list_subs.iter())
            .map(|l| winui::text_width(&p, l))
            .fold(0.0, f32::max);
        let bx = (11.0 + widest + 6.0).clamp(70.0, 150.0);
        let label = |ui: &Ui, y: f32, s: &str, color| {
            winui::fit(
                ui,
                &p,
                o.x + 11.0,
                o.y + y,
                s,
                color,
                o.x + bx - 5.0,
                ("video-label", y as i32),
            );
        };
        label(ui, 266.0, labels[0], winui::TEXT());
        winui::edit(
            ui,
            r(o, bx, 253.0, (width(ui.ctx()) - 41.0) - bx, 21.0),
            &mut self.folder,
            true,
            false,
        );
        if winui::button(
            ui,
            r(o, width(ui.ctx()) - 33.0, 253.0, 22.0, 21.0),
            "...",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked()
        {
            let from = self.folder.clone();
            winui::start_pick(ui.ctx(), "video-folder", move || {
                rfd::FileDialog::new().set_directory(from).pick_folder()
            });
        }
        if let Some(d) = winui::picked(ui.ctx(), "video-folder") {
            self.folder = d.display().to_string();
        }
        label(ui, 297.0, labels[1], winui::TEXT());
        // The file type after File name or a playlist's Quality (#2667), as wide as its widest.
        let cw = Self::container_width(&p);
        let type_rc = r(o, width(ui.ctx()) - 11.0 - cw, 284.0, cw, 21.0);
        let chosen_type = self.container;
        if let Some(list) = &mut self.list {
            // One quality for every video (no subtitles); their names from a template (#2653),
            // the first one's under it.
            list.quality_row(
                ui,
                r(o, bx, 284.0, (width(ui.ctx()) - 11.0) - bx - 6.0 - cw, 21.0),
                ffmpeg.is_some(),
            );
            list.set_container(chosen_type, ffmpeg.is_some());
            list.names_row(
                ui,
                pos2(o.x + bx, o.y + 315.0),
                o.x + (width(ui.ctx()) - 11.0),
                o.y + 349.0,
            );
            label(ui, 328.0, labels[2], winui::TEXT());
            let (own, sound) = (list.sound_ext(), list.sound_only());
            self.container_box(ui, type_rc, own, !sound, ffmpeg.is_some());
            // The same Subtitles row as a single video's (#2670), under the first file's name.
            let low = pos2(o.x, o.y + PREVIEW_ROW + SUBS_ROW);
            let shade = if self.subtitles_row(ui, low, bx, ffmpeg.is_some()) {
                winui::TEXT()
            } else {
                winui::TEXT_DISABLED()
            };
            label(ui, 328.0 + PREVIEW_ROW + SUBS_ROW, labels[5], shade);
        } else {
            let name_rc = r(o, bx, 284.0, (width(ui.ctx()) - 11.0) - bx - 6.0 - cw, 21.0);
            // A file name's box (#2685): an Arabic name's extension after it, as the window reads.
            let name_resp = winui::name_edit(ui, name_rc, &mut self.name, true);
            // Checked as it is typed: a name too long is red and says why, before Download Now.
            if let Some(problem) = self.name_problem() {
                winui::error_frame(ui.painter(), name_rc);
                name_resp.on_hover_text(problem);
            }
            // The file type (#2667): File name's type follows it while it still has the one it
            // was given (a name typed with another type keeps it).
            let choice = self
                .video
                .as_ref()
                .and_then(|(_, c)| c.get(self.chosen))
                .cloned();
            let (own, video) = choice.as_ref().map_or(("mp4".to_owned(), true), |c| {
                (c.ext.clone(), takes_container(c))
            });
            let was = choice.as_ref().map(|c| saved_ext(c, self.container_of(c)));
            if self.container_box(ui, type_rc, &own, video, ffmpeg.is_some())
                && let (Some(c), Some(was)) = (&choice, was)
            {
                let now = saved_ext(c, self.container_of(c));
                self.name = with_type(&self.name, &was, &now);
                self.auto_name.clear();
                self.name_for_part();
            }
            // The Sound row (#1961), for a video whose sound comes in several languages; the
            // rows under it go lower.
            if self.sound_row() > 0.0 {
                label(ui, 328.0, labels[4], winui::TEXT());
                self.sound_language_row(ui, o, bx);
            }
            let low = pos2(o.x, o.y + self.sound_row());
            let on = self.subtitles_row(ui, low, bx, ffmpeg.is_some());
            let shade = if on {
                winui::TEXT()
            } else {
                winui::TEXT_DISABLED()
            };
            label(ui, 328.0 + self.sound_row(), labels[2], shade);
        }
        let dy = self.lower_rows();
        let low = pos2(o.x, o.y + dy);
        let part_shade = if self.part_row(ui, low, bx, ffmpeg.is_some()) {
            winui::TEXT()
        } else {
            winui::TEXT_DISABLED()
        };
        label(ui, 359.0 + dy, labels[3], part_shade);
        self.chapters_row(ui, low, bx, ffmpeg.is_some());
        self.cover_row(ui, low, bx, ffmpeg.is_some());

        // The choices belong to the address looked up: an edited address is looked up first
        // (it downloaded the new page with the old one's format and name).
        let stale =
            (self.video.is_some() || self.list.is_some()) && self.page.trim() != self.looked_up;
        let listing = self.list.as_ref().is_some_and(|l| l.listing());
        let chosen = match &self.list {
            Some(l) => l.chosen() > 0 && !listing,
            None => {
                self.video
                    .as_ref()
                    .is_some_and(|(_, choices)| choices.get(self.chosen).is_some())
                    && !self.name.trim().is_empty()
            }
        };
        let buttons_y = self.buttons_y();
        // A part whose times can't be (#1662): said on Download Now.
        let part_problem = self.part().err();
        let name_problem = self.name_problem();
        let alone_problem = self
            .subtitles_problem()
            .or_else(|| self.thumbnail_problem());
        let ready = chosen
            && !busy
            && !stale
            && part_problem.is_none()
            && name_problem.is_none()
            && alone_problem.is_none();
        let kind = |default: bool| match (ready, default) {
            (false, _) => ButtonKind::Disabled,
            (true, true) => ButtonKind::Default,
            (true, false) => ButtonKind::Normal,
        };
        // The bottom row: Helpers at the left, as wide as the room before Download Now allows.
        let [now_at, later_at, cancel_at] = bottom_buttons(&p, ui.ctx());
        let helpers_at = winui::buttons_from_left(
            &p,
            11.0,
            8.0,
            &[("Helpers...", 90.0)],
            now_at.0 - 8.0 - 11.0,
        )[0];
        // A phone (phone.rs): big buttons across the page, Download Now first.
        let [now_r, later_r, cancel_r, helpers_r] = if crate::app::phone::active(ui.ctx()) {
            let (b, _) = crate::app::phone::button_rects(o, buttons_y, width(ui.ctx()), 4, true);
            [b[0], b[1], b[2], b[3]]
        } else {
            [
                r(o, now_at.0, buttons_y, now_at.1, 21.0),
                r(o, later_at.0, buttons_y, later_at.1, 21.0),
                r(o, cancel_at.0, buttons_y, cancel_at.1, 21.0),
                r(o, helpers_at.0, buttons_y, helpers_at.1, 21.0),
            ]
        };
        // A phone: the phone's buttons, Download Now in MDM's green (its go action).
        let phone = crate::app::phone::active(ui.ctx());
        let button = |ui: &mut Ui, at: egui::Rect, label: &str, k: ButtonKind, go: bool| {
            if phone {
                crate::app::phone::phone_button(
                    ui,
                    winui::rect(at),
                    egui::Id::unique(("video-phone-button", label.to_owned())),
                    crate::i18n::t(label),
                    if go {
                        crate::app::phone::Face::Go
                    } else {
                        crate::app::phone::Face::Standard
                    },
                    !matches!(k, ButtonKind::Disabled),
                    16.0,
                )
            } else {
                winui::button(ui, at, label, k, false, None)
            }
        };
        // Where yt-dlp and ffmpeg come from: MDM's own copies or the person's (#51).
        if button(
            ui,
            helpers_r,
            // i18n: button in Download video: where MDM takes yt-dlp and ffmpeg from
            "Helpers...",
            ButtonKind::Normal,
            false,
        )
        .clicked()
        {
            self.open_helpers();
        }
        // Send to (#2141), after Helpers when there is room before Download Now: downloaded
        // here, its file then handed to the paired phone or computer. Not in a phone's layout.
        // i18n: Download video's button: a menu of the paired phones and computers to send the video to (it is downloaded here first, then its file is sent)
        let send_label = crate::i18n::mark("Send to");
        let send_w = winui::menu_button_width(&p, send_label, 80.0, 140.0);
        let send_x = helpers_at.0 + helpers_at.1 + 8.0;
        let mut send_pick = None;
        if !self.peers.is_empty() && !phone && send_x + send_w <= now_at.0 - 8.0 && ready {
            let names: Vec<&str> = self.peers.iter().map(String::as_str).collect();
            send_pick = winui::menu_button(
                ui,
                r(o, send_x, buttons_y, send_w, 21.0),
                send_label,
                &names,
                "video-send-to",
            );
        }
        let now = button(ui, now_r, "Download Now", kind(true), true);
        // i18n: why Download Now is greyed: the page address was changed after the look-up
        let now = winui::why_disabled(now, stale, "Look up the new address first");
        // i18n: why Download Now is greyed: a playlist's videos are still being listed
        let now = winui::why_disabled(now, listing, "Wait for the list, or stop listing");
        let now = match part_problem {
            Some(problem) if chosen && !busy && !stale => {
                winui::why_disabled(now, true, part_problem_text(problem))
            }
            _ => now,
        };
        let now = match &name_problem {
            Some(problem) if chosen && !busy && !stale => now.on_hover_text(problem),
            _ => now,
        };
        let now = match alone_problem {
            Some(problem) if chosen && !busy && !stale => winui::why_disabled(now, true, problem),
            _ => now,
        };
        let now = now.clicked() || (ready && winui::enter_pressed(ui));
        let later = button(
            ui,
            later_r,
            // i18n: button: add it now, start downloading later
            "Later",
            kind(false),
            false,
        )
        .clicked();
        let cancel = button(ui, cancel_r, "Cancel", ButtonKind::Normal, false).clicked();
        // Escape answers the playlist's question first, when it's asked.
        let asking = self.list.as_ref().is_some_and(|l| l.asking());
        if cancel || (winui::escape_pressed(ui) && !asking) {
            return Outcome::Closed;
        }
        if let Some(i) = send_pick {
            self.send_to = Some(i);
            self.start_now = Some(true);
            return Outcome::Done(());
        }
        if ready && (now || later) {
            // A playlist of many asks first; Yes comes back as `confirmed`.
            if let Some(list) = &mut self.list
                && list.ask(now)
            {
                return Outcome::Open;
            }
            self.start_now = Some(now);
            return Outcome::Done(());
        }
        if let Some(now) = self.confirmed.take()
            && ready
        {
            self.start_now = Some(now);
            return Outcome::Done(());
        }
        Outcome::Open
    }
}

/// The phone's quality sheet ([`VideoDialog::quality_sheet`]): its footer, Download's button
/// with its margins.
const SHEET_FOOTER: f32 = 16.0 + 48.0 + 16.0;
/// The video's still in the sheet's card: 16:9.
const THUMB_W: f32 = 112.0;
const THUMB_H: f32 = 63.0;

/// The choice a phone starts on: the best of 1080p or less (the picture's short side: an upright
/// reel's 1080 is its width) that is an MP4 in H.264 when the page has one, else the best of
/// 1080p or less, else the one nearest it; the sound alone only on a page with nothing else.
/// 4K in AV1 is a big download most phones can't play smoothly (the desktop starts on the best).
pub(crate) fn phone_default(choices: &[Choice], formats: &[mdm_tools::resolve::Format]) -> usize {
    // The largest picture the page has, by its width and height: upright, the cap is as much
    // taller as the picture is.
    let cap = formats
        .iter()
        .filter(|f| f.video)
        .filter_map(|f| Some((f.width?, f.height?)))
        .filter(|(w, h)| *w > 0 && *h > 0)
        .max_by_key(|(w, h)| u64::from(*w) * u64::from(*h))
        .map_or(1080, |(w, h)| {
            if w < h {
                (1080 * u64::from(h)).div_ceil(u64::from(w)) as u32
            } else {
                1080
            }
        });
    let fits = |c: &Choice| !mdm_tools::resolve::is_audio(c) && c.height.is_some_and(|h| h <= cap);
    let h264 =
        |c: &Choice| c.ext.eq_ignore_ascii_case("mp4") && c.codec.as_deref() == Some("H.264");
    // The highest that fits, the first listed of its height (the list comes best first).
    let best = |want: &dyn Fn(&Choice) -> bool| {
        choices
            .iter()
            .enumerate()
            .filter(|(_, c)| fits(c) && want(c))
            .max_by(|a, b| a.1.height.cmp(&b.1.height).then(b.0.cmp(&a.0)))
            .map(|(i, _)| i)
    };
    best(&h264)
        .or_else(|| best(&|_| true))
        .or_else(|| mdm_tools::resolve::pick(choices, Some(cap)).map(|p| p.index))
        .unwrap_or(0)
}

/// The choices a phone lists (by their place in `choices`): the videos, then the sound alone,
/// each kind once (a line just like one before it is left out); `chosen` always.
fn phone_rows(choices: &[Choice], chosen: usize) -> (Vec<usize>, Vec<usize>) {
    let mut seen = std::collections::HashSet::new();
    let (mut videos, mut sounds) = (Vec::new(), Vec::new());
    for (i, c) in choices.iter().enumerate() {
        let key = (
            mdm_tools::resolve::is_audio(c),
            mdm_tools::resolve::is_compatible(c),
            c.height,
            c.codec.clone(),
            c.range.clone(),
            c.fps,
            c.ext.to_ascii_lowercase(),
            c.kbps,
            c.language.clone(),
            c.label.clone(),
        );
        if !seen.insert(key) && i != chosen {
            continue;
        }
        if mdm_tools::resolve::is_audio(c) {
            sounds.push(i);
        } else {
            videos.push(i);
        }
    }
    (videos, sounds)
}

/// A choice's quality on its own, as a phone's row names it ("1080p", "2160p · HDR"); the most
/// compatible and the sound alone by their own names.
fn phone_quality(c: &Choice) -> String {
    match c.height {
        Some(h) if !mdm_tools::resolve::is_compatible(c) => match &c.range {
            Some(range) => format!("{h}p · {range}"),
            None => format!("{h}p"),
        },
        _ => choice_label(&c.label),
    }
}

/// A choice's row in the phone's quality sheet: its resolution ("1080p"); under the "Audio
/// only" header a sound by its kind alone ("MP3", "Original M4A"), the header saying the rest;
/// a file with no resolution known (a page's own video file) "Original quality", its container
/// under it, never "MP4" over "MP4".
fn phone_choice_title(c: &Choice) -> String {
    if mdm_tools::resolve::is_audio(c) {
        if let Some(kind) = c.label.strip_prefix(mdm_tools::resolve::AUDIO_ORIGINAL) {
            return crate::i18n::fmt(
                // i18n: the phone's quality sheet, under its "Audio only" header: the site's own sound file as it is; {type} is WEBM, M4A…
                crate::i18n::t("Original {type}"),
                &[("type", &crate::i18n::ltr(kind.trim()))],
            );
        }
        if let Some(kind) = c.label.strip_prefix(mdm_tools::resolve::AUDIO_ONLY) {
            return kind.trim().to_owned();
        }
    }
    let plain = c.label.trim();
    if c.height.is_none() && (plain.is_empty() || plain.eq_ignore_ascii_case(&c.ext)) {
        // i18n: the phone's quality sheet: a video file whose resolution the site doesn't say, as the page has it
        return crate::i18n::t("Original quality").to_owned();
    }
    phone_quality(c)
}

/// What a choice is, under its quality: its container, codec, frames a second (a sound's
/// bitrate), and its size when it is known.
fn phone_detail(c: &Choice) -> String {
    let mut detail: Vec<String> = vec![c.ext.to_uppercase()];
    detail.extend(c.codec.clone());
    if let Some(fps) = c.fps {
        detail.push(crate::i18n::fmt(
            // i18n: frames a second of a video's choice, "24 fps"
            crate::i18n::t("{fps} fps"),
            &[("fps", &fps.to_string())],
        ));
    }
    if c.height.is_none()
        && let Some(kbps) = c.kbps
    {
        detail.push(format!("{kbps} kbps"));
    }
    if c.size.is_some() {
        detail.push(choice_size(c).0);
    }
    crate::i18n::ltr(&detail.join(" · "))
}

/// A site's thumbnail made small enough for the sheet's card (a few hundred pixels: it is drawn
/// 112 dp wide), for egui.
fn decode_thumbnail(bytes: &[u8]) -> Result<egui::ColorImage, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let small = img.thumbnail(480, 480).to_rgba8();
    let size = [small.width() as usize, small.height() as usize];
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        size,
        small.as_raw(),
    ))
}

impl VideoDialog {
    /// The looked-up video's thumbnail, on a phone (its quality sheet's card): fetched once per
    /// look-up from the pictures yt-dlp's answer names (as a sound's cover is, #1962), through
    /// MDM's own network settings; none until it comes, and none if it doesn't (a plain tile).
    fn follow_thumbnail(&mut self, ctx: &egui::Context, rt: &tokio::runtime::Handle) {
        let done = self
            .thumb_slot
            .as_ref()
            .and_then(|s| s.lock().unwrap().take());
        if let Some(res) = done {
            self.thumb_slot = None;
            match res {
                Ok(img) => {
                    self.thumb = Some(ctx.load_texture(
                        "video-thumbnail",
                        img,
                        egui::TextureOptions::LINEAR,
                    ));
                }
                Err(e) => tracing::debug!("the video's thumbnail didn't come: {e}"),
            }
        }
        if !self.phone
            || self.video.is_none()
            || self.thumb_slot.is_some()
            || self.thumb_for == self.looked_up
        {
            return;
        }
        let Some(json) = self.info.as_ref().and_then(InfoSlot::json) else {
            return;
        };
        self.thumb_for = self.looked_up.clone();
        let urls = serde_json::from_slice::<serde_json::Value>(&json)
            .map(|v| mdm_tools::cover::candidates(&v))
            .unwrap_or_default();
        if urls.is_empty() {
            return;
        }
        let slot: Slot<egui::ColorImage> = Arc::new(Mutex::new(None));
        let (out, ctx) = (slot.clone(), ctx.clone());
        let net = crate::settings::own_net();
        rt.spawn(async move {
            let res = match mdm_tools::cover::fetch(&urls, &net).await {
                Ok(bytes) => tokio::task::spawn_blocking(move || decode_thumbnail(&bytes))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r),
                Err(e) => Err(e),
            };
            *out.lock().unwrap() = Some(res);
            ctx.request_repaint();
        });
        self.thumb_slot = Some(slot);
    }

    /// On a phone's page, where the desktop lists the qualities: the one chosen, as a button
    /// that opens them ([`Self::quality_sheet`]); or the look-up's error, when it is too long
    /// for its line.
    fn phone_quality_button(&mut self, ui: &mut Ui, o: Pos2, busy: bool, error_in_list: bool) {
        let w = width(ui.ctx());
        let list = r(o, 11.0, 94.0, w - 22.0, 150.0);
        if let Some(e) = self.error.as_ref().filter(|_| error_in_list) {
            let clipped = ui.painter().with_clip_rect(list);
            let x = winui::note_mark(
                ui,
                &clipped,
                list.left() + 8.0,
                list.top() + 18.0,
                Some(crate::icons::Mark::Fail),
            );
            winui::paragraph(
                &clipped,
                x,
                list.top() + 18.0,
                e,
                winui::ERROR(),
                list.right() - 8.0,
                16.0,
            );
            return;
        }
        let chosen = self.video.as_ref().and_then(|(_, c)| c.get(self.chosen));
        let label = match chosen {
            Some(c) => {
                let mut line = format!(
                    "{} · {}",
                    crate::i18n::t("Quality"),
                    crate::i18n::ltr(&phone_quality(c))
                );
                if c.size.is_some() {
                    line = format!("{line} · {}", choice_size(c).0);
                }
                line
            }
            None if busy => crate::phonekit::Stage::GettingVideo.label().to_owned(),
            None => crate::i18n::t("Quality").to_owned(),
        };
        if crate::app::phone::phone_button(
            ui,
            r(o, 11.0, 94.0, w - 22.0, 48.0),
            egui::Id::unique("video-phone-quality"),
            &label,
            crate::app::phone::Face::Standard,
            busy || chosen.is_some(),
            16.0,
        )
        .clicked()
        {
            self.qualities = true;
        }
    }

    /// What the status line offers to install (yt-dlp, Node.js for YouTube, ffmpeg), its
    /// button's label (empty: no button, the system installs it) and its words.
    fn offer(
        &self,
        dir: &Option<PathBuf>,
        ytdlp: &Option<mdm_tools::Installed>,
        ffmpeg: &Option<mdm_tools::Installed>,
    ) -> Option<(Tool, &'static str, &'static str)> {
        // Still looking for the helpers: none is said to be missing.
        self.tools.as_ref()?;
        let runtime_note = self.runtime_note();
        // Windows 7 without the update its yt-dlp needs: that first, while MDM's own yt-dlp (or
        // none yet) is the one to run.
        if crate::winupdate::needed()
            && ytdlp
                .as_ref()
                .is_none_or(|i| dir.as_deref().is_some_and(|d| i.exe.starts_with(d)))
        {
            return Some((Tool::WindowsUpdate, crate::winupdate::button_label(), ""));
        }
        match (ytdlp, ffmpeg) {
            (None, _) => Some((
                Tool::YtDlp,
                // i18n: button: download and install the yt-dlp program
                crate::i18n::mark("Install yt-dlp"),
                // A phone downloads yt-dlp's Python zipapp (about 3 MB, run by the APK's Python);
                // a computer its whole program.
                if cfg!(target_os = "android") {
                    // i18n: the phone's Download video: yt-dlp is not installed yet; its size on a phone
                    crate::i18n::t(
                        "Video lookups use yt-dlp (about 3 MB, checked against its signature).",
                    )
                } else {
                    crate::i18n::t(
                        "Video lookups use yt-dlp (about 23 MB, checked against its signature).",
                    )
                },
            )),
            // #2973, #2731: the look-up failed with words meaning yt-dlp is out of date while
            // MDM ran the system's copy (which MDM never updates automatically); offer MDM's own
            // copy, which MDM keeps up to date, and look the page up again once it is in.
            (Some(_), _) if self.outdated_note(ytdlp) && mdm_tools::ytdlp_asset().is_some() => {
                Some((
                    Tool::YtDlp,
                    // i18n: button in Download video: install MDM's own yt-dlp instead of the system's copy
                    crate::i18n::mark("Use MDM's own copy"),
                    outdated_system_ytdlp_note(),
                ))
            }
            // #1448, #1470, #1570: YouTube said yt-dlp had no JavaScript runtime, and MDM has a
            // Node.js of its own to offer for this system (looked up again once it is installed).
            // Before ffmpeg: the line says what's missing is the runtime, and without one YouTube
            // may list nothing ffmpeg could join.
            (Some(_), _)
                if runtime_note
                    && mdm_tools::jsruntime::available()
                    && self.tools.as_ref().is_some_and(|t| t.3.is_none()) =>
            {
                Some((
                    Tool::JsRuntime,
                    // i18n: button in Download video: download and install Node.js, the JavaScript runtime YouTube needs (Node.js is a program's name)
                    crate::i18n::mark("Install Node.js"),
                    js_runtime_note(),
                ))
            }
            // MDM installs its own ffmpeg (#2316: x64, ARM64 and 32-bit Windows; Linux and macOS
            // on x64 and ARM64, #2737). The second note is for a Windows processor MDM has no
            // build for, the third for a Flatpak (its runtime's ffmpeg) or another system, where
            // the system's package manager has it.
            (Some(_), None) if mdm_tools::ffmpeg::available() => Some((
                Tool::Ffmpeg,
                // i18n: button: download and install the ffmpeg program
                crate::i18n::mark("Install ffmpeg"),
                crate::i18n::t("The best qualities, MP3, Opus and FLAC need ffmpeg (about 7 MB)."),
            )),
            (Some(_), None) if cfg!(windows) => Some((
                Tool::Ffmpeg,
                "",
                // i18n: in Download video, on 32-bit Windows (no button: no ffmpeg build MDM can check exists for it); Helpers... is the button below
                crate::i18n::t(
                    "The best qualities, MP3, Opus and FLAC need ffmpeg, which MDM has no copy of for 32-bit Windows: choose your own with Helpers...",
                ),
            )),
            (Some(_), None) => Some((
                Tool::Ffmpeg,
                "",
                // i18n: in Download video, on macOS and Linux (no button: the system installs it)
                crate::i18n::t(
                    "The best qualities, MP3, Opus and FLAC need ffmpeg: install it with your system's package manager (or Homebrew).",
                ),
            )),
            _ => None,
        }
    }

    /// #852: YouTube looked up without a JavaScript runtime lists only some of its qualities;
    /// #3108: or none, and the look-up fails ([`Self::look_up_failed`]).
    fn runtime_note(&self) -> bool {
        match &self.error {
            None => self.video.as_ref().is_some_and(|(v, _)| v.needs_js_runtime),
            Some(_) => self.runtime_failed,
        }
    }

    /// #2973, #2731: a look-up that failed with words meaning yt-dlp is out of date while MDM
    /// ran the system's copy (which MDM never updates automatically).
    fn outdated_note(&self, ytdlp: &Option<mdm_tools::Installed>) -> bool {
        self.error.is_some()
            && self.outdated_failed
            && ytdlp.as_ref().is_some_and(mdm_tools::Installed::is_system)
            && !mdm_tools::helpers_frozen()
    }

    /// The Look up failed with yt-dlp's message `e`: said in plain words, and the JavaScript
    /// runtime (#3108) or MDM's own yt-dlp (#2973) offered when it is what was missing or stale.
    fn look_up_failed(&mut self, e: &str) {
        let browser = self
            .looking
            .as_ref()
            .map(|(_, b)| b)
            .cloned()
            .unwrap_or_default();
        // What yt-dlp said, as it said it: the line shown is in plain words.
        tracing::info!("video look-up failed: {}", plain_tool_error(e));
        self.runtime_failed = mdm_tools::proc::runtime_missing_failure(e);
        self.outdated_failed = !self.runtime_failed
            && mdm_tools::autoupdate::outdated(mdm_tools::autoupdate::Tool::YtDlp, e);
        self.error = Some(request_error(e, &browser));
    }

    /// A YouTube Look up that failed with YouTube's "The page needs to be reloaded" on an
    /// outdated system yt-dlp (`/show video-failed:outdated`, #2973).
    pub fn show_sample_outdated_failure(&mut self) {
        self.page = "https://www.youtube.com/watch?v=aqz-KE-bpKQ".into();
        self.looked_up = self.page.clone();
        self.auto_look = false;
        // A sample system yt-dlp so `/show video-failed:outdated` shows the note and button even
        // on a computer without a system copy (`follow_tools` leaves it alone while `tools_seen`
        // is `None`).
        self.tools = Some((
            mdm_tools::tools_dir().or_else(|| Some(PathBuf::from("tools"))),
            Some(mdm_tools::Installed {
                version: "system".into(),
                exe: PathBuf::from("yt-dlp"),
            }),
            None,
            None,
        ));
        self.tools_seen = None;
        self.look_up_failed("yt-dlp failed: [youtube] aqz-KE-bpKQ: The page needs to be reloaded.");
    }

    /// A YouTube Look up that failed for want of a JavaScript runtime, as yt-dlp says it
    /// (`/show video-failed:runtime`, #3108); `video-failed`: another failure of the same words
    /// without it (a runtime there).
    pub fn show_sample_failure(&mut self, runtime_said: bool) {
        self.page = "https://www.youtube.com/watch?v=aqz-KE-bpKQ".into();
        self.looked_up = self.page.clone();
        self.auto_look = false;
        let e = format!(
            "yt-dlp failed: [youtube] aqz-KE-bpKQ: Requested format is not available. Use --list-formats for a list of available formats{}",
            if runtime_said {
                format!(" ({})", mdm_tools::proc::NO_JS_RUNTIME)
            } else {
                String::new()
            }
        );
        self.look_up_failed(&e);
    }

    /// Download Now's conditions, as the page's button has them: a choice and a name, nothing
    /// being looked up or installed, the choices those of the address shown, a part that can be.
    fn ready(&self) -> bool {
        let busy = self.lookup.is_some() || self.install.is_some();
        let stale = self.video.is_some() && self.page.trim() != self.looked_up;
        self.list.is_none()
            && self.video.as_ref().is_some_and(|(_, c)| !c.is_empty())
            && !self.name.trim().is_empty()
            && !busy
            && !stale
            && self.part().is_ok()
            && self.name_problem().is_none()
            && self.subtitles_problem().is_none()
            && self.thumbnail_problem().is_none()
    }

    /// On a phone, the qualities as a bottom sheet over the page (its options stay under it,
    /// as they were): the video's card (its still, its name, its site), while it is looked up
    /// the stage and skeleton rows (after 300 ms, then kept at least 500 ms: `phonekit::gate`),
    /// then a row for each choice, the videos then the sound alone, the phone's default chosen
    /// ([`phone_default`]); Download stays at its bottom, the list scrolling under it. Back, a
    /// tap above it or dragging it down closes it, back to the page. Done once Download is
    /// tapped.
    fn quality_sheet(&mut self, ctx: &egui::Context) -> Option<Outcome<()>> {
        use crate::phonekit::{self as kit, Row, Stage, Trailing, Type};
        let id = egui::Id::unique("video-quality-sheet");
        let busy = self.lookup.is_some() || self.install.is_some();
        let loading = kit::gate(ctx, id.with("loading"), busy && self.qualities);
        if !self.qualities {
            return None;
        }
        // A playlist has its own page; a look-up that failed says why on the page.
        if self.list.is_some() || (!busy && self.video.is_none()) {
            self.qualities = false;
            return None;
        }
        let have = self.video.is_some() && !busy;
        if !loading && !have {
            // Under 300 ms: nothing yet (a quick answer flashes no loader).
            return None;
        }
        let skeleton = loading || !have;
        let stage = if self.install.is_some() {
            Stage::InstallingTools
        } else {
            Stage::GettingVideo
        };
        let (video, choices) = self
            .video
            .clone()
            .map_or((None, Vec::new()), |(v, c)| (Some(v), c));
        let chosen = self.chosen;
        let (videos, sounds) = phone_rows(&choices, chosen);
        let site = url::Url::parse(self.looked_up.trim())
            .ok()
            .and_then(|u| {
                u.host_str()
                    .map(|h| h.trim_start_matches("www.").to_owned())
            })
            .unwrap_or_default();
        let thumb = self.thumb.clone();
        let mut scrolled = self.sheet_scrolled;
        let title = crate::i18n::t("Quality");
        let ready = !skeleton && self.ready();
        let cta = if skeleton {
            stage.label().to_owned()
        } else {
            choices.get(chosen).map_or_else(
                || crate::i18n::t("Download").to_owned(),
                |c| match c.size {
                    Some(_) => crate::i18n::fmt(
                        // i18n: the phone's Download video page: its go button; {choice} the quality ("1080p") or the sound's kind, {size} its size
                        crate::i18n::t("Download {choice} · {size}"),
                        &[
                            (
                                "choice",
                                &crate::i18n::ltr(
                                    &c.height
                                        .map_or_else(|| phone_quality(c), |h| format!("{h}p")),
                                ),
                            ),
                            ("size", &choice_size(c).0),
                        ],
                    ),
                    None => crate::i18n::t("Download").to_owned(),
                },
            )
        };
        let (picked, go, closed) = kit::sheet_with_footer(
            ctx,
            id,
            Some(title),
            |ui| {
                let t = kit::tones();
                ui.spacing_mut().item_spacing.y = 0.0;
                // The video's card: its still (or a plain tile), its name and its site.
                let w = ui.available_width();
                let text_x = kit::dp::MARGIN + THUMB_W + 16.0;
                let text_w = (w - text_x - kit::dp::MARGIN).max(40.0);
                let name = video
                    .as_ref()
                    .map(|v| crate::i18n::isolate(&v.title))
                    .unwrap_or_default();
                let name_g =
                    kit::layout(ui, &name, Type::TitleMedium.font(), t.on_surface, text_w, 2);
                let count = crate::i18n::tn(
                    choices.len() as u64,
                    // i18n: the phone's Download video page: how many qualities and sounds the video offers
                    "{n} choice",
                    "{n} choices",
                );
                let line = match (site.is_empty(), skeleton) {
                    (_, true) => crate::i18n::ltr(&site),
                    (true, false) => count,
                    (false, false) => format!("{} · {count}", crate::i18n::ltr(&site)),
                };
                let line_g = kit::layout(
                    ui,
                    &line,
                    Type::BodyMedium.font(),
                    t.on_surface_variant,
                    text_w,
                    1,
                );
                let text_h = if skeleton {
                    Type::TitleMedium.line() * 2.0 + Type::BodyMedium.line()
                } else {
                    name_g.size().y + 4.0 + line_g.size().y
                };
                let card_h = THUMB_H.max(text_h) + 8.0;
                let (card, _) = ui.allocate_exact_size(egui::vec2(w, card_h), egui::Sense::hover());
                let tile = kit::from_start(
                    kit::start_x(card, kit::dp::MARGIN),
                    card.min.y,
                    THUMB_W,
                    THUMB_H,
                );
                match (&thumb, skeleton) {
                    (_, true) => kit::skeleton(ui, tile, 8.0),
                    (Some(tex), false) => {
                        // Filling the tile, cut to it at its middle (a reel stands upright).
                        let [iw, ih] = tex.size().map(|v| v.max(1) as f32);
                        let (a, b) = (iw / ih, THUMB_W / THUMB_H);
                        let uv = if a > b {
                            let k = b / a;
                            egui::Rect::from_min_max(
                                egui::pos2((1.0 - k) / 2.0, 0.0),
                                egui::pos2((1.0 + k) / 2.0, 1.0),
                            )
                        } else {
                            let k = a / b;
                            egui::Rect::from_min_max(
                                egui::pos2(0.0, (1.0 - k) / 2.0),
                                egui::pos2(1.0, (1.0 + k) / 2.0),
                            )
                        };
                        egui::Image::new(egui::load::SizedTexture::from_handle(tex))
                            .uv(uv)
                            .corner_radius(8.0)
                            .paint_at(ui, tile);
                    }
                    (None, false) => {
                        ui.painter().rect_filled(tile, 8.0, t.container_high);
                        crate::app::phone::icon(
                            ui.painter(),
                            tile.center(),
                            28.0,
                            crate::app::phone::Ico::Play,
                            t.on_surface_variant,
                            1.8,
                        );
                    }
                }
                // Its length on the still's corner.
                if let Some(secs) = video.as_ref().and_then(|v| whole_seconds(v.duration))
                    && !skeleton
                {
                    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
                    let length = if h > 0 {
                        format!("{h}:{m:02}:{s:02}")
                    } else {
                        format!("{m}:{s:02}")
                    };
                    let g = kit::label_galley(
                        ui,
                        &length,
                        Type::LabelSmall.font_capped(1.3),
                        egui::Color32::WHITE,
                        THUMB_W,
                    );
                    let gs = g.size();
                    let chip = egui::Rect::from_min_size(
                        tile.max - egui::vec2(gs.x + 8.0 + 4.0, gs.y + 2.0 + 4.0),
                        egui::vec2(gs.x + 8.0, gs.y + 2.0),
                    );
                    ui.painter()
                        .rect_filled(chip, 4.0, egui::Color32::from_black_alpha(190));
                    ui.painter()
                        .galley(chip.min + egui::vec2(4.0, 1.0), g, egui::Color32::WHITE);
                }
                let tx = kit::start_x(card, text_x);
                if skeleton {
                    let l1 = Type::TitleMedium.line();
                    kit::skeleton(
                        ui,
                        kit::from_start(tx, card.min.y + l1 * 0.2, text_w * 0.9, l1 * 0.6),
                        4.0,
                    );
                    kit::skeleton(
                        ui,
                        kit::from_start(tx, card.min.y + l1 * 1.2, text_w * 0.6, l1 * 0.6),
                        4.0,
                    );
                } else {
                    let nh = name_g.size().y;
                    kit::draw_from_start(ui, name_g, tx, card.min.y);
                    kit::draw_from_start(ui, line_g, tx, card.min.y + nh + 4.0);
                }
                ui.add_space(8.0);
                let mut picked = None;
                if skeleton {
                    // What it waits for, then the shape of the list to come.
                    let g = kit::layout(
                        ui,
                        stage.label(),
                        Type::BodyMedium.font(),
                        t.on_surface_variant,
                        w - 2.0 * kit::dp::MARGIN,
                        0,
                    );
                    let (r, resp) = ui.allocate_exact_size(
                        egui::vec2(w, g.size().y + 16.0),
                        egui::Sense::hover(),
                    );
                    crate::winui::expose(&resp, egui::Role::Label, stage.label(), true, None);
                    kit::draw_from_start(ui, g, kit::start_x(r, kit::dp::MARGIN), r.min.y + 8.0);
                    for _ in 0..5 {
                        kit::skeleton_row(ui, false);
                    }
                    return picked;
                }
                let mut rows = |ui: &mut Ui, header: &str, list: &[usize]| {
                    if list.is_empty() {
                        return;
                    }
                    kit::section_header(ui, header);
                    for i in list {
                        let c = &choices[*i];
                        let title = crate::i18n::ltr(&phone_choice_title(c));
                        let detail = phone_detail(c);
                        let on = *i == chosen;
                        let row = Row::new(&title)
                            .summary(&detail)
                            .trailing(Trailing::Radio(on));
                        let resp = kit::row(ui, egui::Id::unique(("video-phone-choice", *i)), &row);
                        // The choice made is in sight as the sheet opens (the list comes best
                        // first, 1080p a few rows down): it isn't scrolled to, so the video's
                        // card stays at the top.
                        scrolled |= on;
                        if resp.clicked() && !on {
                            picked = Some(*i);
                        }
                    }
                };
                rows(ui, crate::i18n::t("Video"), &videos);
                // i18n: the phone's Download video page: the choices that are the sound alone
                rows(ui, crate::i18n::t("Audio only"), &sounds);
                picked
            },
            SHEET_FOOTER,
            |ui, foot| {
                let b = egui::Rect::from_min_size(
                    foot.min + egui::vec2(kit::dp::MARGIN, 16.0),
                    egui::vec2(foot.width() - 2.0 * kit::dp::MARGIN, 48.0),
                );
                kit::button(
                    ui,
                    b,
                    egui::Id::unique("video-phone-download"),
                    &cta,
                    kit::Style::Go,
                    ready,
                    skeleton,
                )
                .clicked()
            },
        );
        self.sheet_scrolled = scrolled;
        if let Some(i) = picked {
            self.chosen = i;
            self.name_from_choice();
        }
        if closed {
            self.qualities = false;
            return None;
        }
        if go && self.ready() {
            kit::haptic();
            self.qualities = false;
            self.start_now = Some(true);
            return Some(Outcome::Done(()));
        }
        None
    }
}

impl VideoDialog {
    /// Embed chapters (#827), under Subtitles, for a video and a playlist alike: the chapters a
    /// video's page lists go into its file (ffmpeg writes them; on by default). Greyed without
    /// ffmpeg, and for a choice converted to MP3, Opus or FLAC; its tick stays as it was.
    fn chapters_row(&mut self, ui: &mut Ui, o: Pos2, bx: f32, ffmpeg: bool) {
        let converts = match &self.list {
            Some(list) => list.converts(),
            None => self
                .video
                .as_ref()
                .and_then(|(_, c)| c.get(self.chosen))
                .is_some_and(|c| mdm_tools::resolve::audio_conversion(&c.selector).is_some()),
        };
        let part = self.part_on && self.list.is_none();
        // Subtitles only (#2542) and Thumbnail only (#3524) have no video to put chapters in.
        let alone = self.no_video();
        let can = ffmpeg && !converts && !part && !alone;
        let mut on = self.chapters && can;
        let resp = winui::checkbox_until(
            ui,
            pos2(o.x + bx, o.y + 350.0 + PART_ROWS),
            &mut on,
            // i18n: checkbox in Download video: the chapters a video's page lists (YouTube's, for one) go into the video file, where players show them and skip between them
            "Embed chapters",
            can,
            Some(o.x + (width(ui.ctx()) - 11.0)),
        );
        let resp = winui::why_disabled(
            resp,
            !ffmpeg,
            // i18n: why "Embed chapters" is greyed: ffmpeg (a helper program) is not installed
            "This needs ffmpeg",
        );
        let resp = winui::why_disabled(
            resp,
            ffmpeg && converts,
            // i18n: why "Embed chapters" is greyed in Download video: the choice is a sound converted to MP3, Opus or FLAC, which MDM saves without chapters
            "MP3, Opus and FLAC files are saved without chapters",
        );
        winui::why_disabled(
            resp,
            ffmpeg && !converts && part,
            // i18n: why "Embed chapters" (and the subtitles) are greyed in Download video: only a part of the video is downloaded, and its chapters and subtitles would be the whole video's
            "A part is saved without the video's chapters and subtitles",
        );
        if can {
            self.chapters = on;
        }

        // Split into chapters: after Embed chapters on its row, or on a row of its own under it
        // when the two don't fit side by side in this language (the window grows by that row).
        // Greyed without ffmpeg and for a part, which has no chapters.
        let can_split = ffmpeg && !part && !alone;
        let mut split_on = self.split_chapters && can_split;
        // i18n: checkbox in Download video: split the video into one file per chapter (the whole video is kept too)
        const SPLIT: &str = crate::i18n::mark("Split into chapters");
        let p = ui.painter().clone();
        let beside = winui::checkbox_caption_end(&p, o.x + bx, "Embed chapters") + 16.0;
        let needs = 16.0 + winui::text_width(&p, crate::i18n::t(SPLIT)) + 5.0;
        self.split_wraps = beside + needs > o.x + (width(ui.ctx()) - 11.0);
        let at = if self.split_wraps {
            pos2(o.x + bx, o.y + 350.0 + PART_ROWS + SPLIT_ROW)
        } else {
            pos2(beside, o.y + 350.0 + PART_ROWS)
        };
        let split_resp = winui::checkbox_until(
            ui,
            at,
            &mut split_on,
            SPLIT,
            can_split,
            Some(o.x + (width(ui.ctx()) - 11.0)),
        );
        let split_resp = winui::why_disabled(
            split_resp,
            !ffmpeg,
            // i18n: why "Split into chapters" is greyed: ffmpeg (a helper program) is not installed
            "This needs ffmpeg",
        );
        winui::why_disabled(
            split_resp,
            ffmpeg && part,
            // i18n: why "Embed chapters" (and the subtitles) are greyed in Download video: only a part of the video is downloaded, and its chapters and subtitles would be the whole video's
            "A part is saved without the video's chapters and subtitles",
        );
        if can_split {
            self.split_chapters = split_on;
        }
    }

    /// How much lower the window's buttons are, and how much taller the window, for the Split
    /// into chapters row: [`SPLIT_ROW`] when it has a row of its own ([`VideoDialog::split_wraps`]
    /// as last drawn; a new window is hidden until its second frame, so it opens at its size).
    fn split_row(&self) -> f32 {
        if self.split_wraps { SPLIT_ROW } else { 0.0 }
    }

    /// The top of the bottom row of buttons as drawn: under Embed chapters and the cover's row,
    /// lower by Split into chapters' row and the Sound row when they are shown.
    fn buttons_y(&self) -> f32 {
        BUTTONS_Y + self.split_row() + self.lower_rows() + COVER_ROW
    }

    /// Part (#1662), under Subtitles: only from one time to another of the video or the sound.
    /// Ticked, From and To take the times (`1:30`, `1:02:03`; the video's length the bound, the
    /// whole video at first), and the cut is quick (at the keyframes, the streams copied: it may
    /// start a little before From) or exact (the part encoded again). Its estimated size beside
    /// it. Greyed without ffmpeg (it does the cut), for a playlist, before a video is looked up and
    /// for one of no known length (a live stream). True when it can be used (its label is greyed
    /// otherwise).
    fn part_row(&mut self, ui: &mut Ui, o: Pos2, bx: f32, ffmpeg: bool) -> bool {
        let p = ui.painter().clone();
        let duration = self.video.as_ref().and_then(|(v, _)| v.duration);
        let length = mdm_tools::part::length(duration);
        let hours = length.is_some_and(|l| l >= 3600);
        let looked = self.video.as_ref().is_some_and(|(_, c)| !c.is_empty());
        let picture = self.thumbnail_only();
        let alone = self.no_video();
        let can = ffmpeg && self.list.is_none() && looked && length.is_some() && !alone;
        // i18n: checkbox in Download video: download only a part of the video or sound; the From and To boxes follow it
        const ONLY: &str = crate::i18n::mark("Only a part");
        let mut on = self.part_on && can;
        let tick = winui::checkbox_until(
            ui,
            pos2(o.x + bx, o.y + 350.0),
            &mut on,
            ONLY,
            can,
            Some(o.x + (width(ui.ctx()) - 11.0)),
        );
        let tick = winui::why_disabled(
            tick,
            !ffmpeg,
            // i18n: why Part is greyed in Download video: ffmpeg (a helper program) is not installed
            "This needs ffmpeg",
        );
        let tick = winui::why_disabled(
            tick,
            ffmpeg && self.list.is_some(),
            // i18n: why Part is greyed in Download video: the page is a playlist, whose videos are downloaded whole
            "A playlist's videos are downloaded whole",
        );
        let tick = winui::why_disabled(tick, ffmpeg && picture, THUMBNAIL_ALONE);
        let tick = winui::why_disabled(
            tick,
            ffmpeg && alone && !picture,
            // i18n: why Part (and the chapters) are greyed in Download video: "Subtitles only" is chosen, which downloads no video
            "Subtitles only downloads no video",
        );
        winui::why_disabled(
            tick,
            ffmpeg && self.list.is_none() && looked && length.is_none() && !alone,
            // i18n: why Part is greyed in Download video: the site doesn't say how long the video is (a live stream, for one)
            "The site doesn't say how long this video is",
        );
        if can && on != self.part_on {
            self.part_on = on;
        }
        let active = can && self.part_on;
        let problem = if active { self.part().err() } else { None };
        // From {from} to {to}, after the box's caption; the boxes red while their times can't be.
        let template =
            // i18n: in Download video after "Only a part": {from} and {to} are boxes where times are typed (1:30, 1:02:03), drawn where they stand in the translation
            crate::i18n::t("from {from} to {to}");
        let after = winui::checkbox_caption_end(&p, o.x + bx, ONLY) + 6.0;
        let shade = if active {
            winui::TEXT()
        } else {
            winui::TEXT_DISABLED()
        };
        let boxes = winui::sentence(
            ui,
            &p,
            template,
            &[winui::SentenceLine {
                lead: winui::Lead::Left(after),
                lead_baseline: o.y + 359.0,
                boxes: pos2(after, o.y + 346.0),
                gap: 5.0,
                baseline: o.y + 359.0,
            }],
            &[
                ("from", egui::vec2(64.0, 21.0)),
                ("to", egui::vec2(64.0, 21.0)),
            ],
            |p, x, baseline, s| {
                text(p, x, baseline, s, shade);
            },
        );
        let names = winui::sentence_names(template, &["from", "to"]);
        use mdm_tools::part::Problem;
        let from_ok = !matches!(problem, Some(Problem::NotATime))
            || mdm_tools::part::parse_time(&self.part_from).is_some();
        let to_ok = match problem {
            Some(Problem::NotATime) => mdm_tools::part::parse_time(&self.part_to).is_some(),
            Some(Problem::Backwards | Problem::PastEnd(_)) => false,
            _ => true,
        };
        let from = winui::time_field(
            ui,
            boxes[0],
            &mut self.part_from,
            length,
            hours,
            active,
            from_ok && problem != Some(Problem::Whole),
        );
        winui::name(&from, &names[0]);
        let to = winui::time_field(
            ui,
            boxes[1],
            &mut self.part_to,
            length,
            hours,
            active,
            to_ok && problem != Some(Problem::Whole),
        );
        winui::name(&to, &names[1]);
        // Its size, about: its share of the choice's (#1662).
        let ends = boxes[1].max.x.max(boxes[0].max.x);
        let ends = if winui::rtl() {
            winui::mx(boxes[1].min.x.min(boxes[0].min.x))
        } else {
            ends
        };
        if let (true, Ok(Some(part))) = (active, self.part())
            && let Some(c) = self.video.as_ref().and_then(|(_, c)| c.get(self.chosen))
            && let Some(bytes) = part.estimate(c.size, duration)
        {
            let size = crate::dialogs::dialog_size(bytes);
            winui::fit(
                ui,
                &p,
                ends + 10.0,
                o.y + 359.0,
                &crate::i18n::fmt(
                    // i18n: in Download video beside the part's From and To: the part's size, estimated from the whole video's; {size} is "12.3 MB"
                    crate::i18n::t("about {size}"),
                    &[("size", &size)],
                ),
                winui::MUTED(),
                o.x + (width(ui.ctx()) - 11.0),
                "video-part-size",
            );
        }
        // Quick or exact, under the box's caption.
        let x = o.x + bx + 16.0;
        // i18n: choice in Download video's Part: cut where the video has a keyframe, the streams copied as they are (fast; it may start a little before From)
        const QUICK: &str = crate::i18n::mark("Quick cut, at keyframes");
        // i18n: choice in Download video's Part: the part is encoded again so it starts and ends exactly at From and To (slower)
        const EXACT: &str = crate::i18n::mark("Exact cut, encoded again");
        let exact_x = winui::checkbox_caption_end(&p, x, QUICK) + 16.0;
        let quick = winui::radio_light_until(
            ui,
            pos2(x, o.y + 376.0),
            !self.part_exact,
            QUICK,
            active,
            Some(exact_x - 8.0),
        );
        let quick = quick.on_hover_text(crate::i18n::t(
            // i18n: tooltip of "Quick cut, at keyframes" in Download video: what it does
            "Fast: the streams are copied as they are, so the part may start a little before From",
        ));
        if quick.clicked() && active {
            self.part_exact = false;
        }
        let exact = winui::radio_light_until(
            ui,
            pos2(exact_x, o.y + 376.0),
            self.part_exact,
            EXACT,
            active,
            Some(o.x + (width(ui.ctx()) - 11.0)),
        );
        let exact = exact.on_hover_text(crate::i18n::t(
            // i18n: tooltip of "Exact cut, encoded again" in Download video: what it does
            "Starts and ends exactly at From and To: ffmpeg encodes the part again, which takes longer",
        ));
        if exact.clicked() && active {
            self.part_exact = true;
        }
        if active && let Some(i) = winui::radio_keys(ui, &[quick, exact]) {
            self.part_exact = i == 1;
        }
        // File name says the part while it holds the name MDM gave.
        self.name_for_part();
        can
    }

    /// Sound (#1961), under File name, for a video whose sound comes in several languages:
    /// each by its name, the original first and marked. The choices above are in the one
    /// chosen, each video line with that sound.
    fn sound_language_row(&mut self, ui: &mut Ui, o: Pos2, bx: f32) {
        let items: Vec<String> = self
            .sound_langs
            .iter()
            .map(|l| sound_language_name(&l.code, l.original))
            .collect();
        let shown: Vec<&str> = items.iter().map(String::as_str).collect();
        let w = winui::combo_fit_width(ui.painter(), &shown, 200.0, (width(ui.ctx()) - 11.0) - bx);
        let pick = self.sound_pick.min(shown.len().saturating_sub(1));
        if let Some(i) = winui::combo_light(
            ui,
            r(o, bx, 315.0, w, 21.0),
            &shown,
            pick,
            true,
            "video-sound",
        ) {
            self.choose_sound(i);
        }
    }

    /// The video's thumbnail as the cover (#1962), under Embed chapters: put into a sound alone
    /// (an MP3, M4A, Opus or FLAC, a playlist's too) by ffmpeg once it is saved. Greyed for a
    /// video, without ffmpeg and for a WebM; its tick stays as it was then.
    fn cover_row(&mut self, ui: &mut Ui, o: Pos2, bx: f32, ffmpeg: bool) {
        let (sound, holds) = match &self.list {
            Some(list) => (
                list.sound_only(),
                mdm_tools::cover::holds_cover(list.sound_ext()),
            ),
            None => self
                .video
                .as_ref()
                .and_then(|(_, c)| c.get(self.chosen))
                .map_or((false, false), |c| {
                    (
                        mdm_tools::resolve::is_audio(c),
                        mdm_tools::cover::holds_cover(&c.ext),
                    )
                }),
        };
        let can = ffmpeg && sound && holds;
        let mut on = self.cover && can;
        let y = 350.0 + PART_ROWS + self.split_row() + COVER_ROW;
        let resp = winui::checkbox_until(
            ui,
            pos2(o.x + bx, o.y + y),
            &mut on,
            // i18n: checkbox in Download video: the picture the site shows for the video (its thumbnail) goes into an audio-only download (MP3, M4A, Opus, FLAC) as its cover, which music players show
            "Put the video's thumbnail in the audio file as its cover",
            can,
            Some(o.x + (width(ui.ctx()) - 11.0)),
        );
        let resp = winui::why_disabled(
            resp,
            !ffmpeg,
            // i18n: why the thumbnail-as-cover checkbox is greyed: ffmpeg (a helper program) is not installed
            "This needs ffmpeg",
        );
        let resp = winui::why_disabled(
            resp,
            ffmpeg && !sound,
            // i18n: why the thumbnail-as-cover checkbox is greyed in Download video: the choice is a video, which is saved as it is
            "Only an audio file gets a cover: a video is saved as it is",
        );
        winui::why_disabled(
            resp,
            ffmpeg && sound && !holds,
            // i18n: why the thumbnail-as-cover checkbox is greyed in Download video: the choice is the site's sound in a WebM file, which can't hold a picture
            "A WebM file can't hold a cover: choose M4A, MP3, Opus or FLAC",
        );
        if can {
            self.cover = on;
        }
    }

    /// The file type a video goes into (#2667), in `rc` after File name (a playlist's Quality):
    /// the choice's own (`own`: an MP4 for a merge) or MKV, which takes every stream as it comes
    /// (each sound and subtitle track, any codec), copied, never encoded again. Greyed without
    /// ffmpeg, and for a sound alone or the subtitles alone (`video` false), which keep their own
    /// files and show their type; the choice stays as it was. True when it changed.
    fn container_box(
        &mut self,
        ui: &mut Ui,
        rc: egui::Rect,
        own: &str,
        video: bool,
        ffmpeg: bool,
    ) -> bool {
        let can = ffmpeg && video;
        let own = own.to_ascii_uppercase();
        let items = [own.as_str(), "MKV"];
        let pick = usize::from(can && self.container == Container::Mkv);
        let picked = winui::combo_light_named(
            ui,
            rc,
            &items,
            pick,
            can,
            "video-container",
            // i18n: the name screen readers give the drop-down after File name in Download video: the file type the video is saved in (MP4 or MKV)
            "File type",
        );
        let tip = ui.interact(
            rc,
            egui::Id::unique("video-container-tip"),
            egui::Sense::hover(),
        );
        let tip = winui::why_disabled(
            tip,
            !ffmpeg,
            // i18n: why the file type (MP4 or MKV) is greyed in Download video: ffmpeg (a helper program) is not installed
            "This needs ffmpeg",
        );
        let tip = winui::why_disabled(
            tip,
            ffmpeg && !video,
            // i18n: why the file type (MP4 or MKV) is greyed in Download video: the choice is a sound alone or the subtitles alone, which keep their own file types
            "Only a video can be saved as MKV: a sound alone and subtitles keep their own files",
        );
        if can {
            tip.on_hover_text(crate::i18n::t(
                // i18n: tooltip of the file type drop-down in Download video (MP4 or MKV); keep MKV and MP4 as they are
                "MKV keeps every sound and subtitle track as it comes, without converting; MP4 plays on more devices",
            ));
        }
        let chosen = match picked {
            Some(1) => Container::Mkv,
            Some(_) => Container::Mp4,
            None => return false,
        };
        let changed = chosen != self.container;
        self.container = chosen;
        changed
    }

    /// The file type drop-down's width (#2667): the same for every choice, as wide as its
    /// widest type.
    fn container_width(p: &egui::Painter) -> f32 {
        winui::combo_fit_width(p, &["WEBM", "OPUS", "FLAC", "MKV", "MP4"], 58.0, 90.0)
    }

    /// The cover's tick, for the settings (`video_cover`, #1962).
    pub fn cover(&self) -> bool {
        self.cover
    }

    /// Embed chapters' tick, for the settings (`video_chapters`).
    pub fn chapters(&self) -> bool {
        self.chapters
    }

    /// Split into chapters' tick, for the settings (`video_split_chapters`).
    pub fn split_chapters(&self) -> bool {
        self.split_chapters
    }

    /// Subtitles (#68): a language the video has, from the uploader or the site's automatic
    /// captions, saved beside the video (`<name>.<language>.srt`) or put into it (ffmpeg).
    /// The list starts at `bx`, after the labels' column; true when it can be chosen from (its
    /// label is greyed otherwise).
    fn subtitles_row(&mut self, ui: &mut Ui, o: Pos2, bx: f32, ffmpeg: bool) -> bool {
        let choice = self
            .video
            .as_ref()
            .and_then(|(_, c)| c.get(self.chosen))
            .cloned();
        // A playlist's quality is the same for every video (#2670): the sound alone has none.
        let audio = match &self.list {
            Some(l) => l.sound_only(),
            None => choice.as_ref().is_some_and(mdm_tools::resolve::is_audio),
        };
        // A part's would be the whole video's, out of step with it (#1662).
        // Subtitles only (#2542) takes them whatever Part says (it has no part), and a playlist
        // has no Part.
        let alone = self.subtitles_only();
        let on = !self.subs.is_empty()
            && !audio
            && !self.thumbnail_only()
            && (!self.part_on || alone || self.list.is_some());
        let items = sub_items(&self.subs, self.video.is_some(), self.offers_all());
        let shown: Vec<&str> = items.iter().map(String::as_str).collect();
        let pick = if on { self.sub_pick } else { 0 };
        if let Some(i) = winui::combo_light(
            ui,
            r(o, bx, 315.0, 200.0, 21.0),
            &shown,
            pick.min(shown.len().saturating_sub(1)),
            on,
            "video-subs",
        ) {
            self.sub_pick = i;
        }
        let chosen = on && self.sub_pick > 0;
        // A playlist's videos are MP4s, or MKVs when that file type is chosen (#2667): both hold
        // them. An MKV holds them whatever the choice's own file is.
        let holds = self.list.is_some()
            || choice.as_ref().is_some_and(|c| {
                mdm_tools::resolve::holds_subtitles(c) || self.container_of(c) == Container::Mkv
            });
        let mut embed = self.embed && chosen && ffmpeg && holds;
        let resp = winui::checkbox_until(
            ui,
            pos2(o.x + bx + 212.0, o.y + 319.0),
            &mut embed,
            // i18n: checkbox in Download video: subtitles go inside the video file instead of a separate .srt file beside it
            "Put them into the video",
            chosen && ffmpeg && holds,
            Some(o.x + (width(ui.ctx()) - 11.0)),
        );
        let resp = winui::why_disabled(
            resp,
            chosen && !ffmpeg,
            // i18n: why "Put them into the video" is greyed: ffmpeg (a helper program) is not installed
            "This needs ffmpeg",
        );
        let resp = winui::why_disabled(
            resp,
            chosen && ffmpeg && alone,
            // i18n: why "Put them into the video" is greyed in Download video: "Subtitles only" is chosen, which saves them as files without the video
            "Subtitles only saves them as files, without the video",
        );
        winui::why_disabled(
            resp,
            chosen && ffmpeg && !holds && !alone,
            // i18n: why "Put them into the video" is greyed: the chosen file type can't hold subtitles
            "Only MP4 and MKV videos can hold subtitles",
        );
        if chosen && ffmpeg && holds {
            self.embed = embed;
        }
        on
    }
}

/// Why Download Now is greyed while Part's times can't be (#1662), in English (`why_disabled`
/// translates it).
fn part_problem_text(problem: mdm_tools::part::Problem) -> &'static str {
    use mdm_tools::part::Problem;
    match problem {
        // i18n: why Download Now is greyed in Download video: a Part box holds something that isn't a time
        Problem::NotATime => crate::i18n::mark("Type the times as 1:30 or 1:02:03"),
        // i18n: why Download Now is greyed in Download video: Part's To time isn't after its From time
        Problem::Backwards => crate::i18n::mark("To must come after From"),
        // i18n: why Download Now is greyed in Download video: Part's To time is past the video's end
        Problem::PastEnd(_) => crate::i18n::mark("To is past the end of the video"),
        Problem::Whole => {
            // i18n: why Download Now is greyed in Download video: Part's times are the whole video's (untick Only a part to download it whole)
            crate::i18n::mark("That's the whole video: change From or To, or untick Only a part")
        }
    }
}

/// A playlist's Subtitles list (#2670): its videos aren't looked up one by one, so it offers the
/// last video's languages, the interface's and English, from the uploader, then the site's
/// automatic captions in them ("All the uploader's" comes first). A video without the language
/// chosen is saved without subtitles.
fn playlist_subs(pref: &Subs, interface: &str) -> Vec<SubChoice> {
    let mut codes: Vec<&str> = Vec::new();
    let wanted = pref.langs.iter().map(String::as_str);
    for c in wanted.chain([interface, "en"]).map(str::trim) {
        if !c.is_empty() && c != ALL_UPLOADERS && !codes.iter().any(|k| k.eq_ignore_ascii_case(c)) {
            codes.push(c);
        }
    }
    [false, true]
        .into_iter()
        .flat_map(|automatic| {
            codes.iter().map(move |c| SubChoice {
                code: (*c).to_owned(),
                name: sound_language_name(c, false),
                automatic,
            })
        })
        .collect()
}

/// "All the uploader's" is offered when they gave two languages or more.
fn all_offered(subs: &[SubChoice]) -> bool {
    subs.iter().filter(|s| !s.automatic).count() >= 2
}

/// The Subtitles list (English where it is MDM's words; combo_light shows them translated):
/// None, All the uploader's, then each language, the automatic ones marked.
fn sub_items(subs: &[SubChoice], looked_up: bool, all: bool) -> Vec<String> {
    let mut out = vec![if looked_up && subs.is_empty() {
        // i18n: in the Subtitles list of Download video: the video has no subtitles
        crate::i18n::mark("None on this page").to_owned()
    } else {
        // i18n: in the Subtitles list of Download video: download no subtitles
        crate::i18n::mark("None").to_owned()
    }];
    if all {
        // i18n: in the Subtitles list of Download video: every language the video's uploader gave
        out.push(crate::i18n::mark("All the uploader's").to_owned());
    }
    for s in subs {
        out.push(if s.automatic {
            crate::i18n::fmt(
                // i18n: in the Subtitles list of Download video: {language} = a language's name; the site made these subtitles automatically (speech recognition)
                crate::i18n::t("{language}, automatic"),
                &[("language", &s.name)],
            )
        } else {
            s.name.clone()
        });
    }
    out
}

/// The entry of the Subtitles list that `pref` (the last video's choice) stands for in this
/// video's: the same language (the uploader's before the automatic one, then any variant of
/// it: `pt` for `pt-BR`), every uploader's language again, or none.
fn pick_for(subs: &[SubChoice], pref: &Subs) -> usize {
    pick_in(subs, pref, all_offered(subs))
}

/// [`pick_for`], "All the uploader's" offered when `all` (a playlist's list always offers it).
fn pick_in(subs: &[SubChoice], pref: &Subs, all: bool) -> usize {
    let first = 1 + usize::from(all);
    let Some(want) = pref.langs.first() else {
        return 0;
    };
    if want == ALL_UPLOADERS {
        return if all {
            1
        } else {
            subs.iter()
                .position(|s| !s.automatic)
                .map_or(0, |i| i + first)
        };
    }
    let base = |c: &str| c.split(['-', '_']).next().unwrap_or(c).to_ascii_lowercase();
    subs.iter()
        .position(|s| s.code == *want && s.automatic == pref.automatic)
        .or_else(|| subs.iter().position(|s| s.code == *want))
        .or_else(|| subs.iter().position(|s| base(&s.code) == base(want)))
        .map_or(0, |i| i + first)
}

/// What the Subtitles list's entry `pick` asks yt-dlp for (0: none, then "All the uploader's"
/// when offered, then `subs` in order), put into the video when `embed`.
fn subs_at(subs: &[SubChoice], pick: usize, embed: bool, all: bool) -> Subs {
    match pick {
        0 => Subs {
            embed,
            ..Default::default()
        },
        1 if all => Subs {
            langs: vec![ALL_UPLOADERS.into()],
            automatic: false,
            embed,
        },
        i => match subs.get(i - 1 - usize::from(all)) {
            Some(c) => Subs {
                langs: vec![c.code.clone()],
                automatic: c.automatic,
                embed,
            },
            None => Subs {
                embed,
                ..Default::default()
            },
        },
    }
}

/// The subtitles saved with choice `c`, from the Subtitles list's choice `chosen`: none for a
/// sound-only choice or the picture alone; into the video only where its file type holds them
/// (and with ffmpeg, which VideoJob checks).
pub(crate) fn subs_for_choice(c: &Choice, chosen: &Subs) -> Subs {
    if mdm_tools::resolve::is_audio(c) || mdm_tools::resolve::thumbnail_only(&c.selector) {
        Subs::default()
    } else {
        Subs {
            embed: chosen.embed && mdm_tools::resolve::holds_subtitles(c),
            ..chosen.clone()
        }
    }
}

/// The subtitles the window would save with choice `c` of video `v` as it opens, untouched:
/// the last video's choice (`pref`, settings.video_subs) where this video has that language
/// ([`pick_for`]), else none. The browser's quality menu adds its choice with these.
pub(crate) fn default_subs(v: &Video, c: &Choice, pref: &Subs) -> Subs {
    let subs = mdm_tools::resolve::sub_choices(v, crate::i18n::code());
    let all = all_offered(&subs);
    subs_for_choice(
        c,
        &subs_at(&subs, pick_in(&subs, pref, all), pref.embed, all),
    )
}

/// What "Subtitles only" saves when the browser's video button asked for it with no language
/// picked there (#2731), as the Download video window would pick: the language of the last
/// video's choice (Options') when this video has it, else
/// [`mdm_tools::resolve::subs_only_pick`]'s (the interface's, the video's own, the first); none
/// when the video has none to offer.
pub(crate) fn subs_only_default(v: &Video, pref: &Subs) -> Subs {
    let subs = mdm_tools::resolve::sub_choices(v, crate::i18n::code());
    let all = all_offered(&subs);
    let kept = subs_at(&subs, pick_in(&subs, pref, all), false, all);
    if !kept.langs.is_empty() {
        return kept;
    }
    mdm_tools::resolve::subs_only_pick(&subs, crate::i18n::code(), v.language.as_deref())
        .map(|s| Subs {
            langs: vec![s.code.clone()],
            automatic: s.automatic,
            embed: false,
        })
        .unwrap_or_default()
}

/// #852: the help page's section on installing a JavaScript runtime for yt-dlp.
pub(crate) const JS_RUNTIME_HELP: &str = "video.md#javascript-runtime";

/// #2973: the help page's section on how MDM updates its own copies of helpers.
pub(crate) const HELPER_UPDATES_HELP: &str = "video.md#helper-updates";

/// #852: what a YouTube look-up yt-dlp made without a JavaScript runtime says: in the Download
/// video window, and in the browser's quality menu.
pub(crate) fn js_runtime_note() -> &'static str {
    // i18n: in Download video and the browser's video menu: yt-dlp had no JavaScript runtime, so YouTube listed only some qualities (often only the sound); Node.js and Deno are program names
    crate::i18n::t(
        "YouTube needs a JavaScript runtime to list its video qualities: install Node.js or Deno, then look it up again",
    )
}

/// #2973, #2731: what a failed look-up says when MDM ran the system's yt-dlp (which MDM never
/// updates automatically) and the failure looks like an outdated yt-dlp: in the Download video
/// window, and in the browser's quality menu.
pub(crate) fn outdated_system_ytdlp_note() -> &'static str {
    // i18n: in Download video and the browser's video menu: the look-up failed with an error typical of an outdated yt-dlp, and MDM ran the computer's own copy (not MDM's auto-updated copy); yt-dlp is a program name
    crate::i18n::t("Your system's yt-dlp may be out of date; MDM updates its own copy.")
}

/// The title of the page the browser played video `v` on (`mdm_ipc::Command::video_title`,
/// trimmed), when yt-dlp knows `v` only by the address it looked up, `page` (on some servers
/// that part is a long hash, #345), or only by the page's own title (`Video::page_titled`: it has
/// no reader for the site, and a player embedded in another site's page has its own: "Watch
/// file.mp4 - VOE", where the tab names the episode, #1351). None otherwise: the title a site's
/// reader knows the video by stays (a YouTube video in an article's frame keeps its own). The
/// Download video window and the browser's quality menu both name a video by it.
///
/// A page that shows one file is often titled with the file's name (Dropbox's, a server's own
/// listing: `Episode 31.mp4`): its video or sound extension is left out, as the choice's type
/// follows the name (it was `Episode 31.mp4.mp4`, #622).
pub(crate) fn page_title<'a>(
    context: &'a mdm_ipc::Command,
    v: &Video,
    page: &str,
) -> Option<&'a str> {
    title_given(context)
        .filter(|_| v.page_titled || mdm_tools::resolve::named_after_address(&v.title, page))
}

/// The title of the page a video was sent from by the browser, as its file is named after it
/// ([`page_title`]); none when it sent none.
pub(crate) fn title_given(context: &mdm_ipc::Command) -> Option<&str> {
    context
        .video_title
        .as_deref()
        .map(|t| without_media_extension(t.trim()))
        .filter(|t| !t.is_empty())
}

/// The address yt-dlp reads for the video's `page` a browser sent, and the browser's request for
/// it (`context`).
pub(crate) fn page_context(
    page: &str,
    mut context: mdm_ipc::Command,
) -> (String, mdm_ipc::Command) {
    let own = mdm_tools::pages::video_address(page);
    // An embedded player taken to the video's own page (#359): the site that embedded it
    // isn't that page's referer, and Dailymotion refuses its own page asked with one (403).
    if own != page {
        context.referer = None;
    }
    (own, context)
}

/// `title` without a video or sound file's extension at its end (`Episode 31.mp4` → `Episode
/// 31`); as it is otherwise, or when nothing would be left.
pub(crate) fn without_media_extension(title: &str) -> &str {
    let media = |ext: &str| {
        mdm_engine::naming::TYPES.iter().any(|(t, e)| {
            e.eq_ignore_ascii_case(ext)
                && (t.starts_with("video/") || t.starts_with("audio/") || *t == "application/ogg")
        })
    };
    match title.rsplit_once('.') {
        Some((stem, ext)) if media(ext) && !stem.trim().is_empty() => stem.trim_end(),
        _ => title,
    }
}

/// The file name a choice of type `c` gets for a video titled `title`: made safe, with the
/// choice's type (as an MP4 is asked for).
#[cfg(test)]
pub(crate) fn file_name(title: &str, c: &Choice) -> String {
    file_name_in(title, c, Container::Mp4)
}

/// [`file_name`] for a video saved in `container` (#2667, as [`container_for`] gives it): an MKV's
/// `.mkv`, else the choice's own type.
pub(crate) fn file_name_in(title: &str, c: &Choice, container: Container) -> String {
    let stem = mdm_engine::naming::sanitize(title);
    format!("{stem}.{}", saved_ext(c, container))
}

/// A file name given for a video (#3163) without a video or sound type at its end, which the
/// chosen quality's type replaces (`Talk.mp4` is `Talk`); any other ending is part of the name.
fn given_stem(name: &str) -> String {
    const TYPES: [&str; 16] = [
        "mp4", "m4v", "webm", "mkv", "mov", "flv", "3gp", "avi", "m4a", "mp3", "opus", "ogg",
        "oga", "aac", "wav", "flac",
    ];
    let name = mdm_engine::naming::sanitize(name.trim());
    match name.rsplit_once('.') {
        Some((stem, ext))
            if !stem.is_empty() && TYPES.iter().any(|t| t.eq_ignore_ascii_case(ext)) =>
        {
            stem.to_owned()
        }
        _ => name,
    }
}

/// The type of the file choice `c` is saved as in `container` (#2667): `mkv`, else its own.
fn saved_ext(c: &Choice, container: Container) -> String {
    match container {
        Container::Mkv => "mkv".to_owned(),
        Container::Mp4 => c.ext.clone(),
    }
}

/// `name` with its type `was` (`Talk.mp4`, any case) made `now` (`Talk.mkv`); a name of another
/// type (typed so) stays as it is.
fn with_type(name: &str, was: &str, now: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if ext.eq_ignore_ascii_case(was) && !stem.is_empty() => {
            format!("{stem}.{now}")
        }
        _ => name.to_owned(),
    }
}

/// Why Part (and a phone's Subtitles) are greyed while Thumbnail only is chosen (#3524).
pub(crate) const THUMBNAIL_ALONE: &str =
    // i18n: why Part and Subtitles are greyed in Download video: "Thumbnail only" is chosen, which saves the video's picture and nothing else
    crate::i18n::mark("Thumbnail only saves the picture, without the video");

/// A choice that is a video, which can go into an MKV (#2667): not a sound alone, not the
/// subtitles or the picture alone (they keep their own files).
pub(crate) fn takes_container(c: &Choice) -> bool {
    !mdm_tools::resolve::is_audio(c)
        && !mdm_tools::resolve::subtitles_only(&c.selector)
        && !mdm_tools::resolve::thumbnail_only(&c.selector)
}

/// The file choice `c` is saved in when `chosen` is the one asked for (#2667): an MKV for a video
/// with ffmpeg (`ffmpeg`: it joins and moves the streams), else as before (an MP4 for a merge,
/// the choice's own file for one).
pub(crate) fn container_for(c: &Choice, chosen: Container, ffmpeg: bool) -> Container {
    if ffmpeg && takes_container(c) {
        chosen
    } else {
        Container::Mp4
    }
}

/// The Download video window's look-up of `page` with the browser's context: yt-dlp's, or, when
/// yt-dlp read the page generically, the video the page declares its own (#1076,
/// `mdm_tools::declared`, the page read as Options says MDM's own requests go), which the
/// download then keeps as its address. A plain file's size is asked of its server, as yt-dlp
/// doesn't say it (#320).
/// yt-dlp's answer kept in `info` for the download chosen from it (#2201) when it
/// is the page's own video (not one the page declares, whose address differs); `info` fails
/// otherwise, and the download reads the page itself.
pub(crate) fn look_up(
    exe: &std::path::Path,
    page: &str,
    browser: &mdm_tools::proc::FromBrowser,
    rt: &tokio::runtime::Handle,
    info: Option<&InfoSlot>,
) -> Result<(Looked, Option<Declared>), String> {
    // Whatever happens below, a look-up still pending when this returns is a failed one.
    struct Settle<'a>(Option<&'a InfoSlot>);
    impl Drop for Settle<'_> {
        fn drop(&mut self) {
            if let Some(i) = self.0 {
                i.fail();
            }
        }
    }
    let _settle = Settle(info);
    // A site this edition doesn't download from (edition.rs): not asked at all.
    if let Some(why) = crate::edition::refused(page) {
        return Err(why);
    }
    let reader = mdm_tools::streams::Engine {
        handle: rt.clone(),
        opts: crate::settings::own_net(),
    };
    let (mut looked, kept, declared) =
        mdm_tools::declared::look_up(exe, page, browser, &reader).map_err(|e| e.to_string())?;
    if let (Some(info), Looked::Video(_), None) = (info, &looked, &declared) {
        info.fill(kept.json, kept.without_cookies);
    }
    if let Looked::Video(v) = &mut looked
        && v.needs_size()
    {
        let size = match &declared {
            Some(d) => direct_size(rt, &d.address, &d.browser(browser)),
            None => direct_size(rt, page, browser),
        };
        if let Some(size) = size {
            v.set_size(size);
        }
    }
    if let Looked::Video(v) = &mut looked {
        server_sizes(rt, v);
    }
    Ok((looked, declared))
}

/// The browser's request context `context` for the video a page declares (#1076, `d`), as its
/// download keeps it: the page as its Referer, the browser's User-Agent and cookie jar, not the
/// page's own Cookie header nor a stream's Origin (`Declared::browser`).
fn declared_context(context: &mdm_ipc::Command, d: &Declared) -> mdm_ipc::Command {
    mdm_ipc::Command {
        referer: Some(d.page.clone()),
        origin: None,
        cookies: None,
        ..context.clone()
    }
}

/// yt-dlp's look-up of `page` with the browser's context, as the browser's quality menu makes it
/// (videolookup.rs), with its answer as it gave it, when it gave one (kept for the download
/// chosen there, `mdm_tools::video::Preloaded`): a plain file's size is asked of its server, as
/// yt-dlp doesn't say it (#320).
pub(crate) fn look_up_kept(
    exe: &std::path::Path,
    page: &str,
    browser: &mdm_tools::proc::FromBrowser,
    rt: &tokio::runtime::Handle,
) -> (Result<Looked, String>, Option<mdm_tools::proc::LookedUp>) {
    let (mut res, kept) = match mdm_tools::resolve::look_up_kept(exe, page, browser) {
        Ok((looked, out)) => (Ok(looked), Some(out)),
        Err(e) => (Err(e.to_string()), None),
    };
    if let Ok(Looked::Video(v)) = &mut res
        && v.needs_size()
        && let Some(size) = direct_size(rt, page, browser)
    {
        v.set_size(size);
    }
    if let Ok(Looked::Video(v)) = &mut res {
        server_sizes(rt, v);
    }
    (res, kept)
}

/// yt-dlp's view of the browser's request context.
pub fn from_browser(c: &mdm_ipc::Command) -> mdm_tools::proc::FromBrowser {
    mdm_tools::proc::FromBrowser {
        private: c.private,
        referer: c.referer.clone(),
        origin: c.origin.clone(),
        user_agent: c.user_agent.clone(),
        cookies: c.cookies.clone(),
        jar: c.cookie_jar.clone(),
        google: c.google_account.clone(),
        agent: Default::default(),
    }
}

/// A saved row keeps its private origin when its memory-only browser context is gone.
pub fn from_item(item: &crate::model::Item) -> mdm_tools::proc::FromBrowser {
    mdm_tools::proc::FromBrowser {
        private: item.is_private_window(),
        ..from_browser(&item.context)
    }
}

/// Explain an authentication refusal without suggesting the normal profile for a private row.
pub(crate) fn private_auth_error(e: &str) -> Option<String> {
    let lower = e.to_ascii_lowercase();
    [
        "sign in", "log in", "login", "private video", "members-only", "members only",
        "authentication", "anti-bot", "not a bot", "confirm your age",
    ]
    .iter()
    .any(|s| lower.contains(s))
    .then(|| {
        let hint = crate::i18n::t(
            // i18n: a private-window video's authentication failure: only cookies supplied by that private window may be used, even after restarting MDM
            "Private-window downloads do not use Cookies for video sites from Options. Open the page in a private window, sign in there, and use its Download video button again.",
        );
        format!("{e}\n\n{hint}")
    })
}

/// Whose cookies a look-up actually used, for its error message as well as its arguments.
pub(crate) fn request_error(e: &str, browser: &mdm_tools::proc::FromBrowser) -> String {
    if browser.private
        && let Some(message) = private_auth_error(e)
    {
        return message;
    }
    let sent = !browser.jar.is_empty()
        || browser
            .cookies
            .as_deref()
            .is_some_and(|c| !c.trim().is_empty());
    let store = (!browser.private && !sent)
        .then(mdm_tools::proc::browser_cookies)
        .flatten();
    lookup_error(e, sent, store.as_ref())
}

/// The size the server says for a plain file at `page`, asked as the browser would (its Referer,
/// its Origin, its cookies, its user agent). None when it won't say: the window then says "size unknown", as
/// it always did. A cookie jar (a whole site's cookies, for yt-dlp) isn't used: the header is.
fn direct_size(
    rt: &tokio::runtime::Handle,
    page: &str,
    browser: &mdm_tools::proc::FromBrowser,
) -> Option<u64> {
    use reqwest::header::{COOKIE, HeaderMap, HeaderValue, ORIGIN, REFERER};
    let url = url::Url::parse(page).ok()?;
    let mut headers = HeaderMap::new();
    for (name, value) in [
        (REFERER, &browser.referer),
        (ORIGIN, &browser.origin),
        (COOKIE, &browser.cookies),
    ] {
        if let Some(v) = value.as_deref().and_then(|v| HeaderValue::from_str(v).ok()) {
            headers.insert(name, v);
        }
    }
    let mut opts = crate::settings::own_net();
    if let Some(agent) = &browser.user_agent {
        opts.speak_as(agent.clone());
    }
    rt.block_on(mdm_engine::probe(url, headers, &opts))
        .ok()?
        .size
}

/// How long the servers of a page's unsized formats are waited for, all together (#2199).
const SIZES_WAIT: std::time::Duration = std::time::Duration::from_secs(6);
/// The most formats asked about: a page with many is a stream's, whose sizes come otherwise.
const SIZES_MAX: usize = 16;

/// The sizes yt-dlp didn't say of a page's plain-file formats (#2199: Instagram's), asked of
/// their servers with the headers yt-dlp would send, all at once and within [`SIZES_WAIT`]:
/// the qualities then show their size instead of "size unknown". One that doesn't answer in
/// time, or doesn't say, stays without.
fn server_sizes(rt: &tokio::runtime::Handle, v: &mut mdm_tools::resolve::Video) {
    use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
    let asks = v.sizes_to_ask();
    if asks.is_empty() {
        return;
    }
    let opts = crate::settings::own_net();
    let found: Vec<(usize, u64)> = rt.block_on(async {
        let mut set = tokio::task::JoinSet::new();
        for (index, address, sent) in asks.into_iter().take(SIZES_MAX) {
            let Ok(url) = url::Url::parse(&address) else {
                continue;
            };
            let mut headers = HeaderMap::new();
            let mut opts = opts.clone();
            for (name, value) in sent {
                if name.eq_ignore_ascii_case("user-agent") {
                    opts.speak_as(value);
                } else if let (Ok(n), Ok(v)) = (
                    HeaderName::from_bytes(name.as_bytes()),
                    HeaderValue::from_str(&value),
                ) {
                    headers.insert(n, v);
                }
            }
            set.spawn(async move {
                let size = mdm_engine::probe(url, headers, &opts).await.ok()?.size?;
                Some((index, size))
            });
        }
        let mut found = Vec::new();
        let _ = tokio::time::timeout(SIZES_WAIT, async {
            while let Some(done) = set.join_next().await {
                if let Ok(Some(f)) = done {
                    found.push(f);
                }
            }
        })
        .await;
        set.abort_all();
        found
    });
    for (index, size) in found {
        v.set_format_size(index, size);
    }
}

/// A browser's name as people know it, from yt-dlp's (`chrome`: Chrome).
pub fn browser_label(name: &str) -> &'static str {
    match name {
        "firefox" => "Firefox",
        "chrome" => "Chrome",
        "edge" => "Edge",
        "brave" => "Brave",
        "opera" => "Opera",
        "vivaldi" => "Vivaldi",
        "chromium" => "Chromium",
        "whale" => "Whale",
        "safari" => "Safari",
        _ => "?",
    }
}

/// yt-dlp's reason in plain words where it is one users meet often; otherwise its own text.
/// `sent`: the browser's extension passed the page's cookies; `store`: else, the browser whose
/// cookies yt-dlp read (Options → Sites Logins → Cookies for video sites, #229).
pub(crate) fn lookup_error(
    e: &str,
    sent: bool,
    store: Option<&mdm_tools::proc::BrowserCookies>,
) -> String {
    let lower = e.to_ascii_lowercase();
    let browser = store.map_or("?", |b| browser_label(&b.browser));
    let named = |text: &str| crate::i18n::fmt(crate::i18n::t(text), &[("browser", browser)]);
    // The browser's cookies yt-dlp couldn't read come first: the site's "sign in" that follows
    // is only their result.
    if store.is_some() && mdm_tools::proc::cookie_trouble(&lower) {
        return if lower.contains("could not copy chrome cookie database") {
            // i18n: the Download video window: yt-dlp couldn't read the cookies of the browser chosen in Options (Chrome, Edge...), which holds them while it runs; {browser} = its name
            named(
                "yt-dlp can't read {browser}'s cookies while {browser} is open. Close {browser} and look the page up again, or choose Firefox in Options → Sites Logins.",
            )
        } else if lower.contains("could not find") {
            // i18n: the Download video window: the browser chosen in Options has no cookies on this computer (not installed, or another profile); {browser} = its name
            named(
                "yt-dlp found no cookies of {browser} on this computer. Check the browser and its profile in Options → Sites Logins.",
            )
        } else if cfg!(windows)
            && (lower.contains("decrypt") || lower.contains("unknown cookie version"))
        {
            // i18n: the Download video window: Chrome 127 and later (and Edge, Brave) on Windows encrypt their cookies so only they can read them; {browser} = its name
            named(
                "{browser} keeps its cookies locked to itself on Windows, so yt-dlp can't read them. Choose Firefox in Options → Sites Logins, or use the Download video button over the video in {browser}.",
            )
        } else if ["keyring", "secretstorage", "kwallet", "decrypt"]
            .iter()
            .any(|k| lower.contains(k))
        {
            // i18n: the Download video window (Linux, macOS): the key to the browser's cookies is in the system's keyring (GNOME Keyring, KWallet, the macOS keychain), which didn't give it; {browser} = its name
            named(
                "yt-dlp couldn't get the key to {browser}'s cookies from the system's keyring. Unlock the keyring and look the page up again.",
            )
        } else {
            crate::i18n::fmt(
                // i18n: the Download video window: yt-dlp couldn't read the cookies of the browser chosen in Options; {browser} = its name, {error} = yt-dlp's words
                crate::i18n::t("yt-dlp couldn't read {browser}'s cookies: {error}"),
                &[("browser", browser), ("error", e)],
            )
        };
    }
    // A site's bot check turned yt-dlp away (#317).
    let plain = if lower.contains("anti-bot") {
        if store.is_some() {
            // i18n: the Download video window: the site's bot check (Cloudflare) turned yt-dlp away though it had the cookies of the browser chosen in Options; {browser} = its name
            return named(
                "The site's bot check (Cloudflare) refused yt-dlp, even with {browser}'s cookies. Use the Download video button over the video in {browser}, or try the page again later.",
            );
        }
        if sent {
            // i18n: the Download video window: the site's bot check (Cloudflare) turned yt-dlp away though the browser's extension passed the page's cookies
            "The site's bot check (Cloudflare) refused yt-dlp, even with your browser's cookies for this page. Try again later, or from another browser."
        } else {
            // i18n: the Download video window: the site's bot check (Cloudflare) turned yt-dlp away and no browser cookies were used
            "The site's bot check (Cloudflare) refused yt-dlp. If the page opens in your browser, choose that browser in Options → Sites Logins → Cookies for video sites and look the page up again, or use the Download video button over the video."
        }
    } else if mdm_tools::proc::untrusted_certificate(e) {
        // i18n: the Download video window: the site's certificate is trusted neither by yt-dlp nor by the computer (asked again with the computer's certificates, #955); usually an antivirus or a proxy that reads secure (HTTPS) connections signs sites with a certificate of its own
        "The site's certificate isn't trusted, by yt-dlp nor by this computer: an antivirus's web filter or a proxy that reads HTTPS may be in the way. Turn its HTTPS scanning off, or add its certificate to the computer's, then look the page up again."
    } else if lower.contains("drm") {
        // i18n: the Download video window: the page's video is copy-protected
        "This video is protected (DRM): no tool can save it."
    } else if lower.contains("unsupported url")
        // A phone: the page sent yt-dlp to the site's sign-in page (its address says so), which
        // has no video: it is the sign-in that is missing (MDM's browser signs in, videophone.rs).
        && !(cfg!(target_os = "android") && asks_sign_in(&lower))
    {
        if cfg!(target_os = "android") {
            // i18n: the phone's Download video page: yt-dlp found no video on the page; "Video found" is the name of the button MDM's browser shows over a page that plays a video
            "No video found on this page. Open it in MDM's browser, play the video, then tap Video found."
        } else {
            // i18n: the Download video window: yt-dlp found no video on the page
            "No video found on this page. Play the video, then use the Download video button over it."
        }
    } else if mdm_tools::proc::cut_short(e) {
        // i18n: the Download video window: the site's page came cut short or the connection dropped while yt-dlp read it (asked twice already)
        "The site stopped sending the page partway through. Check the connection and look the page up again in a moment."
    } else if cfg!(target_os = "android")
        && [
            "no address associated with hostname",
            "name or service not known",
            "temporary failure in name resolution",
            "nodename nor servname",
        ]
        .iter()
        .any(|k| lower.contains(k))
    {
        // i18n: the phone's Download video page: the site's name couldn't be looked up (no internet, or a mistyped address)
        "The site couldn't be reached: check the address and the phone's internet connection, then look it up again."
    } else if cfg!(target_os = "android")
        && [
            "record layer failure",
            "eof occurred in violation of protocol",
            "connection aborted",
            "network is unreachable",
            "timed out",
        ]
        .iter()
        .any(|k| lower.contains(k))
    {
        // i18n: the phone's Download video page: the connection to the site broke off while the page was read (a network filter, a weak connection)
        "The connection to the site broke off. Check the phone's internet connection, then look it up again."
    } else if cfg!(target_os = "android") && lower.contains("rate-limit reached or login required")
    {
        // i18n: the phone's Download video page: Instagram gave nothing, which it does both when it wants the viewer signed in and when it limits requests for a while
        "Instagram didn't give this video: it may want you signed in, or it is limiting requests for a while. Sign in with MDM's browser, or look it up again later."
    } else if asks_sign_in(&lower) {
        if store.is_some() {
            // i18n: the Download video window: the site asked for a sign-in although yt-dlp had the cookies of the browser chosen in Options; {browser} = its name
            return named(
                "The site wants you signed in, even with {browser}'s cookies. Sign in to it in {browser}, then look the page up again.",
            );
        }
        if sent {
            // i18n: the Download video window: the site asked for a sign-in although the browser's extension passed the page's cookies
            "The site wants you signed in, even with your browser's cookies for this page. Sign in to it in your browser, then try again."
        } else if mdm_tools::cookiefile::chosen().is_some() {
            // i18n: the Download video window: the site asked for a sign-in; Options → Sites Logins → Cookies for video sites is From a file, and that file gave no working sign-in for the site
            "The site wants you signed in, and your cookie file has no working sign-in for it. Sign in to the site in your browser, export its cookies to that file again, then try again."
        } else if cfg!(target_os = "android") {
            // i18n: the Download video window on a phone: the site lets only signed-in viewers have this video; the button under it opens the site in MDM's browser to sign in
            "This site lets only signed-in viewers have this video. Sign in to it with MDM's browser, then try again."
        } else {
            // i18n: the Download video window: the video needs the user to be signed in
            "This video needs you to be signed in. Use the Download video button over it in your browser, which passes your sign-in on, or choose your browser in Options → Sites Logins → Cookies for video sites."
        }
    } else {
        return plain_tool_error(e);
    };
    crate::i18n::t(plain).to_owned()
}

/// A look-up's error that asks for the viewer to be signed in (yt-dlp's words, any case).
pub(crate) fn asks_sign_in(e: &str) -> bool {
    let lower = e.to_ascii_lowercase();
    lower.contains("sign in")
        || lower.contains("login")
        || lower.contains("logged in")
        || lower.contains("log in")
        || lower.contains("--cookies")
        || lower.contains("--username")
        || lower.contains("private video")
}

/// yt-dlp's own words without what only a command line can act on (#2205): its "please report
/// this issue on GitHub" and "update with yt-dlp -U" advice, and its suggested options
/// (`--cookies...`).
pub(crate) fn plain_tool_error(e: &str) -> String {
    let mut out = e.trim().to_owned();
    for cut in [
        "; please report this issue",
        ". please report this issue",
        " please report this issue",
        "; Confirm you are on the latest version",
        " Confirm you are on the latest version",
        " Use --cookies",
        " See  https://github.com/yt-dlp",
        " See https://github.com/yt-dlp",
    ] {
        if let Some(at) = out.find(cut) {
            out.truncate(at);
        }
    }
    let out = out.trim_end_matches([' ', ';', ',']).to_owned();
    if out.is_empty() { e.to_owned() } else { out }
}

/// A choice's size as its line shows it, and as a screen reader says it: the bytes of the
/// streams it downloads, or an estimate marked as one ("~532 MB", "about 532 MB"; #801).
pub(crate) fn choice_size(c: &Choice) -> (String, String) {
    let Some(bytes) = c.size else {
        // i18n: the video's file size is not known
        let unknown = crate::i18n::t("size unknown").to_owned();
        return (unknown.clone(), unknown);
    };
    let size = crate::dialogs::dialog_size(bytes);
    if !c.approx {
        return (size.clone(), size);
    }
    (
        crate::i18n::ltr(&format!("~{size}")),
        crate::i18n::fmt(
            // i18n: a file size that is only an estimate, as a screen reader says it in the Download video window's list of qualities; {size} is "532 MB"
            crate::i18n::t("about {size}"),
            &[("size", &size)],
        ),
    )
}

/// A sound language's name (#1961): in its own words, then in English when they differ and the
/// interface isn't in that language ("Deutsch · German", "हिन्दी · Hindi", "English"); the
/// original marked, and an audio description said. A code MDM's table of languages doesn't know
/// is shown as it is.
pub(crate) fn sound_language_name(code: &str, original: bool) -> String {
    let lower = code.trim().to_ascii_lowercase();
    // YouTube's audio description is its language's code with `-desc`.
    let (lang, described) = match lower.strip_suffix("-desc") {
        Some(l) => (l.to_owned(), true),
        None => (lower.clone(), false),
    };
    // The old codes some sites still send.
    let lang = match lang.as_str() {
        "iw" => "he".to_owned(),
        "in" => "id".to_owned(),
        "jw" => "jv".to_owned(),
        _ => lang,
    };
    let base = mdm_tools::resolve::base_language(&lang);
    // A region the table names when the code has it (`pt-br`), else the language alone, its
    // region left out (the table's `es` is Spain's; a site's `es` may be Latin America's).
    let alone = |s: &str| s.split(" (").next().unwrap_or(s).trim().to_owned();
    let named = crate::i18n::info(&lang)
        .filter(|_| lang.contains('-'))
        .map(|i| (i.native.to_owned(), alone(i.english)))
        .or_else(|| {
            crate::i18n::info_of_language(&base).map(|i| (alone(i.native), alone(i.english)))
        });
    let name = match named {
        Some((native, english))
            if english != alone(&native)
                && mdm_tools::resolve::base_language(crate::i18n::code()) != base =>
        {
            format!("{native} · {english}")
        }
        Some((native, _)) => native,
        None => code.trim().to_owned(),
    };
    let name = if described {
        crate::i18n::fmt(
            // i18n: in Download video's Sound list: a language's sound track that describes the picture for people who can't see it; {language} is the language's name
            crate::i18n::t("{language}, audio description"),
            &[("language", &name)],
        )
    } else {
        name
    };
    if original {
        crate::i18n::fmt(
            // i18n: in Download video's Sound list and the browser's video menu: the video's own sound, the language it was made in (the others are dubbed); {language} is the language's name
            crate::i18n::t("{language}, original"),
            &[("language", &name)],
        )
    } else {
        name
    }
}

/// The languages Options offers for videos' sound (#1961): the ones sites dub into most
/// (YouTube's dubbed tracks), the interface's own and the one chosen (`chosen`, a code), each
/// once, by their English names.
pub(crate) fn sound_language_choices(chosen: &str) -> Vec<String> {
    const DUBBED: [&str; 31] = [
        "ar", "bn", "zh", "nl", "en", "fil", "fr", "de", "el", "he", "hi", "id", "it", "ja", "ko",
        "ml", "ms", "fa", "pl", "pt", "ro", "ru", "es", "sv", "ta", "te", "th", "tr", "uk", "ur",
        "vi",
    ];
    let mut codes: Vec<String> = DUBBED.iter().map(|c| (*c).to_owned()).collect();
    for extra in [
        mdm_tools::resolve::base_language(crate::i18n::code()),
        chosen.trim().to_owned(),
    ] {
        if mdm_tools::resolve::language_code(&extra).is_some()
            && !codes.iter().any(|c| c.eq_ignore_ascii_case(&extra))
        {
            codes.push(extra);
        }
    }
    let english = |c: &str| {
        crate::i18n::info_of_language(&mdm_tools::resolve::base_language(c))
            .map_or_else(|| c.to_owned(), |i| i.english.to_owned())
    };
    codes.sort_by_key(|c| english(c));
    codes
}

/// A choice's label in the user's language: the audio choice's words translated, the rest (a
/// resolution, a type) as they are, kept left to right.
pub(crate) fn choice_label(label: &str) -> String {
    if let Some(rest) = label.strip_prefix(mdm_tools::resolve::COMPATIBLE) {
        let height = rest.trim_start_matches([' ', '·']).trim();
        return crate::i18n::fmt(
            // i18n: a choice in the Download video window: the best H.264 video with AAC sound, an MP4 that every video editor, TV and phone plays; keep "(H.264 + AAC)" as it is; {height} is the resolution (1080p)
            crate::i18n::t("Most compatible (H.264 + AAC) · {height}"),
            &[("height", &crate::i18n::ltr(height))],
        );
    }
    if label == mdm_tools::resolve::SUBS_ONLY_LABEL {
        // i18n: a choice in the Download video window, after the "Audio only" ones: only the subtitles chosen in the Subtitles list, saved as files (.srt), without the video
        return crate::i18n::t("Subtitles only").to_owned();
    }
    if label == mdm_tools::resolve::THUMB_ONLY_LABEL {
        // i18n: a choice in the Download video window, after the "Audio only" ones: only the picture the site shows for the video (its thumbnail, its cover), saved as an image file (.jpg), without the video
        return crate::i18n::t("Thumbnail only").to_owned();
    }
    if let Some(kind) = label.strip_prefix(mdm_tools::resolve::AUDIO_ORIGINAL) {
        return crate::i18n::fmt(
            // i18n: a choice in the Download video window: only the sound, the site's own file as it is (not converted); {type} is WEBM, M4A…
            crate::i18n::t("Audio only, original {type}"),
            &[("type", &crate::i18n::ltr(kind.trim()))],
        );
    }
    match label.strip_prefix(mdm_tools::resolve::AUDIO_ONLY) {
        Some(kind) => crate::i18n::fmt(
            // i18n: a choice in the Download video window: only the sound; {type} is MP3, M4A…
            crate::i18n::t("Audio only {type}"),
            &[("type", &crate::i18n::ltr(kind.trim()))],
        ),
        None => crate::i18n::ltr(label),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2205: what QA saw from Instagram and Vimeo, said in words a person can act on.
    #[test]
    fn tool_errors_lose_their_command_line_advice() {
        let ig = "yt-dlp failed: [Instagram] DDmBy_zRria: Unable to download webpage: 166326 bytes read (caused by <IncompleteRead(166326 bytes read)>); please report this issue on https://github.com/yt-dlp/yt-dlp/issues?q= , filling out the appropriate issue template.";
        let said = lookup_error(ig, false, None);
        assert!(!said.contains("github"), "{said}");
        assert!(!said.contains("IncompleteRead"), "{said}");
        let vimeo = "yt-dlp failed: [vimeo] 76979871: The web client only works when logged in. Use --cookies, --cookies-from-browser, --username and --password, --netrc-cmd, or --netrc (vimeo) to provide account credentials.";
        let said = lookup_error(vimeo, false, None);
        assert!(!said.contains("--cookies"), "{said}");
        assert_eq!(
            plain_tool_error(
                "yt-dlp failed: [x] 1: Something broke; please report this issue on https://github.com/yt-dlp/yt-dlp/issues"
            ),
            "yt-dlp failed: [x] 1: Something broke"
        );
        assert_eq!(plain_tool_error("plain words"), "plain words");
    }

    /// The builder start_video uses must remember a kept row's origin after serde drops its
    /// request context; in-session private context and ordinary rows keep their own behavior.
    #[test]
    fn private_video_cookie_policy_survives_a_restart() {
        let page: url::Url = "https://videos.test/watch".parse().unwrap();
        for private in [false, true] {
            let mut item = crate::model::Item::new(
                1,
                page.clone(),
                PathBuf::from("Clip.mp4"),
                Category::Video,
            );
            item.video = Some(crate::model::VideoSpec {
                selector: "best".into(),
                subs: Default::default(),
                external_subs: Vec::new(),
                parts: vec![],
                named: false,
                chapter_files: vec![],
                duration: None,
                part: None,
                container: Default::default(),
            });
            item.private_window = private;
            item.context.private = private;
            item.context.cookies = Some("sid=private-secret".into());
            let saved = serde_json::to_string(&item).unwrap();
            assert!(!saved.contains("private-secret"));
            let reloaded: crate::model::Item = serde_json::from_str(&saved).unwrap();
            assert!(!reloaded.context.private);
            assert!(reloaded.context.cookies.is_none());
            let browser = from_item(&reloaded);
            assert_eq!(browser.private, private);
            let (args, file) = browser.args(page.as_str()).unwrap();
            assert!(file.is_none());
            assert_eq!(
                args.iter().any(|a| a == "--no-cookies-from-browser"),
                private
            );
            if private {
                let cmd = mdm_tools::proc::ytdlp(
                    std::path::Path::new("yt-dlp"),
                    &[],
                    &args,
                    page.as_str(),
                )
                .unwrap();
                assert!(!cmd.get_args().any(|a| a == "--cookies-from-browser"));
                assert!(!mdm_tools::proc::has_cookies(&args));
            } else {
                assert!(args.is_empty(), "normal rows still allow Options' fallback");
            }
        }
        let mut item =
            crate::model::Item::new(2, page.clone(), PathBuf::from("Clip.mp4"), Category::Video);
        item.context.private = true;
        assert!(
            !item.private_window,
            "also protect a memory-only private context"
        );
        assert!(
            from_item(&item)
                .args(page.as_str())
                .unwrap()
                .0
                .contains(&"--no-cookies-from-browser".into())
        );
        item.context.cookies = Some("sid=private".into());
        let browser = from_item(&item);
        let (args, file) = browser.args(page.as_str()).unwrap();
        assert!(file.is_some());
        assert!(args.contains(&"--cookies".into()));
        assert!(!args.contains(&"--no-cookies-from-browser".into()));
        assert!(
            from_browser(&item.context).private,
            "fresh private look-ups too"
        );
    }

    #[test]
    fn a_private_video_authentication_error_explains_its_cookie_policy() {
        let refusal = "ERROR: Private video. Sign in to watch.";
        let browser = mdm_tools::proc::FromBrowser {
            private: true,
            ..Default::default()
        };
        let message = request_error(refusal, &browser);
        assert!(message.starts_with(refusal), "{message}");
        assert!(message.contains("Private-window downloads do not use Cookies for video sites"));
        assert!(message.contains("private window"));
        assert!(!request_error(refusal, &Default::default()).contains("Private-window downloads"));
        assert_eq!(private_auth_error("HTTP Error 500"), None);
    }

    /// #359: a Dailymotion player embedded in another site is looked up at the video's own page,
    /// without that site as its Referer (Dailymotion answers 403); any other page keeps it.
    #[test]
    fn an_embedded_player_taken_to_its_page_drops_the_embedding_sites_referer() {
        let from = |page: &str| {
            let context = mdm_ipc::Command {
                referer: Some("https://news.test/article".into()),
                ..Default::default()
            };
            VideoDialog::for_page(PathBuf::from("v"), page, context)
        };
        let embed = from("https://geo.dailymotion.com/player/x1abc.html?video=x9xyz12");
        assert_eq!(embed.page, "https://www.dailymotion.com/video/x9xyz12");
        assert_eq!(embed.context().referer, None);
        let plain = from("https://player.vimeo.test/video/1");
        assert_eq!(
            plain.context().referer.as_deref(),
            Some("https://news.test/article")
        );
    }

    /// #317: Cloudflare's check in plain words, saying what to try for each kind of cookies had.
    #[test]
    fn a_bot_check_says_what_to_try() {
        let check = "yt-dlp failed: [generic] Got HTTP Error 403 caused by Cloudflare anti-bot challenge; try again with --extractor-args \"generic:impersonate\"";
        let none = lookup_error(check, false, None);
        assert!(none.contains("bot check"), "{none}");
        assert!(none.contains("Cookies for video sites"), "{none}");
        let sent = lookup_error(check, true, None);
        assert!(sent.contains("even with your browser's cookies"), "{sent}");
        let firefox = mdm_tools::proc::BrowserCookies::new("firefox", "").unwrap();
        let chrome_had = lookup_error(check, false, Some(&firefox));
        assert!(
            chrome_had.contains("even with Firefox's cookies"),
            "{chrome_had}"
        );
        assert_eq!(
            lookup_error("yt-dlp failed: Video unavailable", false, None),
            "yt-dlp failed: Video unavailable"
        );
    }

    /// #955: a certificate trusted neither by yt-dlp nor by the computer (asked again with its
    /// certificates) says what reads HTTPS on the way; an expired one stays yt-dlp's own words.
    #[test]
    fn an_untrusted_certificate_says_what_may_be_in_the_way() {
        let untrusted = "yt-dlp failed: [youtube] X6ek6j1gTQA: Unable to download API page: [SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed: unable to get local issuer certificate (_ssl.c:1085) (caused by CertificateVerifyError('[SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed: unable to get local issuer certificate (_ssl.c:1085)'))";
        let said = lookup_error(untrusted, false, None);
        assert!(said.contains("antivirus's web filter"), "{said}");
        let expired = "yt-dlp failed: [generic] Unable to download webpage: [SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed: certificate has expired (_ssl.c:1006)";
        assert_eq!(lookup_error(expired, false, None), expired);
    }

    /// #229: yt-dlp's refusals and its trouble with a browser's cookies, in MDM's words, saying
    /// which cookies it had.
    #[test]
    fn cookie_and_sign_in_errors_in_plain_words() {
        let bot = "yt-dlp failed: [youtube] A1WG3x-Ebpk: Sign in to confirm you're not a bot. Use --cookies-from-browser or --cookies for the authentication.";
        assert!(lookup_error(bot, false, None).contains("Cookies for video sites"));
        assert!(lookup_error(bot, true, None).contains("even with your browser's cookies"));
        let firefox = mdm_tools::proc::BrowserCookies::new("firefox", "").unwrap();
        let chrome = mdm_tools::proc::BrowserCookies::new("chrome", "").unwrap();
        assert_eq!(
            lookup_error(bot, false, Some(&firefox)),
            "The site wants you signed in, even with Firefox's cookies. Sign in to it in Firefox, then look the page up again."
        );
        // Chrome's app-bound cookies: only a warning, kept on the error (proc::with_cookie_trouble).
        let v20 = format!("{bot} (unknown cookie version: \"b'v20'\")");
        let said = lookup_error(&v20, false, Some(&chrome));
        if cfg!(windows) {
            assert!(
                said.starts_with("Chrome keeps its cookies locked"),
                "{said}"
            );
        } else {
            // No app-bound encryption elsewhere: yt-dlp's own words.
            assert!(
                said.starts_with("yt-dlp couldn't read Chrome's cookies: "),
                "{said}"
            );
        }
        // Linux: the key wasn't in the keyring.
        let v11 = format!("{bot} (cannot decrypt v11 cookies: no key found)");
        let said = lookup_error(&v11, false, Some(&chrome));
        if cfg!(windows) {
            assert!(
                said.starts_with("Chrome keeps its cookies locked"),
                "{said}"
            );
        } else {
            assert!(said.contains("system's keyring"), "{said}");
        }
        assert!(
            lookup_error(
                "yt-dlp failed: failed to load cookies (Could not copy Chrome cookie database. See  https://github.com/yt-dlp/yt-dlp/issues/7271  for more info)",
                false,
                Some(&chrome)
            )
            .starts_with("yt-dlp can't read Chrome's cookies while Chrome is open")
        );
        assert!(
            lookup_error(
                "yt-dlp failed: failed to load cookies (could not find firefox cookies database in 'C:\\p')",
                false,
                Some(&firefox)
            )
            .starts_with("yt-dlp found no cookies of Firefox")
        );
        let keyring = lookup_error(
            "yt-dlp failed: Sign in (failed to read from keyring)",
            false,
            Some(&chrome),
        );
        assert!(keyring.contains("system's keyring"), "{keyring}");
        // Anything else stays yt-dlp's own words.
        assert_eq!(
            lookup_error("yt-dlp failed: Video unavailable", false, Some(&firefox)),
            "yt-dlp failed: Video unavailable"
        );
    }

    fn sub(code: &str, automatic: bool) -> SubChoice {
        SubChoice {
            code: code.into(),
            name: code.into(),
            automatic,
        }
    }

    fn want(langs: &[&str], automatic: bool) -> Subs {
        Subs {
            langs: langs.iter().map(|l| l.to_string()).collect(),
            automatic,
            embed: false,
        }
    }

    /// The Subtitles list (#68): None, All the uploader's when they gave two or more, then each
    /// language, the automatic ones marked.
    #[test]
    fn subtitle_list_entries() {
        let subs = [sub("de", false), sub("fr", false), sub("en", true)];
        assert_eq!(
            sub_items(&subs, true, all_offered(&subs)),
            ["None", "All the uploader's", "de", "fr", "en, automatic"]
        );
        assert_eq!(
            sub_items(&subs[2..], true, false),
            ["None", "en, automatic"]
        );
        assert_eq!(sub_items(&[], true, false), ["None on this page"]);
        assert_eq!(sub_items(&[], false, false), ["None"]);
    }

    /// The last video's choice finds its place in the next video's list: the same language
    /// (the uploader's first), a variant of it, every uploader's again, or none.
    #[test]
    fn the_last_choice_is_offered_again() {
        let subs = [sub("de", false), sub("pt-BR", false), sub("en", true)];
        assert_eq!(pick_for(&subs, &Subs::default()), 0);
        assert_eq!(pick_for(&subs, &want(&[ALL_UPLOADERS], false)), 1);
        assert_eq!(pick_for(&subs, &want(&["de"], false)), 2);
        assert_eq!(pick_for(&subs, &want(&["pt"], false)), 3, "pt for pt-BR");
        assert_eq!(
            pick_for(&subs, &want(&["en"], false)),
            4,
            "the automatic one"
        );
        assert_eq!(pick_for(&subs, &want(&["ja"], false)), 0);
        // One uploader's language only: "all" stands for it.
        let one = [sub("fr", false), sub("en", true)];
        assert_eq!(pick_for(&one, &want(&[ALL_UPLOADERS], false)), 1);
    }

    /// Each entry stands for what yt-dlp is asked.
    #[test]
    fn entries_ask_for_their_subtitles() {
        let mut d = VideoDialog::blank(PathBuf::from("."));
        d.subs = vec![sub("de", false), sub("fr", false), sub("en-orig", true)];
        d.embed = true;
        let mut at = |i: usize| {
            d.sub_pick = i;
            d.chosen_subs()
        };
        assert!(at(0).langs.is_empty());
        assert_eq!(at(1).langs, [ALL_UPLOADERS]);
        assert_eq!(at(3).langs, ["fr"]);
        let auto = at(4);
        assert_eq!(auto.langs, ["en-orig"]);
        assert!(auto.automatic && auto.embed);
    }

    /// #345: a stream the browser's button sent (its manifest, which yt-dlp names after its
    /// address) is saved under the title of the page that played it; a video yt-dlp titled
    /// itself keeps yt-dlp's title.
    #[test]
    fn a_streams_file_is_named_after_its_page() {
        const STREAM: &str = r#"{"title": "master", "formats": [
            {"format_id": "hls-720", "ext": "mp4", "height": 720, "vcodec": "avc1", "acodec": "mp4a"}]}"#;
        let video = || mdm_tools::resolve::parse(STREAM.as_bytes()).unwrap();
        let src = "https://cdn.test/v/hls/master.m3u8";
        let context = mdm_ipc::Command {
            video_page: Some(src.into()),
            video_title: Some("A talk: about download managers? ".into()),
            ..Default::default()
        };
        let mut d = VideoDialog::for_page(PathBuf::from("."), src, context.clone());
        d.set_video(video());
        assert_eq!(d.name, "A talk_ about download managers_.mp4");
        // No page title came (an older extension, or a page yt-dlp read itself): yt-dlp's.
        let mut d = VideoDialog::for_page(PathBuf::from("."), src, Default::default());
        d.set_video(video());
        assert_eq!(d.name, "master.mp4");
        // The address edited: the browser's title is not for it.
        let mut d = VideoDialog::for_page(PathBuf::from("."), src, context.clone());
        d.page = "https://cdn.test/other/index.m3u8".into();
        d.set_video(video());
        assert_eq!(d.name, "master.mp4");
        // A page yt-dlp read itself: its title, not the browser's.
        const TITLED: &str = r#"{"title": "Its own title", "formats": [
            {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a"}]}"#;
        let page = "https://videos.test/watch?v=1";
        let mut d = VideoDialog::for_page(PathBuf::from("."), page, context);
        d.set_video(mdm_tools::resolve::parse(TITLED.as_bytes()).unwrap());
        assert_eq!(d.name, "Its own title.mp4");
    }

    /// The browser's quality menu adds its choice as this window would, untouched: the same
    /// file name, and the subtitles it preselects from the last video's choice.
    #[test]
    fn the_quality_menu_adds_what_the_window_would() {
        const TALK: &str = r#"{"title": "A talk: in Lisbon", "language": "en", "duration": 60, "formats": [
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "filesize": 29000000},
            {"format_id": "43", "ext": "webm", "height": 480, "vcodec": "vp8", "acodec": "vorbis"},
            {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a", "filesize": 61000000}],
            "subtitles": {"de": [{"name": "German"}], "fr": [{"name": "French"}]}}"#;
        let v = mdm_tools::resolve::parse(TALK.as_bytes()).unwrap();
        let page = "https://videos.test/talk";
        let with_title = mdm_ipc::Command {
            video_page: Some(page.into()),
            video_title: Some(" The page's title ".into()),
            ..Default::default()
        };
        let embed = |mut s: Subs| {
            s.embed = true;
            s
        };
        for merge in [false, true] {
            let choices = mdm_tools::resolve::choices(&v, merge);
            assert!(choices.len() >= 2);
            for context in [mdm_ipc::Command::default(), with_title.clone()] {
                for pref in [
                    Subs::default(),
                    want(&["de"], false),
                    embed(want(&["fr"], false)),
                    want(&["ja"], false),
                    embed(want(&[ALL_UPLOADERS], false)),
                ] {
                    let mut d = VideoDialog::for_page(PathBuf::from("."), page, context.clone())
                        .with_subs(pref.clone());
                    // As set_video leaves it, with or without ffmpeg (not this computer's):
                    // yt-dlp's title is the page's own, which no browser title replaces.
                    assert_eq!(page_title(&context, &v, page), None);
                    d.video = Some((v.clone(), choices.clone()));
                    d.subs = mdm_tools::resolve::sub_choices(&v, crate::i18n::code());
                    d.sub_pick = pick_for(&d.subs, &d.pref);
                    for (i, c) in choices.iter().enumerate() {
                        d.chosen = i;
                        d.name_from_choice();
                        assert_eq!(
                            subs_for_choice(c, &d.chosen_subs()),
                            default_subs(&v, c, &pref),
                            "{pref:?} {c:?}"
                        );
                        assert_eq!(d.name, file_name(&v.title, c));
                    }
                }
            }
        }
        let choices = mdm_tools::resolve::choices(&v, false);
        let mp4 = choices.iter().find(|c| c.ext == "mp4").unwrap();
        let webm = choices.iter().find(|c| c.ext == "webm").unwrap();
        let audio = choices
            .iter()
            .find(|c| mdm_tools::resolve::is_audio(c))
            .unwrap();
        assert_eq!(default_subs(&v, mp4, &want(&["de"], false)).langs, ["de"]);
        let fr = default_subs(&v, webm, &embed(want(&["fr"], false)));
        assert_eq!(fr.langs, ["fr"]);
        assert!(!fr.embed, "a WebM can't hold them: beside it");
        assert!(default_subs(&v, mp4, &embed(want(&["fr"], false))).embed);
        assert!(
            default_subs(&v, audio, &want(&["de"], false))
                .langs
                .is_empty(),
            "none with the sound alone"
        );
        assert!(
            default_subs(&v, mp4, &want(&["ja"], false))
                .langs
                .is_empty(),
            "not on this page: none"
        );
        assert_eq!(file_name(&v.title, mp4), "A talk_ in Lisbon.mp4");
        // Named after its address (`talk`): the page's title, trimmed (#345).
        let hashed = Video {
            title: "talk".into(),
            ..v.clone()
        };
        assert_eq!(
            page_title(&with_title, &hashed, page),
            Some("The page's title")
        );
        assert_eq!(
            page_title(&mdm_ipc::Command::default(), &hashed, page),
            None
        );
    }

    /// #1351: a player embedded in a frame of another site's page (VOE's on an episode's page),
    /// which yt-dlp has no reader for: its generic reader names the video by the frame's own
    /// title, and the tab's names it instead. A site's reader's title (YouTube's, in an
    /// article's frame) stays.
    #[test]
    fn an_embedded_player_yt_dlp_reads_generically_is_named_by_the_tabs_title() {
        let frame = "https://player.test/e/dzA1YmtiODgyWDhCQi9NMW85K1Nq";
        let answer = |key: &str| {
            format!(
                r#"{{"title": "Watch file.mp4 - VOE | Content Delivery Network (CDN) & Video Cloud",
                    "extractor_key": "{key}",
                    "formats": [{{"format_id": "0", "ext": "mp4", "url": "https://cdn.test/v.mp4"}}]}}"#
            )
        };
        let context = mdm_ipc::Command {
            video_title: Some("Renegade Immortal Episodio 167 Sub Español".into()),
            ..Default::default()
        };
        let generic = mdm_tools::resolve::parse(answer("Generic").as_bytes()).unwrap();
        assert!(generic.page_titled);
        let title = page_title(&context, &generic, frame).unwrap();
        assert_eq!(title, "Renegade Immortal Episodio 167 Sub Español");
        let mp4 = Choice {
            ext: "mp4".into(),
            ..Default::default()
        };
        assert_eq!(
            file_name(title, &mp4),
            "Renegade Immortal Episodio 167 Sub Español.mp4"
        );
        // A page's plain `<video>` in the frame: yt-dlp's HTML5 reader, the page's title too.
        let html5 = mdm_tools::resolve::parse(answer("HTML5MediaEmbed").as_bytes()).unwrap();
        assert_eq!(
            page_title(&context, &html5, frame),
            Some("Renegade Immortal Episodio 167 Sub Español")
        );
        // Nothing from the browser: yt-dlp's title stays.
        assert_eq!(
            page_title(&mdm_ipc::Command::default(), &generic, frame),
            None
        );
        // A site yt-dlp has a reader for: its title stays.
        let known = mdm_tools::resolve::parse(answer("Youtube").as_bytes()).unwrap();
        assert!(!known.page_titled);
        assert_eq!(page_title(&context, &known, frame), None);
    }

    #[test]
    fn a_browser_lookup_seeds_the_matching_choice_and_keeps_its_cache() {
        const TALK: &str = r#"{"title":"A talk","formats":[
            {"format_id":"140","ext":"m4a","vcodec":"none","acodec":"mp4a"},
            {"format_id":"18","ext":"mp4","height":360,"vcodec":"avc1","acodec":"mp4a"},
            {"format_id":"22","ext":"mp4","height":720,"vcodec":"avc1","acodec":"mp4a"}],
            "subtitles":{"pt-PT":[{"name":"Portuguese"}]}}"#;
        let video = mdm_tools::resolve::parse(TALK.as_bytes()).unwrap();
        let page = url::Url::parse("https://video.example/talk").unwrap();
        let context = mdm_ipc::Command {
            referer: Some("https://browser.test/".into()),
            ..Default::default()
        };
        let choices = mdm_tools::resolve::choices(&video, false);
        for choice in [
            choices.iter().find(|c| c.height == Some(360)).unwrap(),
            choices
                .iter()
                .find(|c| mdm_tools::resolve::is_audio(c))
                .unwrap(),
        ] {
            let folder = std::env::temp_dir().join("mdm-browser-video");
            let slot = mdm_tools::video::InfoSlot::new(std::time::Instant::now());
            let add = VideoAdd {
                page: page.clone(),
                selector: choice.selector.clone(),
                dest: folder.join("custom.mp4"),
                category: if mdm_tools::resolve::is_audio(choice) {
                    Category::Music
                } else {
                    Category::Video
                },
                size: choice.size,
                start_now: false,
                context: context.clone(),
                subs: Subs::default(),
                remember: None,
                preloaded: Some(mdm_tools::video::Preloaded {
                    slot,
                    selector: choice.selector.clone(),
                    label: choice.label.clone(),
                    merge: false,
                }),
                named: true,
                duration: None,
                part: None,
                container: Default::default(),
            };
            let (video_dir, music_dir) = dirs();
            let saved = Subs {
                langs: vec!["pt".into()],
                automatic: false,
                embed: true,
            };
            let d = VideoDialog::blank(video_dir)
                .with_subs(saved.clone())
                .with_music_folder(Some(music_dir))
                .with_lookup(add, video.clone())
                .unwrap();
            assert_eq!(
                d.video.as_ref().unwrap().1[d.chosen].selector,
                choice.selector
            );
            if choice.height == Some(360) {
                assert!(d.chosen > 0);
            }
            assert_eq!(d.page, page.as_str());
            assert_eq!(d.context().referer, context.referer);
            assert_eq!(d.folder, folder.display().to_string());
            assert_eq!(d.pref, saved);
            assert!(d.embed);
            assert_eq!(d.chosen_subs().langs, vec!["pt-PT"]);
            assert!(!d.auto_look);
            assert!(d.lookup.is_none());
            assert!(d.start_now.is_none());
            assert_eq!(d.name, file_name(&video.title, choice));
            let mut d = d;
            d.name = "edited-name".into();
            d.folder = std::env::temp_dir()
                .join("edited-folder")
                .display()
                .to_string();
            d.tools = Some((None, None, None, None));
            d.refresh_video();
            assert_eq!(
                d.video.as_ref().unwrap().1[d.chosen].selector,
                choice.selector
            );
            assert_eq!(d.name, "edited-name");
            assert_eq!(
                d.folder,
                std::env::temp_dir()
                    .join("edited-folder")
                    .display()
                    .to_string()
            );
            assert_eq!(d.pref, saved);
            assert!(d.embed);
            assert_eq!(d.chosen_subs().langs, vec!["pt-PT"]);
            let VideoOut::One(out) = d.added().unwrap() else {
                panic!("one video")
            };
            assert_eq!(out.dest.file_name().unwrap(), "edited-name");
            assert_eq!(
                out.dest.parent().unwrap(),
                std::env::temp_dir().join("edited-folder")
            );
            assert!(out.preloaded.is_some());
            if mdm_tools::resolve::is_audio(choice) {
                assert!(out.subs.langs.is_empty());
                assert!(!out.subs.embed);
            } else {
                assert_eq!(out.subs.langs, vec!["pt-PT"]);
                assert!(out.subs.embed);
            }
            if mdm_tools::resolve::is_audio(choice) {
                assert!(subs_for_choice(choice, &d.chosen_subs()).langs.is_empty());
                let video_pick = d
                    .video
                    .as_ref()
                    .unwrap()
                    .1
                    .iter()
                    .position(|c| c.height == Some(360))
                    .unwrap();
                d.chosen = video_pick;
                d.name_from_choice();
                let VideoOut::One(switched) = d.added().unwrap() else {
                    panic!("one video")
                };
                assert_eq!(switched.subs.langs, vec!["pt-PT"]);
                assert!(switched.subs.embed);
            }
        }
    }

    #[test]
    fn helper_refresh_disables_add_when_the_selected_selector_disappears() {
        const WITH_720: &str = r#"{"title":"A talk","formats":[
            {"format_id":"18","ext":"mp4","height":360,"vcodec":"avc1","acodec":"mp4a"},
            {"format_id":"22","ext":"mp4","height":720,"vcodec":"avc1","acodec":"mp4a"}]}"#;
        const WITHOUT_720: &str = r#"{"title":"A talk","formats":[
            {"format_id":"18","ext":"mp4","height":360,"vcodec":"avc1","acodec":"mp4a"}]}"#;
        let video = mdm_tools::resolve::parse(WITH_720.as_bytes()).unwrap();
        let refreshed = mdm_tools::resolve::parse(WITHOUT_720.as_bytes()).unwrap();
        let mut d = VideoDialog::blank(PathBuf::from("."));
        d.tools = Some((None, None, None, None));
        d.set_video_with_merge(video, false);
        let selected = d
            .video
            .as_ref()
            .unwrap()
            .1
            .iter()
            .position(|c| c.height == Some(720))
            .unwrap();
        d.chosen = selected;
        d.quality_explicit = true;
        d.name = "edited-name".into();
        d.folder = "edited-folder".into();
        let old_choices = d.video.as_ref().unwrap().1.clone();
        d.video = Some((refreshed, old_choices));
        d.refresh_video();
        assert_eq!(d.chosen, d.video.as_ref().unwrap().1.len());
        assert!(d.rows.selected.is_none());
        assert!(
            d.video
                .as_ref()
                .unwrap()
                .1
                .iter()
                .any(|c| c.height == Some(360))
        );
        assert_eq!(d.name, "edited-name");
        assert_eq!(d.folder, "edited-folder");
        assert!(d.added().is_none());
    }

    #[test]
    fn helper_refresh_promotes_the_automatic_default_and_renames_it() {
        const SPLIT: &str = r#"{"title":"A talk","formats":[
            {"format_id":"18","ext":"mp4","height":360,"vcodec":"avc1","acodec":"mp4a"},
            {"format_id":"v720","ext":"mp4","height":720,"vcodec":"avc1","acodec":"none"},
            {"format_id":"a","ext":"m4a","vcodec":"none","acodec":"mp4a"}]}"#;
        let video = mdm_tools::resolve::parse(SPLIT.as_bytes()).unwrap();
        let mut d = VideoDialog::blank(PathBuf::from("."));
        d.tools = Some((None, None, None, None));
        d.set_video_with_merge(video, false);
        let old = d.video.as_ref().unwrap().1[d.chosen].selector.clone();
        assert!(!d.quality_explicit);
        d.tools = Some((
            None,
            None,
            Some(mdm_tools::Installed {
                version: "test".into(),
                exe: PathBuf::from("ffmpeg"),
            }),
            None,
        ));
        d.refresh_video();
        let (video, choices) = d.video.as_ref().unwrap();
        assert_ne!(choices[d.chosen].selector, old);
        assert_eq!(choices[d.chosen].height, Some(720));
        assert_eq!(d.name, file_name(&video.title, &choices[d.chosen]));
    }

    /// #3108: a YouTube Look up that fails because yt-dlp had no JavaScript runtime (so no
    /// format was left to choose) says so on its status line and offers Node.js, as a look-up
    /// that found only some qualities does; the same failure without that cause doesn't.
    #[test]
    fn a_look_up_failed_for_want_of_a_runtime_offers_one() {
        let ytdlp = Some(mdm_tools::Installed {
            version: "2026.12.01".into(),
            exe: PathBuf::from("yt-dlp"),
        });
        let dir = Some(PathBuf::from("tools"));
        let mut d = VideoDialog::blank(PathBuf::from("."));
        d.tools = Some((dir.clone(), ytdlp.clone(), None, None));
        d.show_sample_failure(true);
        let error = d.error.clone().unwrap_or_default();
        assert!(
            error.contains("Requested format is not available"),
            "yt-dlp's words stay: {error}"
        );
        assert!(
            d.runtime_note(),
            "the runtime note shows with the error: {error}"
        );
        let offered = d.offer(&dir, &ytdlp, &None).map(|(tool, ..)| tool);
        if mdm_tools::jsruntime::available() {
            assert!(
                offered == Some(Tool::JsRuntime),
                "Install Node.js is offered"
            );
        }
        // The same words without yt-dlp's warning: a runtime was there, nothing to offer for it.
        d.show_sample_failure(false);
        assert!(!d.runtime_note());
        assert!(d.offer(&dir, &ytdlp, &None).map(|(tool, ..)| tool) != Some(Tool::JsRuntime));
        // A new look-up forgets it.
        d.show_sample_failure(true);
        d.set_video_with_merge(
            mdm_tools::resolve::parse(
                br#"{"title":"A talk","formats":[{"format_id":"18","ext":"mp4","height":360,"vcodec":"avc1","acodec":"mp4a"}]}"#,
            )
            .unwrap(),
            false,
        );
        assert!(!d.runtime_note());
    }

    /// #2973, #2731: a look-up that fails with words meaning yt-dlp is out of date while MDM ran
    /// the system's copy says so and offers MDM's own copy; MDM's own copy, a missing runtime, or
    /// a refusal a newer version can't help (private video) doesn't.
    #[test]
    fn a_look_up_failed_on_an_outdated_system_ytdlp_offers_mdms_own_copy() {
        let system = Some(mdm_tools::Installed {
            version: "system".into(),
            exe: PathBuf::from("yt-dlp"),
        });
        let own = Some(mdm_tools::Installed {
            version: "2026.12.12".into(),
            exe: PathBuf::from("tools/yt-dlp/2026.12.12/yt-dlp"),
        });
        let dir = Some(PathBuf::from("tools"));
        let mut d = VideoDialog::blank(PathBuf::from("."));
        d.show_sample_outdated_failure();
        assert!(
            d.tools
                .as_ref()
                .and_then(|t| t.1.as_ref())
                .is_some_and(mdm_tools::Installed::is_system),
            "show_sample_outdated_failure sets a sample system yt-dlp"
        );
        let error = d.error.clone().unwrap_or_default();
        assert!(
            error.contains("The page needs to be reloaded"),
            "yt-dlp's words stay: {error}"
        );
        assert!(
            d.outdated_note(&system),
            "the outdated-system-ytdlp note shows with the error: {error}"
        );
        assert!(!d.runtime_note());
        let offered = d.offer(&dir, &system, &None);
        if mdm_tools::ytdlp_asset().is_some() {
            assert_eq!(
                offered.map(|(tool, label, _)| (tool, label)),
                Some((Tool::YtDlp, "Use MDM's own copy")),
                "Use MDM's own copy is offered for an outdated system yt-dlp"
            );
        }
        // MDM's own copy (kept up to date by MDM): never shows the system-copy note.
        assert!(!d.outdated_note(&own));
        assert!(d.offer(&dir, &own, &None).map(|(tool, ..)| tool) != Some(Tool::YtDlp));
        // A missing JavaScript runtime takes precedence over the system-copy note.
        d.show_sample_failure(true);
        assert!(d.runtime_note());
        assert!(!d.outdated_note(&system));
        // A refusal a newer yt-dlp can't help (private video): neither note shows.
        d.look_up_failed("yt-dlp failed: [youtube] aqz-KE-bpKQ: Private video.");
        assert!(!d.outdated_note(&system));
        assert!(!d.runtime_note());
        // A new look-up result clears it.
        d.show_sample_outdated_failure();
        assert!(d.outdated_note(&system));
        d.set_video_with_merge(
            mdm_tools::resolve::parse(
                br#"{"title":"A talk","formats":[{"format_id":"18","ext":"mp4","height":360,"vcodec":"avc1","acodec":"mp4a"}]}"#,
            )
            .unwrap(),
            false,
        );
        assert!(!d.outdated_note(&system));
    }

    #[test]
    fn helper_refresh_keeps_an_explicit_quality_and_edited_name() {
        const SPLIT: &str = r#"{"title":"A talk","formats":[
            {"format_id":"18","ext":"mp4","height":360,"vcodec":"avc1","acodec":"mp4a"},
            {"format_id":"v720","ext":"mp4","height":720,"vcodec":"avc1","acodec":"none"},
            {"format_id":"a","ext":"m4a","vcodec":"none","acodec":"mp4a"}]}"#;
        let video = mdm_tools::resolve::parse(SPLIT.as_bytes()).unwrap();
        let mut d = VideoDialog::blank(PathBuf::from("."));
        d.tools = Some((None, None, None, None));
        d.set_video_with_merge(video, false);
        let selected = d
            .video
            .as_ref()
            .unwrap()
            .1
            .iter()
            .position(|c| c.height == Some(360))
            .unwrap();
        assert_eq!(d.chosen, selected, "the default is 360p before ffmpeg");
        d.pick("360p");
        assert!(
            d.quality_explicit,
            "selecting the default row is explicit too"
        );
        d.name = "mine.mp4".into();
        d.tools = Some((
            None,
            None,
            Some(mdm_tools::Installed {
                version: "test".into(),
                exe: PathBuf::from("ffmpeg"),
            }),
            None,
        ));
        d.refresh_video();
        let choices = &d.video.as_ref().unwrap().1;
        assert_eq!(choices[d.chosen].height, Some(360));
        assert_eq!(d.name, "mine.mp4");
    }

    #[test]
    fn helper_refresh_prefers_exact_selector_over_earlier_compatible_row() {
        let old = Choice {
            selector: "18/old-fallback".into(),
            label: String::from("360p MP4 · H.264"),
            ext: "mp4".into(),
            height: Some(360),
            codec: Some("H.264".into()),
            ..Default::default()
        };
        let compatible = Choice {
            selector: "18/compatible-fallback".into(),
            label: format!("{} · 360p MP4 · H.264", mdm_tools::resolve::COMPATIBLE),
            ..old.clone()
        };
        let refreshed = vec![compatible, old.clone()];
        assert_eq!(refreshed_choice_index(&old, &refreshed), Some(1));
    }

    #[test]
    fn helper_refresh_keeps_the_automatic_filename_for_an_explicit_audio_choice() {
        const SPLIT: &str = r#"{"title":"A talk","duration":100,"formats":[
            {"format_id":"18","ext":"mp4","height":360,"vcodec":"avc1","acodec":"mp4a"},
            {"format_id":"v720","ext":"mp4","height":720,"vcodec":"avc1","acodec":"none"},
            {"format_id":"a","ext":"m4a","vcodec":"none","acodec":"mp4a"}]}"#;
        let video = mdm_tools::resolve::parse(SPLIT.as_bytes()).unwrap();
        let mut d = VideoDialog::blank(PathBuf::from("."));
        d.tools = Some((None, None, None, None));
        d.set_video_with_merge(video, false);
        let audio = d
            .video
            .as_ref()
            .unwrap()
            .1
            .iter()
            .position(mdm_tools::resolve::is_audio)
            .unwrap();
        d.chosen = audio;
        d.quality_explicit = true;
        d.name_from_choice();
        let selected_name = d.name.clone();
        d.tools = Some((
            None,
            None,
            Some(mdm_tools::Installed {
                version: "test".into(),
                exe: PathBuf::from("ffmpeg"),
            }),
            None,
        ));
        d.refresh_video();
        let (video, choices) = d.video.as_ref().unwrap();
        assert!(mdm_tools::resolve::is_audio(&choices[d.chosen]));
        assert_eq!(d.name, selected_name);
        assert_eq!(d.name, file_name(&video.title, &choices[d.chosen]));
        let best_video = choices
            .iter()
            .find(|choice| choice.height == Some(720))
            .unwrap();
        assert_ne!(d.name, file_name(&video.title, best_video));
    }

    #[test]
    fn helper_refresh_reapplies_part_times_to_its_automatic_filename() {
        const SPLIT: &str = r#"{"title":"A talk","duration":100,"formats":[
            {"format_id":"18","ext":"mp4","height":360,"vcodec":"avc1","acodec":"mp4a"},
            {"format_id":"v720","ext":"mp4","height":720,"vcodec":"avc1","acodec":"none"},
            {"format_id":"a","ext":"m4a","vcodec":"none","acodec":"mp4a"}]}"#;
        let video = mdm_tools::resolve::parse(SPLIT.as_bytes()).unwrap();
        let mut d = VideoDialog::blank(PathBuf::from("."));
        d.tools = Some((None, None, None, None));
        d.set_video_with_merge(video, false);
        d.quality_explicit = true;
        d.part_on = true;
        d.part_from = "0:15".into();
        d.part_to = "0:45".into();
        d.name_from_choice();
        assert!(d.name.contains("15s-45s"));
        d.tools = Some((
            None,
            None,
            Some(mdm_tools::Installed {
                version: "test".into(),
                exe: PathBuf::from("ffmpeg"),
            }),
            None,
        ));
        d.refresh_video();
        let (video, choices) = d.video.as_ref().unwrap();
        let expected = mdm_tools::part::named(
            &file_name(&video.title, &choices[d.chosen]),
            &d.part().unwrap().unwrap(),
        );
        assert_eq!(d.name, expected);
    }

    #[test]
    fn browser_lookup_rejects_a_selector_absent_from_its_metadata() {
        const TALK: &str = r#"{"title":"A talk","formats":[{"format_id":"18","ext":"mp4","height":360,"vcodec":"avc1","acodec":"mp4a"}]}"#;
        let video = mdm_tools::resolve::parse(TALK.as_bytes()).unwrap();
        let add = VideoAdd {
            page: url::Url::parse("https://video.example/talk").unwrap(),
            selector: "missing".into(),
            dest: PathBuf::from("/tmp/talk.mp4"),
            category: Category::Video,
            size: None,
            start_now: false,
            context: Default::default(),
            subs: Subs::default(),
            remember: None,
            preloaded: Some(mdm_tools::video::Preloaded {
                slot: mdm_tools::video::InfoSlot::new(std::time::Instant::now()),
                selector: "missing".into(),
                label: String::new(),
                merge: false,
            }),
            named: false,
            duration: None,
            part: None,
            container: Default::default(),
        };
        assert!(
            VideoDialog::blank(PathBuf::from("."))
                .with_lookup(add, video)
                .is_none()
        );
    }

    /// #622: a Dropbox page is titled with the file's name, extension and all; the video named
    /// by it got the choice's extension once more (`Episode 31.mp4.mp4`).
    #[test]
    fn a_page_titled_with_the_file_name_names_it_once() {
        let page = "https://www.dropbox.com/s/abc/Episode%2031.mp4?dl=0";
        let v = Video {
            title: "Episode 31".into(),
            duration: None,
            formats: Vec::new(),
            subtitles: Vec::new(),
            automatic: Vec::new(),
            language: None,
            direct: false,
            needs_js_runtime: false,
            page_titled: false,
            picked: Vec::new(),
            thumbnail: false,
        };
        let mp4 = Choice {
            ext: "mp4".into(),
            ..Default::default()
        };
        for (title, want) in [
            ("Episode 31.mp4", "Episode 31"),
            (" Episode 31.MKV ", "Episode 31"),
            ("Episode 31.m4a", "Episode 31"),
            // Not a media file's extension: a title as it is.
            ("Episode 31. The end", "Episode 31. The end"),
            ("Report v2.0", "Report v2.0"),
            (".mp4", ".mp4"),
        ] {
            let context = mdm_ipc::Command {
                video_title: Some(title.into()),
                ..Default::default()
            };
            let got = page_title(&context, &v, page).unwrap();
            assert_eq!(got, want, "{title}");
            if want == "Episode 31" {
                assert_eq!(file_name(got, &mp4), "Episode 31.mp4");
            }
        }
    }

    /// A film whose video plays in another site's player, in a frame (Vimeo's on a film site),
    /// as a browser saw it (`tests/data/embedded-player-title.json`): yt-dlp knows the stream
    /// the button sends only by its address (`playlist`), and the title the extension sends
    /// with it (the tab's, without the site's name: tools/extension/test.mjs) names the video
    /// in the window and its file. It was the player frame's own, "Before The - Short Film from
    /// Justin Barry on Vimeo".
    #[test]
    fn a_stream_from_an_embedded_player_is_named_by_the_pages_title() {
        let film: serde_json::Value =
            serde_json::from_str(include_str!("../tests/data/embedded-player-title.json")).unwrap();
        let text = |k: &str| film[k].as_str().unwrap().to_owned();
        let v = mdm_tools::resolve::parse(film["ytdlp"].to_string().as_bytes()).unwrap();
        assert_eq!(v.title, "playlist");
        let context = mdm_ipc::Command {
            video_title: Some(text("sent")),
            ..Default::default()
        };
        let title = page_title(&context, &v, &text("stream")).unwrap();
        assert_eq!(title, text("sent"));
        let best = &mdm_tools::resolve::choices(&v, true)[0];
        assert_eq!(best.height, Some(2160));
        assert_eq!(file_name(title, best), text("file"));
    }

    /// #661: a page's address from the clipboard comes a frame or more after the window opens:
    /// it fills an empty box only, and only with a web address.
    #[test]
    fn the_clipboard_fills_only_an_empty_page_box() {
        let (video, _) = dirs();
        let mut d = VideoDialog::blank(video.clone());
        d.fill_from_clipboard(
            " https://video.example/talk 
",
        );
        assert_eq!(d.page, "https://video.example/talk");
        d.fill_from_clipboard("https://video.example/other");
        assert_eq!(
            d.page, "https://video.example/talk",
            "not over what is there"
        );
        let mut d = VideoDialog::blank(video);
        d.fill_from_clipboard("ftp://files.example/a.mp4");
        assert_eq!(d.page, "");
    }

    /// The Video and Music categories' folders (not made: only their names are compared).
    fn dirs() -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join("mdm-611");
        (base.join("Video"), base.join("Music"))
    }

    /// Download video as the app opens it (Save to: Video's folder, Music's offered), a video
    /// with a sound-only choice and video ones looked up, without yt-dlp or ffmpeg.
    fn looked_up(music: bool) -> VideoDialog {
        looked_up_as(music, |d| d)
    }

    /// [`looked_up`], with `opened` applied as the window is opened (before the look-up).
    fn looked_up_as(music: bool, opened: impl FnOnce(VideoDialog) -> VideoDialog) -> VideoDialog {
        const SAMPLE: &str = r#"{"title": "A talk", "duration": 60, "formats": [
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "filesize": 2900},
            {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a", "filesize": 6100}]}"#;
        let (video, music_dir) = dirs();
        let mut d = opened(
            VideoDialog::for_page(video, "https://video.example/talk", Default::default())
                .with_music_folder(music.then_some(music_dir)),
        );
        // No helpers looked for on this computer: no merged qualities.
        d.tools = Some((None, None, None, None));
        d.looked_up = d.page.clone();
        d.set_video(mdm_tools::resolve::parse(SAMPLE.as_bytes()).unwrap());
        d
    }

    /// Run the dialog body in an in-memory egui frame; no native window or app queue is involved.
    fn body_frame(
        ctx: &egui::Context,
        d: &mut VideoDialog,
        rt: &tokio::runtime::Handle,
        input: egui::RawInput,
    ) -> Outcome<()> {
        let mut outcome = Outcome::Open;
        let mut out = ctx.run_ui(input, |ui| {
            outcome = d.body(ui, Pos2::ZERO, rt);
        });
        out.textures_delta.clear();
        outcome
    }

    /// The window's size in these frames: the whole dialog, its bottom row of buttons included.
    fn frame_input(events: Vec<egui::Event>) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(600.0, BUTTONS_Y + 120.0),
            )),
            events,
            ..Default::default()
        }
    }

    /// A context drawing as the app does (its fonts), and the dialog's first frame drawn.
    fn first_frame(d: &mut VideoDialog, rt: &tokio::runtime::Handle) -> egui::Context {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        winui::install_fonts(&mut fonts, None);
        ctx.set_fonts(fonts);
        body_frame(&ctx, d, rt, frame_input(Vec::new()));
        ctx
    }

    /// Press and release the bottom row's button `i` (0 Download Now, 1 Later, 2 Cancel) at its
    /// middle, where the body lays it out: what the release frame returns.
    fn click_bottom_button(
        ctx: &egui::Context,
        d: &mut VideoDialog,
        rt: &tokio::runtime::Handle,
        i: usize,
    ) -> Outcome<()> {
        let (x, w) = bottom_buttons(&ctx.layer_painter(egui::LayerId::background()), ctx)[i];
        let at = pos2(x + w / 2.0, d.buttons_y() + 10.5);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let press = vec![egui::Event::PointerMoved(at), button(true)];
        assert!(matches!(
            body_frame(ctx, d, rt, frame_input(press)),
            Outcome::Open
        ));
        body_frame(ctx, d, rt, frame_input(vec![button(false)]))
    }

    /// #2848: the size the user left the window at is kept for its next opening (as Link
    /// grabber's and the Scheduler's are): its width, and the height it gained over its least,
    /// never under its least width.
    #[test]
    fn the_windows_size_is_kept_for_its_next_opening() {
        let d = VideoDialog::new(PathBuf::from("videos"));
        assert_eq!(d.size(), [LEAST_W as u32, 0]);
        let d = VideoDialog::new(PathBuf::from("videos")).with_size(Some([760, 200]));
        assert_eq!(d.size(), [760, 200]);
        assert_eq!(d.size, [760.0, 200.0]);
        let d = VideoDialog::new(PathBuf::from("videos")).with_size(Some([300, 40]));
        assert_eq!(d.size(), [LEAST_W as u32, 40]);
    }

    /// #2848: the window made wider and taller, its rows follow: Cancel is at the new right
    /// edge, lower by what the list grew, and closes the window there.
    #[test]
    fn a_resized_window_moves_its_rows_with_it() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let mut d = looked_up(false);
        let ctx = first_frame(&mut d, rt.handle());
        let (x_least, _) = bottom_buttons(&ctx.layer_painter(egui::LayerId::background()), &ctx)[2];
        ctx.data_mut(|data| data.insert_temp(width_key(), 760.0_f32));
        d.grown = 200.0;
        let (x, w) = bottom_buttons(&ctx.layer_painter(egui::LayerId::background()), &ctx)[2];
        assert_eq!(x, x_least + 260.0, "Cancel follows the right edge");
        let at = pos2(x + w / 2.0, d.buttons_y() + d.grown + 10.5);
        let input = |events| egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(800.0, BUTTONS_Y + 340.0),
            )),
            events,
            ..Default::default()
        };
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        body_frame(&ctx, &mut d, rt.handle(), input(Vec::new()));
        let press = vec![egui::Event::PointerMoved(at), button(true)];
        assert!(matches!(
            body_frame(&ctx, &mut d, rt.handle(), input(press)),
            Outcome::Open
        ));
        assert!(matches!(
            body_frame(&ctx, &mut d, rt.handle(), input(vec![button(false)])),
            Outcome::Closed
        ));
    }

    /// #2848: an error longer than the empty list's box is read whole: the wheel over it scrolls
    /// it, which a box that only cut it off could not.
    #[test]
    fn a_long_error_scrolls_in_the_list() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let (video, _) = dirs();
        let mut d = VideoDialog::blank(video);
        d.tools = Some((None, None, None, None));
        let detail = "no such page on the server ".repeat(40);
        d.error = Some(format!("The page could not be looked up: {detail}"));
        let ctx = first_frame(&mut d, rt.handle());
        let scroll = egui::Id::unique("video-error-scroll");
        let top = |ctx: &egui::Context| ctx.data(|data| data.get_temp::<f32>(scroll));
        assert_eq!(top(&ctx), Some(0.0), "the error is in its scrolling box");
        let list = r(Pos2::ZERO, 11.0, 94.0, LEAST_W - 22.0, 150.0);
        let over = winui::rect(list).center();
        body_frame(
            &ctx,
            &mut d,
            rt.handle(),
            frame_input(vec![egui::Event::PointerMoved(over)]),
        );
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, -20.0),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        };
        body_frame(&ctx, &mut d, rt.handle(), frame_input(vec![wheel]));
        assert!(
            top(&ctx).is_some_and(|t| t > 0.0),
            "the wheel scrolled it: {:?}",
            top(&ctx)
        );
    }

    /// The scrolling error's words start where the list drew them before (#317): after the
    /// mark, the first baseline 18 px under the list's top, and stay inside the list.
    #[test]
    fn the_error_box_lies_inside_the_list() {
        let list = egui::Rect::from_min_size(pos2(11.0, 94.0), egui::vec2(478.0, 150.0));
        let area = error_area(list, 40.0);
        assert!(list.contains_rect(area));
        assert_eq!(area.left() + 6.0, 40.0);
        assert_eq!(area.top() + 16.0, list.top() + 18.0);
        assert_eq!(area.right() - 6.0, list.right() - 8.0);
    }

    /// Cancel and Escape close a real looked-up dialog through its body action path.
    #[test]
    fn browser_dialog_cancel_and_escape_close_the_video_dialog_body() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let mut d = looked_up(false);
        let ctx = first_frame(&mut d, rt.handle());
        let escape = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        };
        assert!(matches!(
            body_frame(&ctx, &mut d, rt.handle(), frame_input(vec![escape])),
            Outcome::Closed
        ));
        let mut d = looked_up(false);
        let ctx = first_frame(&mut d, rt.handle());
        assert!(matches!(
            click_bottom_button(&ctx, &mut d, rt.handle(), 2),
            Outcome::Closed
        ));
        assert_eq!(d.start_now, None, "Cancel adds nothing");
    }

    /// Later follows the button path and preserves the chosen quality and edited destination.
    #[test]
    fn browser_dialog_later_keeps_quality_name_and_folder_and_sets_start_now_false() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let mut d = looked_up(false);
        let (_, video) = rows(&d);
        choose(&mut d, video);
        d.name = "edited title".into();
        let folder = std::env::temp_dir()
            .join("video-dialog-later")
            .display()
            .to_string();
        d.folder = folder.clone();
        let selector = d.video.as_ref().unwrap().1[d.chosen].selector.clone();
        let ctx = first_frame(&mut d, rt.handle());
        assert!(matches!(
            click_bottom_button(&ctx, &mut d, rt.handle(), 1),
            Outcome::Done(())
        ));
        assert_eq!(d.video.as_ref().unwrap().1[d.chosen].selector, selector);
        assert_eq!(d.name, "edited title");
        assert_eq!(d.folder, folder);
        assert_eq!(d.start_now, Some(false));
    }

    /// The choices' rows: (a sound-only one, a video one).
    fn rows(d: &VideoDialog) -> (usize, usize) {
        let choices = &d.video.as_ref().unwrap().1;
        let sound = choices.iter().position(mdm_tools::resolve::is_audio);
        let video = choices
            .iter()
            .position(|c| !mdm_tools::resolve::is_audio(c));
        (sound.unwrap(), video.unwrap())
    }

    /// A row clicked in the choices list, as the list does it.
    fn choose(d: &mut VideoDialog, row: usize) {
        d.chosen = row;
        d.name_from_choice();
    }

    /// What Download Now adds for a single video: (its folder, its category).
    fn one(d: &VideoDialog) -> (PathBuf, Category) {
        match d.added() {
            Some(VideoOut::One(add)) => (add.dest.parent().unwrap().to_owned(), add.category),
            _ => panic!("a video is added"),
        }
    }

    /// #1662: Part ticked, its times typed: the download is that part (its share of the size,
    /// no subtitles), File name says it and follows the times while it is MDM's, and goes back
    /// with Part; a name typed stays. Times that can't be hold Download Now.
    #[test]
    fn a_part_is_added_with_its_name_and_size() {
        let mut d = looked_up(false);
        let (_, video) = rows(&d);
        choose(&mut d, video);
        assert_eq!((d.part_from.as_str(), d.part_to.as_str()), ("0:00", "1:00"));
        assert_eq!(d.part(), Ok(None));
        d.show_part("0:15", "0:45", true);
        assert_eq!(d.name, "A talk (15s-45s).mp4");
        let Some(VideoOut::One(add)) = d.added() else {
            panic!("a video is added")
        };
        assert_eq!(
            add.part,
            Some(mdm_tools::part::Part {
                from: 15,
                to: 45,
                exact: true
            })
        );
        assert_eq!(add.size, Some(3050), "half of 6100");
        assert!(!add.named, "MDM's name, with the part's words");
        assert!(add.subs.langs.is_empty());
        assert!(add.dest.ends_with("A talk (15s-45s).mp4"));
        // The times change: the name follows.
        d.part_to = "0:50".into();
        d.name_for_part();
        assert_eq!(d.name, "A talk (15s-50s).mp4");
        // Times that can't be: nothing added, the name waits.
        d.part_to = "0:10".into();
        d.name_for_part();
        assert_eq!(d.part(), Err(mdm_tools::part::Problem::Backwards));
        assert!(d.added().is_none());
        assert_eq!(d.name, "A talk (15s-50s).mp4");
        d.part_to = "1:01".into();
        assert_eq!(d.part(), Err(mdm_tools::part::Problem::PastEnd(60)));
        d.part_from = "0:00".into();
        d.part_to = "1:00".into();
        assert_eq!(d.part(), Err(mdm_tools::part::Problem::Whole));
        // Untick: the whole video's name again.
        d.part_on = false;
        d.name_for_part();
        assert_eq!(d.name, "A talk.mp4");
        // A name typed is kept as typed.
        d.part_on = true;
        d.name = "Mine.mp4".into();
        d.part_from = "0:20".into();
        d.name_for_part();
        assert_eq!(d.name, "Mine.mp4");
    }

    /// #2201: the download chosen after Look up starts from that look-up (its first run doesn't
    /// read the page again), for the choice made; not once the address is edited, nor for a part.
    #[test]
    fn the_download_starts_from_the_windows_look_up() {
        let mut d = looked_up(false);
        let slot = InfoSlot::new(std::time::Instant::now());
        d.info = Some(slot.clone());
        let (_, video) = rows(&d);
        choose(&mut d, video);
        let chosen = d.video.as_ref().unwrap().1[d.chosen].clone();
        let Some(VideoOut::One(add)) = d.added() else {
            panic!("a video is added")
        };
        let pre = add.preloaded.expect("the look-up goes with the download");
        assert_eq!(pre.selector, chosen.selector);
        assert_eq!(pre.label, chosen.label);
        assert!(
            pre.slot.pending(),
            "the window's own look-up, still pending here"
        );
        drop(slot);
        // A part reads the page itself.
        d.show_part("0:15", "0:45", true);
        let Some(VideoOut::One(add)) = d.added() else {
            panic!("a part is added")
        };
        assert!(add.preloaded.is_none());
        d.part_on = false;
        // An address edited since the look-up: its own look-up when it starts.
        d.page = "https://video.example/other".into();
        if let Some(VideoOut::One(add)) = d.added() {
            assert!(add.preloaded.is_none());
        }
    }

    /// #1662: the browser's "Download a part from here...": Part ticked, From where the player
    /// was, To the end.
    #[test]
    fn the_browsers_part_starts_where_the_player_was() {
        let cmd = mdm_ipc::Command {
            video_part_from: Some(20),
            ..Default::default()
        };
        let (video, _) = dirs();
        let mut d = VideoDialog::for_page(video, "https://video.example/talk", cmd);
        d.tools = Some((None, None, None, None));
        d.looked_up = d.page.clone();
        d.set_video(
            mdm_tools::resolve::parse(
                br#"{"title": "A talk", "duration": 60, "formats": [
                {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a", "filesize": 6100}]}"#,
            )
            .unwrap(),
        );
        assert!(d.part_on);
        assert_eq!((d.part_from.as_str(), d.part_to.as_str()), ("0:20", "1:00"));
        assert_eq!(d.name, "A talk (20s-1m00s).mp4");
    }

    /// #1076: the video a page declares is what the download keeps (its address, the page as its
    /// Referer, the browser's User-Agent, not the page's Cookie header), so the download's own
    /// look-up, when it starts, finds that one again; until the address is edited.
    #[test]
    fn a_declared_video_is_added_at_its_own_address() {
        let page = "https://films.example/films/before";
        let mut d = looked_up(false);
        d.page = page.into();
        d.from_browser = page.into();
        d.looked_up = page.into();
        d.context = mdm_ipc::Command {
            user_agent: Some("UA".into()),
            cookies: Some("session=1".into()),
            referer: Some("https://search.example/".into()),
            ..Default::default()
        };
        d.declared = Some(Declared {
            address: "https://player.vimeo.com/video/1244858801".into(),
            page: page.into(),
            name: Some("Before".into()),
            page_pictured: true,
        });
        let added = |d: &VideoDialog| match d.added() {
            Some(VideoOut::One(add)) => add,
            _ => panic!("a video is added"),
        };
        let add = added(&d);
        assert_eq!(
            add.page.as_str(),
            "https://player.vimeo.com/video/1244858801"
        );
        assert_eq!(add.context.referer.as_deref(), Some(page));
        assert_eq!(add.context.user_agent.as_deref(), Some("UA"));
        assert_eq!(add.context.cookies, None);
        // The picture only the page has (#3524): the page itself, asked as the browser did.
        let film = d.chosen;
        d.video.as_mut().unwrap().1[film].selector = mdm_tools::resolve::THUMB_ONLY.into();
        let add = added(&d);
        assert_eq!(add.page.as_str(), page);
        assert_eq!(add.context.cookies.as_deref(), Some("session=1"));
        d.video.as_mut().unwrap().1[film].selector = "22".into();
        // An address edited since: that address, as typed.
        d.page = "https://films.example/films/other".into();
        let add = added(&d);
        assert_eq!(add.page.as_str(), "https://films.example/films/other");
        assert_eq!(add.context.referer, None);
    }

    /// #611: a sound-only choice saves in the Music category's folder and is listed under Music;
    /// a video choice again goes back to Video's.
    #[test]
    fn a_sound_only_choice_saves_in_music_and_back() {
        let (video, music) = dirs();
        let mut d = looked_up(true);
        let (sound, film) = rows(&d);
        choose(&mut d, film);
        assert_eq!(d.save_folder(), video);
        assert_eq!(one(&d), (video.clone(), Category::Video));
        choose(&mut d, sound);
        assert_eq!(
            d.save_folder(),
            music,
            "Save to follows a sound-only choice"
        );
        assert_eq!(one(&d), (music.clone(), Category::Music));
        assert_eq!(d.category(), Category::Music, "the folder kept is Music's");
        choose(&mut d, film);
        assert_eq!(d.save_folder(), video, "and goes back for a video");
        assert_eq!(one(&d), (video, Category::Video));
    }

    /// #611: a folder the user typed or picked stays whatever is chosen; a sound-only download
    /// into it is still listed under Music.
    #[test]
    fn a_folder_the_user_chose_stays() {
        let mut d = looked_up(true);
        let (sound, film) = rows(&d);
        let own = std::env::temp_dir().join("mdm-611").join("Talks");
        d.folder = own.display().to_string();
        choose(&mut d, sound);
        assert_eq!(d.save_folder(), own);
        assert_eq!(one(&d), (own.clone(), Category::Music));
        choose(&mut d, film);
        assert_eq!(d.save_folder(), own);
        assert_eq!(one(&d), (own, Category::Video));
    }

    /// #3163: the folder and file name the MCP server's add_download gave. Save to is that
    /// folder whatever is chosen; File name is the name's stem with the choice's type, and it is
    /// kept as given (not shortened as MDM's own name is).
    #[test]
    fn a_given_folder_and_name_are_kept() {
        let own = std::env::temp_dir().join("mdm-3163").join("Clips");
        let folder = own.display().to_string();
        let mut d = looked_up_as(true, |d| d.with_given(Some(&folder), Some("My talk.MP4")));
        let (sound, film) = rows(&d);
        choose(&mut d, film);
        assert_eq!(d.name, "My talk.mp4");
        assert_eq!(one(&d), (own.clone(), Category::Video));
        choose(&mut d, sound);
        assert_eq!(d.name, "My talk.m4a", "the type follows the choice");
        assert_eq!(
            d.save_folder(),
            own,
            "Save to stays for a sound-only choice"
        );
        let Some(VideoOut::One(add)) = d.added() else {
            panic!("a video is added")
        };
        assert!(add.named, "kept as given");
        assert_eq!(add.dest.file_name().unwrap(), "My talk.m4a");
        // Nothing given: the Video category's folder and the video's title, as before.
        let (video, _) = dirs();
        let mut d = looked_up_as(true, |d| d.with_given(None, Some("  ")));
        choose(&mut d, film);
        assert_eq!((d.save_folder(), d.name.as_str()), (video, "A talk.mp4"));
        // Only a video or sound type gives way; any other ending is part of the name.
        assert_eq!(given_stem("Episode 1.5"), "Episode 1.5");
        assert_eq!(given_stem("clip.webm"), "clip");
        assert_eq!(given_stem("a/b.mkv"), "a_b");
    }

    /// The Music category deleted (#93): sound-only goes where video does, as before.
    #[test]
    fn without_a_music_category_sound_goes_as_video() {
        let (video, _) = dirs();
        let mut d = looked_up(false);
        let (sound, _) = rows(&d);
        choose(&mut d, sound);
        assert_eq!(d.save_folder(), video);
        assert_eq!(one(&d), (video, Category::Video));
    }

    /// #611: a playlist downloaded as sound only goes into the Music category's folder (then the
    /// list's own folder) and each of its videos is listed under Music; a video quality, Video's.
    #[test]
    fn a_playlist_as_sound_saves_in_music() {
        let (video, music) = dirs();
        let many = |d: &VideoDialog| match d.added() {
            Some(VideoOut::Many(add)) => (add.folder.parent().unwrap().to_owned(), add.category),
            _ => panic!("a playlist is added"),
        };
        // "Audio only, original" (8), then "Up to 1080p" (4).
        for (pick, folder, category) in
            [("8", music, Category::Music), ("4", video, Category::Video)]
        {
            let mut d = looked_up(true);
            d.show_sample_list(pick);
            // As each frame of the window does.
            d.follow_sound();
            assert_eq!(d.save_folder(), folder, "quality {pick}");
            assert_eq!(many(&d), (folder, category), "quality {pick}");
        }
    }

    /// #2670: a playlist's Subtitles row offers the last choice's languages, the interface's and
    /// English (the uploader's, then the automatic ones), "All the uploader's" always; the choice
    /// goes with every video (into them only with ffmpeg), none with the sound alone, and is
    /// remembered.
    #[test]
    fn a_playlist_has_the_subtitles_row() {
        let want = |langs: &[&str], automatic: bool, embed: bool| Subs {
            langs: langs.iter().map(|l| (*l).to_owned()).collect(),
            automatic,
            embed,
        };
        let codes = |subs: &[SubChoice]| -> Vec<(String, bool)> {
            subs.iter().map(|s| (s.code.clone(), s.automatic)).collect()
        };
        let lang = |c: &str, a: bool| (c.to_owned(), a);
        assert_eq!(
            codes(&playlist_subs(&want(&["de"], false, false), "fr")),
            [
                lang("de", false),
                lang("fr", false),
                lang("en", false),
                lang("de", true),
                lang("fr", true),
                lang("en", true)
            ]
        );
        assert_eq!(
            codes(&playlist_subs(&want(&[ALL_UPLOADERS], false, false), "EN")),
            [lang("EN", false), lang("EN", true)],
            "each language once"
        );
        let mut d = looked_up(false).with_subs(want(&["de"], false, true));
        d.tools = Some((
            None,
            None,
            Some(mdm_tools::Installed {
                version: "test".into(),
                exe: PathBuf::from("ffmpeg"),
            }),
            None,
        ));
        // "Up to 1080p".
        d.show_sample_list("4");
        let items = sub_items(&d.subs, false, d.offers_all());
        assert_eq!(items[..2], ["None", "All the uploader's"]);
        assert_eq!(items[d.sub_pick], d.subs[0].name, "German, as last time");
        let added = |d: &VideoDialog| match d.added() {
            Some(VideoOut::Many(add)) => add,
            _ => panic!("a playlist is added"),
        };
        let add = added(&d);
        assert_eq!(add.subs, want(&["de"], false, true));
        assert_eq!(add.remember, Some(want(&["de"], false, true)));
        // "All the uploader's", beside the videos without ffmpeg.
        d.sub_pick = 1;
        d.tools = Some((None, None, None, None));
        assert_eq!(added(&d).subs, want(&[ALL_UPLOADERS], false, false));
        // The sound alone ("Audio only, original"): none, the choice still remembered.
        d.show_sample_list("8");
        d.sub_pick = 1;
        let add = added(&d);
        assert_eq!(add.subs, Subs::default());
        assert_eq!(add.remember, Some(want(&[ALL_UPLOADERS], false, true)));
    }

    /// #2542: Subtitles only is the last choice of a video with subtitles (none without); chosen,
    /// it waits for subtitles to be chosen, has no part, chapters or subtitles in a video, and
    /// adds a download of the chosen subtitles alone, named as the video would be.
    #[test]
    fn subtitles_only_saves_the_chosen_subtitles_alone() {
        let d = looked_up(false);
        let (_, choices) = d.video.as_ref().unwrap();
        assert!(
            !choices
                .iter()
                .any(|c| mdm_tools::resolve::subtitles_only(&c.selector)),
            "a video without subtitles has none"
        );
        let mut d = looked_up(false);
        d.tools = Some((
            None,
            None,
            Some(mdm_tools::Installed {
                version: "test".into(),
                exe: PathBuf::from("ffmpeg"),
            }),
            None,
        ));
        d.show_sample();
        d.pick("subtitles only");
        let (_, choices) = d.video.as_ref().unwrap();
        assert_eq!(d.chosen, choices.len() - 1, "the last line");
        assert_eq!(choice_label(&choices[d.chosen].label), "Subtitles only");
        assert!(d.subtitles_only());
        d.part_on = true;
        d.embed = true;
        d.sub_pick = 0;
        assert!(!d.ready(), "no subtitles chosen yet");
        assert_eq!(d.subtitles_problem(), Some("Choose the subtitles to save"));
        // The first of the uploader's (after None and All the uploader's).
        d.sub_pick = 2;
        assert!(d.ready());
        assert!(matches!(d.part(), Ok(None)), "no part");
        let Some(VideoOut::One(add)) = d.added() else {
            panic!("one download")
        };
        assert_eq!(add.selector, mdm_tools::resolve::SUBS_ONLY);
        assert_eq!(add.subs.langs.len(), 1);
        assert!(!add.subs.embed, "no video to put them in");
        assert_eq!(
            add.dest.file_name().unwrap().to_string_lossy(),
            "A conference talk about download managers, recorded in Lisbon.srt"
        );
    }

    /// #3524: Thumbnail only stands beside Subtitles only, after the videos and the sounds; chosen,
    /// it has no part, subtitles, chapters or other file type, and adds a download of the picture
    /// alone, a JPEG named as the video would be. A video whose page names no picture still has the
    /// line, and Download Now says why it can't; the video itself downloads as ever.
    #[test]
    fn thumbnail_only_saves_the_picture_alone() {
        let ffmpeg = || {
            Some(mdm_tools::Installed {
                version: "test".into(),
                exe: PathBuf::from("ffmpeg"),
            })
        };
        let mut d = looked_up(false).with_subs(Subs {
            langs: vec!["de".into()],
            automatic: false,
            embed: true,
        });
        d.tools = Some((None, None, ffmpeg(), None));
        d.show_sample();
        d.container = Container::Mkv;
        let best = d.chosen;
        d.pick("thumbnail only");
        let (_, choices) = d.video.as_ref().unwrap();
        assert_eq!(d.chosen, choices.len() - 2, "beside Subtitles only");
        assert_eq!(choice_label(&choices[d.chosen].label), "Thumbnail only");
        assert!(d.thumbnail_only() && !d.subtitles_only());
        d.part_on = true;
        assert!(matches!(d.part(), Ok(None)), "no part");
        assert_eq!(d.thumbnail_problem(), None);
        assert!(d.ready());
        let Some(VideoOut::One(add)) = d.added() else {
            panic!("one download")
        };
        assert_eq!(add.selector, mdm_tools::resolve::THUMB_ONLY);
        assert_eq!(add.subs, Subs::default(), "no subtitles with it");
        assert_eq!(add.container, Container::Mp4, "no MKV of it");
        assert_eq!(
            add.dest.file_name().unwrap().to_string_lossy(),
            "A conference talk about download managers, recorded in Lisbon.jpg"
        );
        // A video again: its subtitles as before.
        d.part_on = false;
        choose(&mut d, best);
        assert_eq!(d.chosen_subs().langs, ["de"]);

        // No picture: said on Download Now, for this line only.
        let mut d = looked_up(false);
        d.pick("thumbnail only");
        assert!(d.thumbnail_only());
        assert_eq!(
            d.thumbnail_problem(),
            Some("The site gives no thumbnail for this video")
        );
        assert!(!d.ready());
        choose(&mut d, 0);
        assert!(d.ready());
    }

    /// #2731: choosing Subtitles only with Subtitles on None picks a language at once (the
    /// interface's, English here: the site's automatic English, as the uploader gave none), so
    /// Download Now works in one click; a video chosen again puts None back, unless the picked
    /// language was changed by hand. A language picked before is kept both ways, and None
    /// picked by hand on Subtitles only stays.
    #[test]
    fn subtitles_only_picks_a_language_at_once() {
        let mut d = looked_up(false);
        d.show_sample();
        let best = d.chosen;
        assert_eq!(d.sub_pick, 0, "None, as Options have it");
        d.pick("subtitles only");
        assert!(d.subtitles_only());
        assert_eq!(
            d.chosen_subs(),
            Subs {
                langs: vec!["en".into()],
                automatic: true,
                embed: false,
            },
            "the interface's language, picked at once"
        );
        assert!(d.ready(), "Download Now takes it");
        assert_eq!(d.subtitles_problem(), None);
        choose(&mut d, best);
        assert_eq!(d.sub_pick, 0, "a video again: None, as before");
        // MDM's pick changed by hand on Subtitles only: the hand's choice stays going back.
        d.pick("subtitles only");
        let portuguese = 2 + d.subs.iter().position(|s| s.code == "pt-PT").unwrap();
        assert_ne!(d.sub_pick, portuguese);
        d.sub_pick = portuguese;
        choose(&mut d, best);
        assert_eq!(
            d.sub_pick, portuguese,
            "a language changed by hand isn't undone"
        );
        // A language picked before: kept, and kept going back.
        d.sub_pick = 2 + d.subs.iter().position(|s| s.code == "de").unwrap();
        let german = d.chosen_subs();
        assert_eq!(german.langs, ["de"]);
        d.pick("subtitles only");
        assert_eq!(d.chosen_subs(), german);
        choose(&mut d, best);
        assert_eq!(d.chosen_subs(), german);
        // None picked by hand on Subtitles only: it stays, and Download Now says why.
        d.sub_pick = 0;
        d.pick("subtitles only");
        assert_ne!(d.sub_pick, 0);
        d.sub_pick = 0;
        d.name_from_choice();
        assert_eq!(d.sub_pick, 0);
        assert_eq!(d.subtitles_problem(), Some("Choose the subtitles to save"));
    }

    /// #2667: MKV chosen, a video's File name ends in `.mkv` and it is added as one, its
    /// subtitles put into it even from a WebM; a sound alone keeps its own file; without ffmpeg
    /// the choice is kept but the video stays as before; the type follows a switch back.
    #[test]
    fn mkv_is_asked_for_a_video_only() {
        let mut d = looked_up(false);
        d.tools = Some((
            None,
            None,
            Some(mdm_tools::Installed {
                version: "test".into(),
                exe: PathBuf::from("ffmpeg"),
            }),
            None,
        ));
        d = d.with_container(Container::Mkv);
        d.show_sample();
        let title = "A conference talk about download managers, recorded in Lisbon";
        assert_eq!(d.name, format!("{title}.mkv"));
        d.sub_pick = 2;
        d.embed = true;
        let Some(VideoOut::One(add)) = d.added() else {
            panic!("one download")
        };
        assert_eq!(add.container, Container::Mkv);
        assert_eq!(
            add.dest.file_name().unwrap().to_string_lossy(),
            format!("{title}.mkv")
        );
        assert!(!add.named, "the name MDM gave");
        assert!(add.subs.embed, "an MKV holds them");
        // A sound alone: its own file, the choice kept for the next video.
        d.pick("audio only original m4a");
        assert!(d.name.ends_with(".m4a"), "{}", d.name);
        let Some(VideoOut::One(add)) = d.added() else {
            panic!("one download")
        };
        assert_eq!(add.container, Container::Mp4);
        assert_eq!(d.container(), Container::Mkv);
        // Without ffmpeg nothing is moved into an MKV.
        d.tools = Some((None, None, None, None));
        let c = d.video.as_ref().unwrap().1[0].clone();
        assert_eq!(d.container_of(&c), Container::Mp4);
        assert_eq!(with_type("Talk.MP4", "mp4", "mkv"), "Talk.mkv");
        assert_eq!(with_type("Talk.webm", "mp4", "mkv"), "Talk.webm");
        assert_eq!(with_type(".mp4", "mp4", "mkv"), ".mp4");
    }

    /// #1439: the most compatible choice is said in the user's language, its height as data.
    #[test]
    fn the_most_compatible_choice_is_labelled() {
        let l = choice_label("Most compatible (H.264 + AAC) · 1080p");
        assert!(l.starts_with("Most compatible (H.264 + AAC) · "), "{l}");
        assert!(l.contains("1080p") && !l.contains("·  "), "{l}");
        // The sample's list has it second, picked by its name for the screenshots.
        let mut d = VideoDialog::blank(PathBuf::from("."));
        // ffmpeg there (never looked for on this computer): the merged qualities.
        let ffmpeg = mdm_tools::Installed {
            version: "test".into(),
            exe: PathBuf::from("ffmpeg"),
        };
        d.tools = Some((None, None, Some(ffmpeg), None));
        d.show_sample();
        d.pick("most");
        let (_, choices) = d.video.as_ref().unwrap();
        assert_eq!(d.chosen, 1);
        assert_eq!(choices[1].label, "Most compatible (H.264 + AAC) · 1080p");
        assert!(choices[1].selector.starts_with("299+140/"));
    }

    #[test]
    fn browser_lookup_keeps_the_most_compatible_choice_through_helper_refresh() {
        const TALK: &str = r#"{"title":"A talk","formats":[
            {"format_id":"140","ext":"m4a","vcodec":"none","acodec":"mp4a.40.2"},
            {"format_id":"701","ext":"mp4","height":2160,"vcodec":"av01.0.13M.10","acodec":"none"},
            {"format_id":"299","ext":"mp4","height":1080,"vcodec":"avc1.64002A","acodec":"none"}]}"#;
        let video = mdm_tools::resolve::parse(TALK.as_bytes()).unwrap();
        let choices = mdm_tools::resolve::choices(&video, true);
        let choice = choices
            .iter()
            .find(|choice| mdm_tools::resolve::is_compatible(choice))
            .unwrap();
        assert_eq!(choices[0].height, Some(2160));
        assert_ne!(choices[0].selector, choice.selector);
        assert!(choice.selector.starts_with("299+140/"));

        let page = url::Url::parse("https://video.example/talk").unwrap();
        let folder = std::env::temp_dir().join("mdm-browser-video");
        let slot = mdm_tools::video::InfoSlot::new(std::time::Instant::now());
        let add = VideoAdd {
            page: page.clone(),
            selector: choice.selector.clone(),
            dest: folder.join("talk.mp4"),
            category: Category::Video,
            size: choice.size,
            start_now: false,
            context: Default::default(),
            subs: Subs::default(),
            remember: None,
            preloaded: Some(mdm_tools::video::Preloaded {
                slot,
                selector: choice.selector.clone(),
                label: choice.label.clone(),
                merge: true,
            }),
            named: false,
            duration: None,
            part: None,
            container: Default::default(),
        };
        let ffmpeg = mdm_tools::Installed {
            version: "test".into(),
            exe: PathBuf::from("ffmpeg"),
        };
        let mut dialog = VideoDialog::blank(folder.clone());
        dialog.tools = Some((None, None, Some(ffmpeg), None));
        let mut dialog = dialog.with_lookup(add, video).unwrap();

        let selected = &dialog.video.as_ref().unwrap().1[dialog.chosen];
        assert_eq!(selected.selector, choice.selector);
        assert_eq!(dialog.preloaded.as_ref().unwrap().selector, choice.selector);
        assert!(dialog.preloaded.as_ref().unwrap().merge);

        dialog.show_part("0:15", "0:45", true);
        dialog.name = "My edited clip.mp4".into();
        dialog.refresh_video();
        let selected = &dialog.video.as_ref().unwrap().1[dialog.chosen];
        assert_eq!(selected.selector, choice.selector);
        assert_eq!(dialog.preloaded.as_ref().unwrap().selector, choice.selector);
        assert!(dialog.preloaded.as_ref().unwrap().merge);
        assert!(dialog.part_on);
        assert_eq!(dialog.part_from, "0:15");
        assert_eq!(dialog.part_to, "0:45");
        assert!(dialog.part_exact);
        assert_eq!(dialog.name, "My edited clip.mp4");

        let VideoOut::One(out) = dialog.added().unwrap() else {
            panic!("one video")
        };
        assert_eq!(out.selector, choice.selector);
        let cache = out.preloaded.unwrap();
        assert_eq!(cache.selector, choice.selector);
        assert_eq!(cache.label, choice.label);
        assert!(cache.merge);
    }

    /// #1961: a sound language by its own name, and English's when they differ; the original
    /// marked, an audio description said.
    #[test]
    fn a_sound_language_by_its_names() {
        assert_eq!(sound_language_name("de", false), "Deutsch · German");
        assert_eq!(sound_language_name("en", true), "English, original");
        // A language's code alone isn't the table's region (Spain's, Portugal's).
        assert_eq!(sound_language_name("es", false), "Español · Spanish");
        assert_eq!(sound_language_name("pt", false), "Português · Portuguese");
        assert_eq!(
            sound_language_name("pt-BR", false),
            "Português (Brasil) · Portuguese"
        );
        assert_eq!(
            sound_language_name("en-desc", false),
            "English, audio description"
        );
        assert_eq!(sound_language_name("iw", false), "עברית · Hebrew");
        assert_eq!(sound_language_name("zh", false), "简体中文 · Chinese");
        assert_eq!(sound_language_name("xx-yy", false), "xx-yy");
        // Every language Options offers has a name.
        let offered = sound_language_choices("");
        assert!(offered.len() >= 31);
        for c in &offered {
            assert_ne!(&sound_language_name(c, false), c, "{c}");
        }
        // The one chosen is offered, once.
        assert!(sound_language_choices("pt-BR").iter().any(|c| c == "pt-BR"));
        assert_eq!(
            sound_language_choices("de")
                .iter()
                .filter(|c| *c == "de")
                .count(),
            1
        );
    }

    /// #1961: a video whose sound comes in several languages has a Sound row, Options' language
    /// chosen when it has it; another language chosen keeps the line chosen, in that language.
    #[test]
    fn a_dubbed_video_offers_its_languages() {
        let mut d = VideoDialog::blank(PathBuf::from("."));
        let ffmpeg = mdm_tools::Installed {
            version: "test".into(),
            exe: PathBuf::from("ffmpeg"),
        };
        d.tools = Some((None, None, Some(ffmpeg), None));
        d.show_sample_dubbed();
        let codes: Vec<&str> = d.sound_langs.iter().map(|l| l.code.as_str()).collect();
        assert_eq!(codes, ["en", "ar", "de", "es"]);
        assert_eq!(d.sound_row(), SOUND_ROW);
        assert_eq!(d.sound_code(), Some("en"));
        d.pick("audio only original m4a");
        d.pick_sound("de");
        let (_, choices) = d.video.as_ref().unwrap();
        let c = &choices[d.chosen];
        assert_eq!(c.label, "Audio only original M4A");
        assert_eq!(c.selector, "140-1/ba[language=de]/ba");
        assert_eq!(c.language.as_deref(), Some("de"));
        // What Download Now adds takes that language's sound.
        let Some(VideoOut::One(add)) = d.added() else {
            panic!("one video")
        };
        assert_eq!(add.selector, "140-1/ba[language=de]/ba");
        // A video in one language: no Sound row, as before.
        d.show_sample();
        assert!(d.sound_langs.is_empty());
        assert_eq!(d.sound_row(), 0.0);
    }

    fn choice(height: Option<u32>, codec: Option<&str>, ext: &str, selector: &str) -> Choice {
        Choice {
            label: match height {
                Some(h) => format!("{h}p {}", ext.to_uppercase()),
                None => format!("Audio only {}", ext.to_uppercase()),
            },
            selector: selector.into(),
            ext: ext.into(),
            height,
            codec: codec.map(str::to_owned),
            ..Default::default()
        }
    }

    /// The phone starts on 1080p or less, in H.264 when there is one: not YouTube's 4K in AV1
    /// (689 MB, which most phones can't play smoothly), as the desktop does.
    #[test]
    fn a_phone_starts_on_1080p_in_h264() {
        let list = vec![
            choice(Some(2160), Some("AV1"), "mp4", "401+251"),
            choice(Some(2160), Some("VP9"), "mp4", "315+251"),
            choice(Some(1080), Some("AV1"), "mp4", "399+251"),
            choice(Some(1080), Some("VP9"), "mp4", "248+251"),
            choice(Some(1080), Some("H.264"), "mp4", "137+140"),
            choice(Some(720), Some("H.264"), "mp4", "136+140"),
            choice(None, None, "m4a", "140/ba"),
        ];
        assert_eq!(phone_default(&list, &[]), 4);
        // No H.264: the best of 1080p or less.
        let no_h264: Vec<Choice> = list
            .iter()
            .filter(|c| c.codec.as_deref() != Some("H.264"))
            .cloned()
            .collect();
        assert_eq!(phone_default(&no_h264, &[]), 2);
        // Only bigger ones: the nearest.
        assert_eq!(phone_default(&list[..2], &[]), 0);
        // Only the sound: it.
        assert_eq!(phone_default(&list[6..], &[]), 0);
        // The desktop's own default stays the best (#1240).
        assert_eq!(
            mdm_tools::resolve::pick(&list, None).map(|p| p.index),
            Some(0)
        );
    }

    /// An upright reel's 1080p is its width: its 1920-high picture is the phone's default, not
    /// a smaller one.
    #[test]
    fn an_upright_reels_1080p_is_its_width() {
        let list = vec![
            choice(Some(1920), Some("H.264"), "mp4", "a"),
            choice(Some(1280), Some("H.264"), "mp4", "b"),
            choice(Some(640), Some("H.264"), "mp4", "c"),
        ];
        let upright = mdm_tools::resolve::Format {
            video: true,
            width: Some(1080),
            height: Some(1920),
            ..Default::default()
        };
        assert_eq!(phone_default(&list, std::slice::from_ref(&upright)), 0);
        let wide = mdm_tools::resolve::Format {
            width: Some(1920),
            height: Some(1080),
            ..upright
        };
        // Lying down, 1080 is its height: the 1280 and 1920 lines are past it.
        assert_eq!(phone_default(&list, &[wide]), 2);
    }

    /// The phone's list: the videos, then the sound alone, a line just like another once, the
    /// chosen one always.
    #[test]
    fn the_phone_lists_each_kind_once() {
        let list = vec![
            choice(Some(1080), Some("H.264"), "mp4", "137+140"),
            choice(Some(1080), Some("H.264"), "mp4", "137+140/b"),
            choice(Some(720), Some("H.264"), "mp4", "136+140"),
            choice(None, None, "m4a", "140/ba"),
            choice(None, None, "mp3", "ba/mp3"),
        ];
        assert_eq!(phone_rows(&list, 0), (vec![0, 2], vec![3, 4]));
        assert_eq!(phone_rows(&list, 1), (vec![0, 1, 2], vec![3, 4]));
    }

    /// On a phone the qualities open as a sheet over the page, and closing it leaves the page's
    /// options as they were: the choice, the name, the folder.
    #[test]
    fn the_phones_sheet_keeps_the_pages_options() {
        let mut d = VideoDialog::blank(PathBuf::from("."));
        let ffmpeg = mdm_tools::Installed {
            version: "test".into(),
            exe: PathBuf::from("ffmpeg"),
        };
        d.tools = Some((None, None, Some(ffmpeg), None));
        d.show_qualities(true, false);
        assert!(d.qualities);
        let (_, choices) = d.video.as_ref().unwrap();
        // The sample's 1080p H.264, not its 4K.
        assert_eq!(choices[d.chosen].height, Some(1080));
        assert_eq!(choices[d.chosen].codec.as_deref(), Some("H.264"));
        let (name, folder) = (d.name.clone(), d.folder.clone());
        d.qualities = false;
        assert_eq!((d.name.clone(), d.folder.clone()), (name, folder));
        assert!(d.ready());
        // The desktop's: its best, as before.
        let mut desk = VideoDialog::blank(PathBuf::from("."));
        desk.show_qualities(false, false);
        assert!(!desk.qualities);
        assert_eq!(desk.chosen, 0);
    }

    /// #1102: a typed name too long for its folder (with the files saved beside it while it
    /// downloads) holds Download Now as it is typed, not failing once started; shortened, it goes.
    #[test]
    fn a_typed_name_too_long_holds_download_now() {
        let mut d = looked_up(false);
        let (_, video) = rows(&d);
        choose(&mut d, video);
        assert!(d.name_problem().is_none());
        assert!(d.ready());
        d.name = format!("{}.mp4", "x".repeat(240));
        assert!(d.name_problem().is_some());
        assert!(!d.ready());
        d.name = format!("{}.mp4", "x".repeat(100));
        assert!(d.name_problem().is_none());
        assert!(d.ready());
    }
}
