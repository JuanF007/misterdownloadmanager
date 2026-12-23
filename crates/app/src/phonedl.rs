//! A download on the phone (agent B's part of the phone rebuild): deleting with a clear choice
//! about the file and an Undo snackbar, the selection mode's contextual bar and its short
//! overflow, the ⋮ menu as a native sheet with sorting as a simple dialog, and the filters'
//! chips. Everything a command does is still the desktop's ([`App::run`]).

use super::*;
use crate::app::phone::Ico;
use crate::phonekit::{self as kit, AskOut, Row, Trailing};

/// Downloads taken off the list a moment ago, hidden while their snackbar offers Undo: they go
/// for real (with their files as chosen) once it is gone.
pub(crate) struct Trash {
    pub(crate) ids: Vec<u64>,
    /// The finished downloads' files go too (the choice in the delete sheet).
    pub(crate) files: bool,
}

/// The delete sheet: the downloads it asks about, and whether their finished files go too.
pub(crate) struct DeleteAsk {
    ids: Vec<u64>,
    files: bool,
    /// How many of them are finished (their files are what the choice is about).
    done: usize,
    name: String,
}

/// A file that returned HTTP 401 and the address its credentials are for.
pub(crate) struct SignIn {
    id: u64,
    url: url::Url,
    form: kit::Form,
}

impl SignIn {
    fn new(item: &Item) -> Self {
        let user = item.login.as_ref().map_or("", |(user, _)| user.as_str());
        let form = kit::Form::new(
            crate::i18n::t("Sign in"),
            vec![
                kit::FormField::new(
                    kit::no_colon(crate::i18n::t("User name:")),
                    user,
                    kit::Keyboard::Text,
                ),
                kit::FormField::new(crate::i18n::t("Password"), "", kit::Keyboard::Text).secret(),
            ],
            crate::i18n::t("Retry"),
        )
        .note(&crate::i18n::ltr(&item.url.origin().ascii_serialization()));
        Self {
            id: item.id,
            url: item.url.clone(),
            form,
        }
    }

    fn applies_to(&self, item: &Item) -> bool {
        item.id == self.id && item.url == self.url && item.needs_http_login()
    }
}

/// What the phone's snackbar's action undoes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Undo {
    /// Pause all: resumes what it paused.
    #[default]
    Resume,
    /// A delete: the downloads come back.
    Restore,
}

/// The sort dialog's choices: their words, and the list's sort each one is (column, ascending;
/// none: the order they were added in).
const SORTS: [(&str, Option<(usize, bool)>); 8] = [
    // i18n: the phone's sort dialog: the downloads in the order they were added
    (crate::i18n::mark("Order added"), None),
    // i18n: the phone's sort dialog: by the date added, newest at the top
    (
        crate::i18n::mark("Newest first"),
        Some((list::ADDED, false)),
    ),
    // i18n: the phone's sort dialog: by file name, A to Z
    (crate::i18n::mark("Name (A to Z)"), Some((0, true))),
    // i18n: the phone's sort dialog: by file name, Z to A
    (crate::i18n::mark("Name (Z to A)"), Some((0, false))),
    // i18n: the phone's sort dialog: the biggest files at the top
    (crate::i18n::mark("Largest first"), Some((2, false))),
    // i18n: the phone's sort dialog: the smallest files at the top
    (crate::i18n::mark("Smallest first"), Some((2, true))),
    // i18n: the phone's sort dialog: grouped by status (downloading, paused, finished...)
    (crate::i18n::mark("Status"), Some((3, true))),
    // i18n: the phone's sort dialog: the fastest downloads at the top
    (crate::i18n::mark("Fastest first"), Some((5, false))),
];

impl App {
    /// Whether a window of the app's own is over the phone's pages this frame (drawn after
    /// them, in [`App::dialogs`]): Back is its, so the pages under it leave it alone.
    pub(crate) fn phone_modal(&self) -> bool {
        self.phone_delete.is_some()
            || self.phone_sign_in.is_some()
            || self.phone_more
            || self.phone_pick_more.is_some()
            || self.phone_pick_sub.is_some()
            || self.phone_sort.is_some()
            || self.phone_folder_ask.is_some()
            || self.phone_new_queue.is_some()
            || self.notice.is_some()
            || self.confirm_delete.is_some()
            || self.confirm_delete_missing.is_some()
            || self.duplicate.is_some()
            || self.shown_existing.is_some()
            || self.limit_notice.is_some()
            || self.cnl.ask.is_some()
            || !self.complete.is_empty()
            || !self.summaries.is_empty()
            || !self.checksums.is_empty()
            || !self.properties.is_empty()
            || self.torrent_settings.is_some()
            || self.torrent_files.is_some()
            || self.tests.damaged.is_some()
            || self.extracts.ask.is_some()
            || self.extracts.needs_7zip.is_some()
            // A category's properties and its deletion (Settings → Downloads, a chip): Back
            // closes them first, not the pages behind.
            || self.category_dlg.is_some()
            || self.confirm_category_delete.is_some()
            || crate::crash::other_windows()
    }

