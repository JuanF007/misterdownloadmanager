//! Which edition of MDM this build is: the one place that says what differs between them.
//!
//! The Android app comes in two (android/app/build.gradle.kts, its `editions`): `full`, on
//! GitHub and F-Droid, with everything the desktop has; and `play`, for Google Play, built with
//! the `play` feature. Play's rules shape that one: no downloads from YouTube (its terms of
//! service, which Play enforces), and no updating itself or its helper programs from outside
//! Play: its yt-dlp, Python, ffmpeg and QuickJS are the APK's, frozen at build time and updated
//! only with the app (`mdm_tools::freeze_helpers`). Every other build is the full one.
//!
//! Code that differs by edition asks here, never `cfg!(feature = "play")` itself, so the next
//! difference is one more line here. One is also a `cfg` (`self_update`, build.rs): the full
//! edition's updater on Android, whose code and texts the Play edition doesn't carry at all.

/// The Google Play edition ([`self`]).
pub const PLAY: bool = cfg!(feature = "play");

/// Whether MDM may update itself, or its helper programs, from outside the store it came from.
pub const SELF_UPDATE: bool = !PLAY;

/// Whether MDM looks for its new versions by itself (Help → Check for updates' automatic check,
/// which offers the desktop's installers; on Android the full edition's own updater,
/// android/selfupdate.rs). Never in the Play edition ([`SELF_UPDATE`]).
pub const UPDATE_CHECK: bool = SELF_UPDATE;

/// Whether the phone's browser takes a page's Click'n'Load links (Settings → Link grabber, off
/// until turned on). Not in the Play edition: the link sites that offer the button are mostly ones
/// Play's rules on other people's work would hold against the app that serves them.
pub const CLICK_N_LOAD: bool = !PLAY;

/// This build's edition, as the remote control tells a paired MDM (#2141): a computer sending
/// the Play edition a YouTube download hands over its file instead.
pub const EDITION: mdm_remote::Edition = if PLAY {
    mdm_remote::Edition::Play
} else {
    mdm_remote::Edition::Full
};

/// The site of `address` when this edition doesn't download from it: None for every address in
/// the full edition. The sites are listed once, in the protocol both sides of Send to device
/// share (`mdm_remote::edition::PLAY_REFUSED`), so a sender's choice and this refusal agree.
fn refused_site(address: &str, play: bool) -> Option<String> {
    let edition = if play {
        mdm_remote::Edition::Play
    } else {
        mdm_remote::Edition::Full
    };
    edition.refuses(address)
}

/// Why this edition doesn't download `address`, in the interface's language, or None when it
/// does. Asked wherever an address comes in (shared, opened with MDM, copied, typed, a video
/// page looked up) and again when a download starts.
pub fn refused(address: &str) -> Option<String> {
    let site = refused_site(address, PLAY)?;
    Some(crate::i18n::fmt(
        // i18n: why the Google Play version of MDM doesn't download an address; {site} = the site ("youtube.com")
        crate::i18n::t(
            "This version of Mister Download Manager, from Google Play, doesn't download from {site}.",
        ),
        &[("site", &crate::i18n::ltr(&site))],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_play_edition_refuses_youtube_and_its_hosts_only() {
        for a in [
            "https://www.youtube.com/watch?v=x",
            "https://youtube.com/shorts/x",
            "https://m.youtube.com/watch?v=x",
            "https://music.youtube.com/watch?v=x",
            "https://youtu.be/x",
            "https://www.youtube-nocookie.com/embed/x",
            "https://rr3---sn-abc.googlevideo.com/videoplayback?x",
            "HTTPS://WWW.YOUTUBE.COM./watch",
        ] {
            assert!(refused_site(a, true).is_some(), "{a}");
            assert!(refused_site(a, false).is_none(), "{a}");
        }
        for a in [
            "https://example.com/a.zip",
            "https://notyoutube.com/a.zip",
            "https://youtube.com.example.net/a.zip",
            "https://example.com/?u=https://youtube.com/watch",
            "magnet:?xt=urn:btih:abc",
            "not an address",
        ] {
            assert!(refused_site(a, true).is_none(), "{a}");
        }
        assert_eq!(
            refused_site("https://www.youtube.com/watch", true).as_deref(),
            Some("youtube.com")
        );
    }
}