    /// A paused download's notification's Resume (android.rs): resumed as its row's would be.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn resume_from_notice(&mut self, id: u64) {
        if self.items.iter().any(|i| i.id == id && i.can_start()) {
            let ctx = self.ui_ctx.clone();
            self.run(Cmd::Resume, Some(id), &ctx);
        }
    }

    /// Whether download `id` is waiting in the trash (its Undo snackbar is up): hidden.
    pub(crate) fn in_trash(&self, id: u64) -> bool {
        self.phone_trash
            .as_ref()
            .is_some_and(|t| t.ids.contains(&id))
    }

    /// Delete on the phone: downloads that aren't finished go at once (their partial data with
    /// them: nothing is left behind unsaid); finished ones ask first whether their files go too,
    /// the last answer chosen to begin with. Either way an Undo snackbar follows.
    pub(crate) fn phone_ask_delete(&mut self, ids: Vec<u64>) {
        let gone: Vec<&Item> = ids
            .iter()
            .filter_map(|id| self.items.iter().find(|i| i.id == *id && i.live.is_none()))
            .collect();
        let Some(first) = gone.first() else { return };
        let done = gone
            .iter()
            .filter(|i| i.status == Status::Complete && i.gallery.is_none() && i.zip.is_none())
            .count();
        let name = first.file_name.clone();
        let ids: Vec<u64> = gone.iter().map(|i| i.id).collect();
        if done == 0 {
            self.phone_remove(ids, false);
        } else {
            self.phone_delete = Some(DeleteAsk {
                ids,
                files: self.settings.phone_delete_files,
                done,
                name,
            });
        }
    }

    /// `ids` off the list now (hidden), for good once their snackbar is gone; `files`: the
    /// finished ones' files go too. A delete still waiting goes for good first.
    fn phone_remove(&mut self, ids: Vec<u64>, files: bool) {
        self.phone_empty_trash();
        let n = ids.len() as u64;
        let name = self
            .items
            .iter()
            .find(|i| Some(&i.id) == ids.first())
            .map(|i| i.file_name.clone())
            .unwrap_or_default();
        let text = if n == 1 && files {
            crate::i18n::fmt(
                // i18n: the phone's message after a download and its file were deleted, with Undo
                crate::i18n::t("Deleted \"{name}\" and its file"),
                &[("name", &crate::i18n::isolate(&name))],
            )
        } else if n == 1 {
            crate::i18n::fmt(
                // i18n: the phone's message after a download was removed from the list, with Undo
                crate::i18n::t("Removed \"{name}\""),
                &[("name", &crate::i18n::isolate(&name))],
            )
        } else if files {
            crate::i18n::fmt(
                &crate::i18n::tn(
                    n,
                    // i18n: the phone's message after downloads and their files were deleted, with Undo
                    "{n} download and its file deleted",
                    "{n} downloads and their files deleted",
                ),
                &[("n", &crate::i18n::integer(n))],
            )
        } else {
            crate::i18n::fmt(
                &crate::i18n::tn(
                    n,
                    // i18n: the phone's message after downloads were removed from the list, with Undo
                    "{n} download removed",
                    "{n} downloads removed",
                ),
                &[("n", &crate::i18n::integer(n))],
            )
        };
        crate::phonekit::haptic();
        // Their notifications go with them (a finished one's stays otherwise).
        #[cfg(target_os = "android")]
        crate::android::notices::forget(&ids);
        self.phone_snack = Some(crate::phonekit::Snack::new(
            text,
            Some(crate::i18n::t("Undo").to_owned()),
            ids.clone(),
        ));
        self.phone_snack_undo = Undo::Restore;
        self.phone_trash = Some(Trash { ids, files });
        self.selection.apply(crate::selection::Pick::Clear, &[]);
        self.ui_ctx
            .data_mut(|d| d.insert_temp(egui::Id::unique("phone-picking"), false));
    }

    /// Whether the list holds downloads, those deleted on the phone while Undo is still offered
    /// left out: the empty list then reads as the first start's ("No downloads yet"), not as an
    /// empty category's (#2481).
    pub(crate) fn has_downloads(&self) -> bool {
        let trash = self.phone_trash.as_ref().map_or(&[][..], |t| &t.ids[..]);
        self.items.iter().any(|i| !trash.contains(&i.id))
    }

    /// The downloads in the trash go for good: the unfinished ones with their partial data,
    /// the finished ones with their files when that was chosen.
    pub(crate) fn phone_empty_trash(&mut self) {
        let Some(trash) = self.phone_trash.take() else {
            return;
        };
        let (done, unfinished): (Vec<u64>, Vec<u64>) = trash.ids.iter().partition(|id| {
            self.items
                .iter()
                .any(|i| i.id == **id && i.status == Status::Complete)
        });
        if !unfinished.is_empty() {
            self.remove_downloads(&unfinished, true);
        }
        if !done.is_empty() {
            self.remove_downloads(&done, trash.files);
        }
        self.dirty = true;
    }

    /// The screen goes to the background (Android's `onStop`): a delete still waiting on its
    /// Undo goes for good, its snackbar with it, so a process ended from Recents can't bring the
    /// downloads back. Another snackbar stays.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn phone_leave(&mut self) {
        if self.phone_trash.is_none() {
            return;
        }
        self.phone_empty_trash();
        if self.phone_snack_undo == Undo::Restore {
            self.phone_snack = None;
        }
    }

    /// Add to queue → Create new queue: its name asked; once given, the queue is made, the
    /// downloads join it and selection mode ends (a snackbar says so). The Queues tab's New
    /// queue (no downloads): the queue is made and its page opens.
    fn phone_new_queue_dialog(&mut self, ctx: &egui::Context) {
        let Some((mut d, ids)) = self.phone_new_queue.take() else {
            return;
        };
        match kit::dialog_back(ctx, egui::Id::unique("phone-new-queue-for"), &mut d) {
            kit::DialogOut::Open => self.phone_new_queue = Some((d, ids)),
            kit::DialogOut::Text(text) => {
                let text = text.trim().to_owned();
                if text.is_empty() {
                    d.set_error(Some(crate::i18n::t("Type a name").to_owned()));
                    self.phone_new_queue = Some((d, ids));
                } else if self.queue_name_taken(&text) {
                    d.set_error(Some(
                        crate::i18n::t("Another queue has this name").to_owned(),
                    ));
                    self.phone_new_queue = Some((d, ids));
                } else {
                    self.edit_queues(|qs| {
                        qs.push(crate::queue::Queue::new(&text, false));
                    });
                    if ids.is_empty() {
                        self.phone_open(crate::app::phone::PhonePage::System(Box::new(
                            crate::app::phonesystem::SystemPage::Queue(
                                crate::app::phonesystem::QueuePage::new(&text),
                            ),
                        )));
                        return;
                    }
                    if let Some(q) = self.queues.iter().position(|q| q.name == text) {
                        self.selection.set_many(&ids);
                        self.run(Cmd::AddToQueue(q), None, ctx);
                    }
                    // Out of selection mode: nothing stays picked.
                    self.selection.set_many(&[]);
                    self.phone_snack = Some(kit::Snack::new(
                        crate::i18n::fmt(
                            // i18n: the phone's message after downloads were put in a new queue; {queue} = its name
                            crate::i18n::t("Added to {queue}"),
                            &[("queue", &crate::i18n::isolate(&text))],
                        ),
                        None,
                        Vec::new(),
                    ));
                }
            }
            _ => {}
        }
    }

    pub(crate) fn phone_ask_sign_in(&mut self, id: u64) -> bool {
        let Some(item) = self.item(id).filter(|i| i.needs_http_login()) else {
            return false;
        };
        self.phone_sign_in = Some(SignIn::new(item));
        true
    }

    fn phone_sign_in_sheet(&mut self, ctx: &egui::Context) {
        let Some(mut ask) = self.phone_sign_in.take() else {
            return;
        };
        let Some(item) = self.item(ask.id).filter(|i| ask.applies_to(i)) else {
            return;
        };
        match kit::form_sheet(
            ctx,
            egui::Id::unique(("phone-sign-in", ask.id)),
            &mut ask.form,
        ) {
            kit::FormOut::Done(values) => {
                let [user, password] = values.as_slice() else {
                    return;
                };
                if user.is_empty() {
                    ask.form
                        .set_error(0, crate::i18n::t("Type a name").to_owned());
                    self.phone_sign_in = Some(ask);
                } else {
                    item.login = Some((user.clone(), password.clone()));
                    self.start(ask.id, true);
                }
            }
            kit::FormOut::Open => self.phone_sign_in = Some(ask),
            kit::FormOut::Cancelled | kit::FormOut::Delete => {}
        }
    }

    /// The snackbar's Undo for a delete: the downloads come back as they were.
    pub(crate) fn phone_restore(&mut self) {
        self.phone_trash = None;
        self.dirty = true;
    }

    /// The phone's own windows, drawn over everything after the pages ([`App::dialogs`]): the
    /// delete sheet, the ⋮ sheet and the sort dialog.
    pub(crate) fn phone_dialogs(&mut self, ctx: &egui::Context) {
        if !crate::app::phone::active(ctx) {
            return;
        }
        self.phone_delete_sheet(ctx);
        self.phone_sign_in_sheet(ctx);
        if let Some(d) = &mut self.phone_folder_ask
            && !matches!(d.show(ctx), crate::dialogs::Outcome::Open)
        {
            self.phone_folder_ask = None;
        }
        self.phone_new_queue_dialog(ctx);
        self.phone_more_sheet(ctx);
        self.phone_pick_more_sheet(ctx);
        if let Some(d) = &mut self.phone_sort {
            match kit::dialog_back(ctx, egui::Id::unique("phone-sort"), d) {
                kit::DialogOut::Chose(k) => {
                    self.list.sort = SORTS.get(k).and_then(|s| s.1);
                    self.list.scroll = 0.0;
                    self.phone_sort = None;
                    self.dirty = true;
                }
                kit::DialogOut::Open => {}
                _ => self.phone_sort = None,
            }
        }
    }

    fn phone_delete_sheet(&mut self, ctx: &egui::Context) {
        let Some(ask) = &mut self.phone_delete else {
            return;
        };
        let n = ask.ids.len() as u64;
        let title = if n == 1 {
            // i18n: the phone's delete sheet's title, one download
            crate::i18n::t("Delete this download?").to_owned()
        } else {
            crate::i18n::fmt(
                // i18n: the phone's delete sheet's title, several downloads
                &crate::i18n::tn(n, "Delete {n} download?", "Delete {n} downloads?"),
                &[("n", &crate::i18n::integer(n))],
            )
        };
        let t = kit::tones();
        let name = crate::i18n::isolate(&ask.name);
        let lines: Vec<(&str, egui::Color32)> = if n == 1 {
            vec![(name.as_str(), t.on_surface)]
        } else {
            Vec::new()
        };
        let keep_summary = if ask.done as u64 == n {
            // i18n: the phone's delete sheet: under "Remove from the list only"
            crate::i18n::t("The file stays in its folder")
        } else {
            // i18n: the phone's delete sheet, with unfinished downloads among those deleted: under "Remove from the list only"
            crate::i18n::t("Finished files stay; unfinished parts are deleted")
        };
        let rows = [
            // i18n: the phone's delete sheet: a choice that keeps the downloaded file
            Row::new(crate::i18n::t("Remove from the list only"))
                .summary(keep_summary)
                .trailing(Trailing::Radio(!ask.files)),
            // i18n: the phone's delete sheet: a choice that deletes the downloaded file too
            Row::new(crate::i18n::t("Delete the file too"))
                .summary(
                    // i18n: the phone's delete sheet: under "Delete the file too"
                    crate::i18n::t("It is deleted from this phone"),
                )
                .trailing(Trailing::Radio(ask.files)),
        ];
        let cancel = crate::i18n::t("Cancel");
        let delete = crate::i18n::t("Delete");
        let out = kit::ask_sheet(
            ctx,
            egui::Id::unique("phone-delete"),
            &title,
            &lines,
            &rows,
            &[
                (cancel, kit::Style::Outlined, true),
                (delete, kit::Style::Danger, true),
            ],
        );
        match out {
            AskOut::Row(k) => ask.files = k == 1,
            AskOut::Button(1) => {
                let ask = self.phone_delete.take().expect("open");
                self.settings.phone_delete_files = ask.files;
                self.phone_remove(ask.ids, ask.files);
            }
            AskOut::Button(_) | AskOut::Closed => self.phone_delete = None,
            AskOut::Open => {}
        }
    }

    /// The ⋮ menu: the commands the page's bars leave out, as rows of a sheet; only what can be
    /// done now is listed.
    fn phone_more_sheet(&mut self, ctx: &egui::Context) {
        if !self.phone_more {
            return;
        }
        let sorted = SORTS
            .iter()
            .position(|s| s.1 == self.list.sort)
            .unwrap_or(0);
        let sort_now = crate::i18n::t(SORTS[sorted].0);
        let any_done = self.items.iter().any(|i| i.status == Status::Complete);
        let rows: Vec<(Row, Option<Cmd>)> = [
            // i18n: the phone's ⋮ menu: sort the list (opens the choices)
            (
                Row::new(crate::i18n::t("Sort"))
                    .summary(sort_now)
                    .icon(Ico::Sort),
                None,
                true,
            ),
            (
                // i18n: the phone's ⋮ menu
                Row::new(crate::i18n::t("Open a torrent file")).icon(Ico::File),
                Some(Cmd::OpenTorrentFile),
                true,
            ),
            (
                // i18n: the phone's ⋮ menu
                Row::new(crate::i18n::t("Add a magnet link")).icon(Ico::Magnet),
                Some(Cmd::AddMagnet),
                true,
            ),
            (
                // i18n: the phone's ⋮ menu
                Row::new(crate::i18n::t("Add a batch download")).icon(Ico::Plus),
                Some(Cmd::Batch),
                true,
            ),
            (
                Row::new(crate::i18n::t("Download video from a page")).icon(Ico::Globe),
                Some(Cmd::VideoPage),
                true,
            ),
            (
                Row::new(crate::i18n::t("Link grabber")).icon(Ico::Link),
                Some(Cmd::LinkGrabber),
                true,
            ),
            (
                Row::new(crate::i18n::t("Pause all")).icon(Ico::Pause),
                Some(Cmd::StopAll),
                self.can_stop_all(),
            ),
            (
                // i18n: the phone's ⋮ menu: delete every finished download (asks about their files, then Undo)
                Row::new(crate::i18n::t("Delete all completed")).icon(Ico::Trash),
                Some(Cmd::DeleteCompleted),
                any_done,
            ),
            (
                // i18n: the phone's ⋮ menu: remove completed downloads whose files are missing from disk
                Row::new(crate::i18n::t("Delete missing")).icon(Ico::Trash),
                Some(Cmd::DeleteMissing),
                any_done,
            ),
            (
                Row::new(crate::i18n::t("Scheduler")).icon(Ico::Clock),
                Some(Cmd::Scheduler),
                true,
            ),
        ]
        .into_iter()
        .filter(|(_, _, on)| *on)
        .map(|(r, c, _)| (r, c))
        .collect();
        let shown: Vec<Row> = rows
            .iter()
            .map(|(r, _)| Row {
                title: r.title,
                summary: r.summary,
                icon: r.icon,
                image: None,
                square: false,
                trailing: Trailing::None,
                enabled: true,
                danger: false,
            })
            .collect();
        let out = kit::ask_sheet(
            ctx,
            egui::Id::unique("phone-more"),
            crate::i18n::t("More options"),
            &[],
            &shown,
            &[],
        );
        match out {
            AskOut::Row(k) => {
                self.phone_more = false;
                match rows.get(k).and_then(|r| r.1) {
                    Some(cmd) => {
                        if matches!(cmd, Cmd::StopAll) {
                            self.phone_pause_all_snack();
                        }
                        self.run(cmd, None, ctx);
                    }
                    None => {
                        let options = SORTS
                            .iter()
                            .map(|s| crate::i18n::t(s.0).to_owned())
                            .collect();
                        self.phone_sort = Some(kit::Dialog::choice(
                            // i18n: the phone's sort dialog's title
                            crate::i18n::t("Sort by"),
                            options,
                            Some(sorted),
                        ));
                    }
                }
            }
            AskOut::Closed | AskOut::Button(_) => self.phone_more = false,
            AskOut::Open => {}
        }
    }

    /// Selection mode's ⋮: the picked downloads' other commands (what the bar doesn't have, and
    /// only what applies, `trim_overflow`) as a sheet like More options: a title, an icon and a
    /// plain label each. A submenu (Add to queue, Send to, Torrent) opens as a choice dialog.
    fn phone_pick_more_sheet(&mut self, ctx: &egui::Context) {
        if let Some((d, cmds, target)) = &mut self.phone_pick_sub {
            let (cmds, target) = (cmds.clone(), *target);
            match kit::dialog_back(ctx, egui::Id::unique("phone-pick-sub"), d) {
                kit::DialogOut::Chose(k) => {
                    self.phone_pick_sub = None;
                    if let Some(cmd) = cmds.get(k) {
                        self.run(*cmd, target, ctx);
                    }
                }
                kit::DialogOut::Open => {}
                _ => self.phone_pick_sub = None,
            }
            return;
        }
        let Some(first) = self.phone_pick_more else {
            return;
        };
        let entries = trim_overflow(self.item_entries(Some(first)));
        let shown: Vec<(Ico, String, &MenuEntry<Cmd>)> = entries
            .iter()
            .filter(|e| !matches!(e, MenuEntry::Sep))
            .map(|e| match e {
                MenuEntry::Item(label, cmd, ..) | MenuEntry::Radio(label, cmd, ..) => {
                    let (ico, words) = plain_command(*cmd, label);
                    (ico, words, e)
                }
                MenuEntry::Sub(label, ..) => (sub_icon(label), plain_label(label), e),
                MenuEntry::Sep => unreachable!("filtered"),
            })
            .collect();
        let rows: Vec<Row> = shown
            .iter()
            .map(|(ico, words, e)| {
                let r = Row::new(words).icon(*ico);
                if matches!(e, MenuEntry::Sub(..)) {
                    r.trailing(Trailing::Chevron)
                } else {
                    r
                }
            })
            .collect();
        let out = kit::ask_sheet(
            ctx,
            egui::Id::unique("phone-pick-more"),
            crate::i18n::t("More options"),
            &[],
            &rows,
            &[],
        );
        match out {
            AskOut::Row(k) => {
                self.phone_pick_more = None;
                match shown.get(k).map(|s| s.2) {
                    Some(MenuEntry::Item(_, cmd, ..)) | Some(MenuEntry::Radio(_, cmd, ..)) => {
                        let cmd = *cmd;
                        self.run(cmd, Some(first), ctx);
                    }
                    Some(MenuEntry::Sub(label, _, children)) => {
                        // Add to queue: the queues it is in come first, ticked (they aren't
                        // offered again, minor 26).
                        // Add to queue: every queue, in order, the one it is in ticked; one it
                        // can't join says why (a finished file goes only to a synchronization
                        // queue), then Create new queue (minor 26).
                        let queue_menu = children.iter().any(|c| {
                            matches!(
                                c,
                                MenuEntry::Item(_, Cmd::AddToQueue(_), ..)
                                    | MenuEntry::Item(_, Cmd::NewQueue, ..)
                            )
                        });
                        let mut labels: Vec<String> = Vec::new();
                        let mut cmds: Vec<Cmd> = Vec::new();
                        let mut chosen = None;
                        if queue_menu {
                            for (q, queue) in self.queues.iter().enumerate() {
                                let name = crate::i18n::t(&queue.name).to_owned();
                                let offered = children.iter().any(|c| {
                                    matches!(c, MenuEntry::Item(_, Cmd::AddToQueue(k), true, _) if *k == q)
                                });
                                if queue.items.contains(&first) {
                                    chosen.get_or_insert(labels.len());
                                    labels.push(name);
                                    cmds.push(Cmd::None);
                                } else if offered {
                                    labels.push(name);
                                    cmds.push(Cmd::AddToQueue(q));
                                } else {
                                    labels.push(crate::i18n::fmt(
                                        // i18n: the phone's Add to queue list: a queue a finished download can't join; {queue} = its name
                                        crate::i18n::t("{queue} (for unfinished downloads)"),
                                        &[("queue", &name)],
                                    ));
                                    cmds.push(Cmd::None);
                                }
                            }
                        }
                        let (more_labels, more_cmds): (Vec<String>, Vec<Cmd>) = children
                            .iter()
                            .filter_map(|c| match c {
                                MenuEntry::Item(_, Cmd::AddToQueue(_), ..) if queue_menu => None,
                                MenuEntry::Item(l, cmd, true, _)
                                | MenuEntry::Radio(l, cmd, true, _) => {
                                    Some((plain_command(*cmd, l).1, *cmd))
                                }
                                _ => None,
                            })
                            .unzip();
                        labels.extend(more_labels);
                        cmds.extend(more_cmds);
                        let title = plain_label(label);
                        self.phone_pick_sub = Some((
                            kit::Dialog::choice(&title, labels, chosen),
                            cmds,
                            Some(first),
                        ));
                    }
                    _ => {}
                }
            }
            AskOut::Closed | AskOut::Button(_) => self.phone_pick_more = None,
            AskOut::Open => {}
        }
    }

    /// Pause all's snackbar: what it pauses can be resumed with Undo.
    pub(crate) fn phone_pause_all_snack(&mut self) {
        let running: Vec<u64> = self
            .items
            .iter()
            .filter(|i| i.live.is_some())
            .map(|i| i.id)
            .collect();
        if running.is_empty() {
            return;
        }
        self.phone_empty_trash();
        crate::phonekit::haptic();
        self.phone_snack = Some(crate::phonekit::Snack::new(
            crate::i18n::tn(
                running.len() as u64,
                // i18n: the phone's message after Pause all, with Undo
                "{n} download paused",
                "{n} downloads paused",
            ),
            Some(crate::i18n::t("Undo").to_owned()),
            running,
        ));
        self.phone_snack_undo = Undo::Resume;
    }

    /// Selection mode's bar at the bottom (`nav`, screen): what applies to the downloads picked,
    /// and only that: Open (one finished), Share (finished ones), Pause or Resume, Delete.
    pub(super) fn phone_pick_bar(&mut self, ui: &mut Ui, nav: egui::Rect) -> Option<Cmd> {
        // The window has the focus back: files may have gone, or come back, meanwhile.
        if std::mem::take(&mut self.recheck_visible_on_focus) {
            self.recheck_chosen(None);
        }
        let picked = self.chosen(None);
        let done = picked
            .iter()
            .filter(|i| i.status == Status::Complete)
            .count();
        // Greyed while the file is gone, as in the desktop's right-click menu (#3674).
        let can_open = picked.iter().any(|i| !self.is_item_missing(i));
        let can_share = picked
            .iter()
            .any(|i| i.status == Status::Complete && !self.has_no_file(i));
        let running = picked.iter().any(|i| i.live.is_some());
        let resumable = picked.iter().any(|i| i.can_start());
        let deletable = picked.iter().any(|i| i.live.is_none());
        let mut buttons: Vec<(Ico, &str, bool, Cmd)> = Vec::new();
        if done == 1 && picked.len() == 1 {
            // i18n: verb: opens the downloaded file
            buttons.push((Ico::File, crate::i18n::t("Open"), can_open, Cmd::Open));
        }
        if done > 0 {
            buttons.push((
                Ico::Share,
                // i18n: the phone's selection bar: send the file to another app
                crate::i18n::t("Share"),
                can_share,
                Cmd::ShareFile,
            ));
        }
        if running {
            // i18n: the phone's selection bar: pause the picked downloads
            buttons.push((Ico::Pause, crate::i18n::t("Pause"), true, Cmd::Stop));
        } else if resumable {
            buttons.push((Ico::Play, crate::i18n::t("Resume"), true, Cmd::Resume));
        }
        buttons.push((Ico::Trash, crate::i18n::t("Delete"), deletable, Cmd::Remove));
        let t = kit::tones();
        ui.painter().rect_filled(nav, 0.0, t.container);
        let w = nav.width() / buttons.len() as f32;
        let mut chosen = None;
        for (k, (ico, label, enabled, cmd)) in buttons.into_iter().enumerate() {
            // From the reading's start.
            let x = if winui::rtl() {
                nav.max.x - w * (k + 1) as f32
            } else {
                nav.min.x + w * k as f32
            };
            let at = egui::Rect::from_min_size(pos2(x, nav.min.y), egui::vec2(w, nav.height()));
            let sense = if enabled {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            };
            let r = ui.interact(at, egui::Id::unique(("phone-pick-bar", label)), sense);
            kit::pressed(ui, at.shrink2(egui::vec2(6.0, 8.0)), &r, 16.0, t.on_surface);
            let ink = if enabled {
                t.on_surface
            } else {
                kit::disabled(t.on_surface)
            };
            crate::app::phone::icon(
                ui.painter(),
                pos2(at.center().x, at.min.y + 26.0),
                24.0,
                ico,
                ink,
                1.8,
            );
            let g = kit::label_galley(
                ui,
                label,
                kit::Type::LabelMedium.font_capped(1.3),
                ink,
                w - 4.0,
            );
            let gs = g.size();
            ui.painter()
                .galley(pos2(at.center().x - gs.x / 2.0, at.min.y + 44.0), g, ink);
            winui::expose(&r, egui::Role::Button, label, enabled, None);
            if enabled && r.clicked() {
                kit::haptic();
                chosen = Some(cmd);
            }
        }
        chosen
    }
}

/// A count of bytes with its thousands grouped, as the phone shows one in full: "30,000,000"
/// (the interface language's grouping elsewhere).
pub(crate) fn grouped(n: u64) -> String {
    if crate::i18n::code() != "en" {
        return crate::i18n::integer(n);
    }
    let digits = n.to_string();
    let mut out = String::new();
    for (k, c) in digits.chars().enumerate() {
        if k > 0 && (digits.len() - k).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A menu label as the phone says it: translated, without its `&`, its "..." and its shortcut.
fn plain_label(label: &str) -> String {
    let (text, _) = crate::chrome::plain(crate::i18n::tc("menu", label));
    crate::chrome::without_shortcut(&text)
        .trim_end_matches("...")
        .trim_end_matches('…')
        .trim()
        .to_owned()
}

/// A picked download's command on the phone: its icon and its words (the phone's own plain
/// words for the common ones, else the menu's, cleaned).
fn plain_command(cmd: Cmd, label: &str) -> (Ico, String) {
    let own = |ico: Ico, words: &str| (ico, words.to_owned());
    match cmd {
        // i18n: the phone's selection menu: open the file with an app chosen from a list
        Cmd::OpenWith => own(Ico::File, crate::i18n::t("Open with another app")),
        Cmd::OpenFolder => own(Ico::Folder, crate::i18n::t("Open folder")),
        // i18n: the phone's selection menu: move the file or change its name
        Cmd::MoveRename => own(Ico::Pencil, crate::i18n::t("Move or rename")),
        // i18n: the phone's selection menu: download the file again from the start
        Cmd::Redownload => own(Ico::Retry, crate::i18n::t("Download again")),
        // i18n: the phone's selection menu: give the download a new address (its old one expired)
        Cmd::RefreshAddress => own(Ico::Link, crate::i18n::t("Refresh the address")),
        Cmd::VerifyChecksum => own(Ico::Shield, crate::i18n::t("Verify checksum")),
        Cmd::Extract => own(Ico::Download, crate::i18n::t("Extract")),
        Cmd::TestArchive => own(Ico::Check, crate::i18n::t("Test archive")),
        // i18n: the phone's selection menu: take the download out of its queue
        Cmd::RemoveFromQueue => own(Ico::Minus, crate::i18n::t("Remove from its queue")),
        Cmd::TorrentFiles => own(Ico::File, crate::i18n::t("Torrent files")),
        // i18n: the phone's selection menu: the torrent's own share limits
        Cmd::TorrentShareLimits => own(Ico::Sliders, crate::i18n::t("Share limits")),
        Cmd::TorrentCopyMagnet => own(Ico::Copy, crate::i18n::t("Copy magnet link")),
        // i18n: the phone's selection menu: save a copy of the torrent's .torrent file in a folder
        Cmd::TorrentSaveFile => own(Ico::Download, crate::i18n::t("Save the .torrent file")),
        Cmd::Properties => own(Ico::Info, crate::i18n::tc("menu", "Properties")),
        Cmd::DeleteMissing => own(Ico::Trash, crate::i18n::t("Delete missing")),
        _ => (Ico::Chevron, plain_label(label)),
    }
}

/// A submenu's icon in the phone's selection menu.
fn sub_icon(label: &str) -> Ico {
    match label {
        "Send to" => Ico::Share,
        "Torrent" => Ico::Magnet,
        _ => Ico::Queues,
    }
}

/// The picked downloads' overflow on the phone: the desktop's right-click menu less what the
/// contextual bar has (Open, Share, Pause, Resume, Delete) and less what can't be done now (it
/// is hidden, not greyed); empty submenus and doubled separators go too.
pub(super) fn trim_overflow(entries: Vec<MenuEntry<Cmd>>) -> Vec<MenuEntry<Cmd>> {
    let on_bar = |c: &Cmd| {
        matches!(
            c,
            Cmd::Open
                | Cmd::ShareFile
                | Cmd::Resume
                | Cmd::Stop
                | Cmd::Remove
                | Cmd::RemoveWithFiles
        )
    };
    let mut out: Vec<MenuEntry<Cmd>> = Vec::new();
    for e in entries {
        match e {
            MenuEntry::Item(_, ref c, on, _) if !on || on_bar(c) => {}
            MenuEntry::Radio(_, _, false, _) => {}
            MenuEntry::Sub(label, on, children) => {
                let children = trim_overflow(children);
                if on && !children.is_empty() {
                    out.push(MenuEntry::Sub(label, on, children));
                }
            }
            MenuEntry::Sep => {
                if !matches!(out.last(), None | Some(MenuEntry::Sep)) {
                    out.push(MenuEntry::Sep);
                }
            }
            e => out.push(e),
        }
    }
    while matches!(out.last(), Some(MenuEntry::Sep)) {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2481: the last download deleted, Undo still offered: the list reads as empty, as the
    /// first start's ("No downloads yet"), not as an empty category's.
    #[test]
    fn a_download_waiting_for_undo_leaves_the_list_empty() {
        let url = "http://files.test/1/a.zip".parse().unwrap();
        let item = Item::new(1, url, PathBuf::from("a.zip"), Category::Compressed);
        let mut app = crate::app::start_disk_tests::app_with(vec![item]);
        assert!(app.has_downloads());
        app.phone_trash = Some(Trash {
            ids: vec![1],
            files: false,
        });
        assert!(!app.has_downloads());
        app.phone_trash = None;
        assert!(app.has_downloads(), "restored by Undo");
    }

    #[test]
    fn empty_trash_removes_deleted_video_from_items() {
        let url = "http://files.test/1/video.mp4".parse().unwrap();
        let mut item = Item::new(1, url, PathBuf::from("video.mp4"), Category::Video);
        item.status = Status::Complete;
        let mut app = crate::app::start_disk_tests::app_with(vec![item]);
        app.phone_remove(vec![1], false);
        assert!(app.in_trash(1));
        assert_eq!(app.items.len(), 1);
        app.phone_empty_trash();
        assert!(!app.in_trash(1));
        assert!(app.items.is_empty());
        assert!(app.dirty);
    }

    /// Leaving the screen with Undo still offered: the delete goes for good and its snackbar
    /// with it; with no delete waiting, nothing changes.
    #[test]
    fn leaving_the_screen_ends_a_delete_waiting_on_undo() {
        let url = "http://files.test/1/video.mp4".parse().unwrap();
        let mut item = Item::new(1, url, PathBuf::from("video.mp4"), Category::Video);
        item.status = Status::Complete;
        let mut app = crate::app::start_disk_tests::app_with(vec![item]);
        app.phone_leave();
        assert_eq!(app.items.len(), 1, "nothing was waiting");
        app.phone_remove(vec![1], false);
        assert!(app.phone_snack.is_some(), "Undo offered");
        app.phone_leave();
        assert!(app.items.is_empty(), "deleted for good");
        assert!(app.phone_snack.is_none(), "its Undo gone with it");
        assert!(!app.in_trash(1));
        assert!(app.dirty, "the list is saved");
    }
}

#[cfg(test)]
mod sign_in_tests {
    use super::*;

    #[test]
    fn a_saved_challenge_reopens_for_the_same_file_without_saving_its_password() {
        let url = url::Url::parse("https://files.example:8443/folder/report.txt?part=1").unwrap();
        let mut item = Item::new(
            7,
            url.clone(),
            PathBuf::from("report.txt"),
            Category::General,
        );
        item.status = Status::Error;
        item.http_unauthorized = true;
        item.login = Some(("demo".into(), "test-only-password".into()));
        let ask = SignIn::new(&item);
        assert!(ask.applies_to(&item));
        assert!(ask.form.fields[1].secret && ask.form.fields[1].text.is_empty());
        assert_eq!(
            ask.form.note,
            crate::i18n::ltr("https://files.example:8443")
        );
        let data = serde_json::to_string(&item).unwrap();
        assert!(!data.contains("test-only-password"));
        let mut restored: Item = serde_json::from_str(&data).unwrap();
        assert!(restored.login.is_none() && ask.applies_to(&restored));
        restored.url = url.join("another-file.txt").unwrap();
        assert!(!ask.applies_to(&restored));
        item.status = Status::Complete;
        assert!(!ask.applies_to(&item));
        item.status = Status::Error;
        item.http_unauthorized = false;
        assert!(!ask.applies_to(&item));
    }
}
