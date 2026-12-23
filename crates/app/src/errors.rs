//! Why a download failed, in the interface language (every visible text goes through the
//! catalog; D-019). The engine's own English (`Display`) stays for the command line and the
//! event log. Every engine error is named here, so a new one can't reach the list untranslated.
//! Data inside a message (status codes, paths, sizes) goes in as isolates (crate::i18n::fmt).

use mdm_engine::{CertProblem, CertRefusal, Error, NetKind, Refusal};

use crate::i18n::{fmt, ltr, t};

/// The sentence the list, the progress window and Properties show for `e`.
pub fn describe(e: &Error) -> String {
    match e {
        Error::Http(h) => http(h),
        Error::Status(s) => fmt(
            t("the server answered {status}"),
            &[("status", &ltr(&s.to_string()))],
        ),
        // i18n: why a download failed: the site's bot check (Cloudflare) lets browsers through, not programs. {key}: the key held while clicking the link (Alt by default), which leaves the download to the browser
        Error::BotCheck => fmt(
            t("this site lets only browsers through; {key}+click the link"),
            &[(
                "key",
                crate::settings::bypass_key_label(&crate::settings::bypass_key()),
            )],
        ),
        Error::Throttled(s, _) => fmt(
            t("the server is busy ({status}); try again later"),
            &[("status", &ltr(&s.to_string()))],
        ),
        Error::BadRange(what) => fmt(
            t("the server sent an unexpected part of the file ({detail})"),
            &[("detail", &ltr(what))],
        ),
        Error::ShortBody => t("the connection closed before the part was complete").to_owned(),
        Error::FileChanged => t("the file changed on the server").to_owned(),
        Error::NoRanges => {
            t("the server can't send parts of the file, so it can't be resumed").to_owned()
        }
        Error::BadState(what) => fmt(t("cannot resume: {detail}"), &[("detail", &ltr(what))]),
        Error::Io(io) => fmt(
            t("disk error: {error}"),
            &[("error", &os_text(&io.to_string()))],
        ),
        Error::NoSpace { needed, free } => fmt(
            t("not enough disk space: {needed} needed, {free} free"),
            &[
                ("needed", &crate::model::size(*needed)),
                ("free", &crate::model::size(*free)),
            ],
        ),
        Error::DiskFull => t("the disk is full").to_owned(),
        Error::TooBigForDrive { size, file_system } => fmt(
            t("{size} is too big for this {file_system} drive (files up to 4 GB)"),
            &[
                ("size", &crate::model::size(*size)),
                ("file_system", &ltr(file_system)),
            ],
        ),
        Error::Cancelled => t("cancelled").to_owned(),
        Error::Adapter(e) => adapter(e),
        Error::InUse(path) => fmt(
            t("already being downloaded: {path}"),
            &[("path", &ltr(&path.display().to_string()))],
        ),
        Error::DestinationUnavailable(path) => fmt(
            t("the folder {path} is not available (drive removed or network share offline?)"),
            &[("path", &ltr(&path.display().to_string()))],
        ),
        Error::DriveGone => t("the drive or network share is no longer available").to_owned(),
        Error::PathTooLong(path) => path_too_long(path),
        // i18n: why a download failed (#701): a file host answered with its own web page (a countdown before the link, a captcha, a sign-in) where the file was expected. The browser gets past it; MDM's browser extension then hands the real file back to MDM
        Error::GotWebPage => t(
            "the site sent a web page instead of the file (a waiting page, a captcha or a sign-in): open the link in your browser, finish there, and the download comes back to MDM",
        )
        .to_owned(),
        Error::NotTheFile { size, sent } => fmt(
            // i18n: why a download failed (#1460): the browser's own download of the link was a file of {size} (such as 117.65 MB), but when MDM asked the server for it, it sent only {sent} (such as 4.65 KB): an error or a notice, not the file. Some links work only once, or only in the browser. {key}: the key held while clicking the link (Alt by default), which leaves the download to the browser
            t(
                "the server sent only {sent} where the browser's file is {size} (a link that works once, or only in the browser): {key}+click the link to let the browser download it",
            ),
            &[
                ("sent", &crate::model::size(*sent)),
                ("size", &crate::model::size(*size)),
                (
                    "key",
                    crate::settings::bypass_key_label(&crate::settings::bypass_key()),
                ),
            ],
        ),
        Error::RangesUnavailable => t("the server did not send the requested part").to_owned(),
        Error::LinkExpired => {
            t("the download link has expired (refresh the download address)").to_owned()
        }
        Error::SlowConnection => {
            t("much slower than the other connections; reconnecting").to_owned()
        }
        Error::ChecksumMismatch(algorithm) => fmt(
            t("the file's {algorithm} checksum doesn't match (the data is kept; redownload it)"),
            &[("algorithm", &ltr(algorithm))],
        ),
        Error::Undecodable { coding, .. } => fmt(
            // i18n: why a download failed (#2643): the server sent the file compressed for the way ({coding} is the compression's name, such as gzip, left as is) and what arrived doesn't uncompress: it was damaged or cut short on the way
            t("the server sent the file compressed ({coding}) and it doesn't uncompress: it arrived damaged (download it again)"),
            &[("coding", &ltr(coding))],
        ),
        Error::FtpReply { code, text } => fmt(
            // i18n: {code} is the FTP server's reply number (such as 550), {reply} the words it sent with it (left as sent)
            t("the FTP server answered {code} {reply}"),
            &[("code", &ltr(&code.to_string())), ("reply", &ltr(text))],
        ),
        Error::Refused(r) => refusal(r),
        Error::Zip(p) => zip_problem(p),
        Error::NoCertificates => {
            // i18n: a download's error on a computer (a minimal Linux) without the certificates that secure connections check servers with; "ca-certificates" is the package's name, left as is
            t("this computer has no certificates to check the server with: install the ca-certificates package, then try again").to_owned()
        }
        Error::Certificate(refusal) => certificate(refusal),
        Error::Net { kind, cause } => {
            let what = match kind {
                NetKind::Connect => t("cannot connect to the server"),
                NetKind::Timeout => t("the server did not answer in time"),
                NetKind::Lost => t("the connection was lost while receiving data"),
                // i18n: an FTPS (or other TLS) connection could not be secured
                NetKind::Tls => t("the secure connection failed"),
            };
            let cause = os_text(cause);
            if cause.is_empty() {
                what.to_owned()
            } else {
                fmt(
                    t("{problem} ({cause})"),
                    &[("problem", what), ("cause", &cause)],
                )
            }
        }
    }
}

/// Why a file can't be taken out of a ZIP on its server (#1775), or the ZIP's files can't be
/// listed there, with what to do instead: the whole archive downloads as any file does.
pub fn zip_problem(p: &mdm_engine::remotezip::Problem) -> String {
    use mdm_engine::remotezip::Problem as P;
    match p {
        // i18n: Zip preview (#1775): the server doesn't send parts of a file (HTTP ranges), so MDM can't fetch only some files from inside a ZIP; the whole archive still downloads
        P::NoRanges => t("the server can't send parts of the ZIP, so its files can't be downloaded one by one: download the whole archive").to_owned(),
        // i18n: Zip preview (#1775): the address isn't a ZIP archive whose list of files MDM can read on the server
        P::NotZip => t("this isn't a ZIP archive MDM can look inside on the server: download the whole file").to_owned(),
        // i18n: Zip preview (#1775): a ZIP split over several files (volumes): its files can't be fetched one by one
        P::Spanned => t("this ZIP is split over several files, so its files can't be downloaded one by one: download every part").to_owned(),
        // i18n: Zip preview (#1775): the ZIP's list of files (its table of contents) is larger than MDM reads from a server
        P::TooBig => t("this ZIP's list of files is too large to read from the server: download the whole archive").to_owned(),
        // i18n: Zip preview (#1775): the ZIP's list of files (its table of contents) doesn't add up
        P::Damaged(_) => t("this ZIP's list of files is damaged: download the whole archive").to_owned(),
        // i18n: why a file taken out of a ZIP on its server failed (#1775): its bytes aren't what the ZIP's list of files says (its size or its CRC-32 checksum)
        P::Mismatch(_) => t("the file in the ZIP doesn't match the ZIP's list of files (its size or checksum): download the whole archive").to_owned(),
        // i18n: why a file can't be taken out of a ZIP on its server (#1775): it is encrypted (password-protected) in the ZIP
        P::Encrypted => t("this file is encrypted in the ZIP: download the whole archive and open it with its password").to_owned(),
        P::Method(m) => fmt(
            // i18n: why a file can't be taken out of a ZIP on its server (#1775): it is compressed with a method MDM doesn't unpack there; {method} is the method's name (BZIP2, LZMA, Deflate64…)
            t("this file is packed in a way MDM can't unpack from the server ({method}): download the whole archive"),
            &[("method", &ltr(&mdm_engine::remotezip::method_name(*m)))],
        ),
        // i18n: why a file can't be taken out of a ZIP on its server (#1775): the ZIP no longer holds it
        P::Missing => t("this file is no longer in the ZIP on the server").to_owned(),
        // i18n: why a file can't be taken out of a ZIP on its server (#1775): the ZIP was replaced on the server after its files were listed; Zip preview is the window that lists them
        P::Changed => t("the ZIP changed on the server since its files were listed: open its Zip preview again").to_owned(),
    }
}
/// Why a download's path is too long (#1102), with the limit that is passed here: Windows'
/// 259 characters a path while its long paths are off, else a name's 255 (characters on Windows,
/// bytes on Linux and macOS). The files saved beside it while it downloads count: a part file, a
/// video's streams and yt-dlp's own.
fn path_too_long(path: &std::path::Path) -> String {
    let limits = mdm_engine::naming::Limits::here();
    let path = ltr(&path.display().to_string());
    if cfg!(windows) && !mdm_engine::naming::long_paths() {
        return fmt(
            // i18n: why a download failed (#1102): the folder and file name together are longer than Windows allows ({limit} characters, 259), counting the temporary files saved beside the file while it downloads (their names are longer). {path} = the path
            t(
                "the path is too long for Windows: at most {limit} characters with the files saved while it downloads. Choose a shorter file name or folder ({path})",
            ),
            &[("limit", &ltr(&limits.path.to_string())), ("path", &path)],
        );
    }
    let limit = ltr(&limits.name.to_string());
    if limits.bytes {
        fmt(
            // i18n: why a download failed on Linux or macOS (#1102): the file name is longer than the system allows ({limit} bytes, 255; a letter can take several bytes), counting the temporary files saved beside the file while it downloads. {path} = the path
            t(
                "the file name is too long: at most {limit} bytes with the files saved while it downloads. Choose a shorter name ({path})",
            ),
            &[("limit", &limit), ("path", &path)],
        )
    } else {
        fmt(
            // i18n: why a download failed (#1102): the file name is longer than Windows allows ({limit} characters, 255), counting the temporary files saved beside the file while it downloads. {path} = the path
            t(
                "the file name is too long: at most {limit} characters with the files saved while it downloads. Choose a shorter name ({path})",
            ),
            &[("limit", &limit), ("path", &path)],
        )
    }
}

/// Why the server's certificate was refused (#762, #1964), in words a user can act on.
pub fn certificate(refusal: &CertRefusal) -> String {
    if let Some(info) = &refusal.info {
        match refusal.problem {
            CertProblem::Expired => {
                if let Some(date) = &info.expired_since {
                    // i18n: why a download failed: the site's security certificate expired on {date} (YYYY-MM-DD)
                    return crate::i18n::fmt(
                        t(
                            "the site's security certificate expired on {date}, so MDM can't be sure it's the real site (your browser warns about it too)",
                        ),
                        &[("date", date)],
                    );
                }
            }
            CertProblem::Untrusted if info.self_signed => {
                // i18n: why a download failed: the site's security certificate is self-signed
                return t(
                    "the site's security certificate is self-signed, so MDM can't be sure it's the real site (your browser warns about it too)",
                )
                .to_owned();
            }
            _ => {}
        }
    }
    match refusal.problem {
        // i18n: why a download failed: the site's security certificate (what proves a secure, HTTPS, site is the one it says) is past its end date. Browsers warn about the same site
        CertProblem::Expired => t(
            "the site's security certificate has expired, so MDM can't be sure it's the real site (your browser warns about it too)",
        ),
        // i18n: why a download failed: the site's security certificate's validity hasn't begun; usually this computer's date or time is wrong
        CertProblem::NotYetValid => t(
            "the site's security certificate isn't valid yet: check this computer's date and time",
        ),
        // i18n: why a download failed: the site's security certificate was signed by the site itself or by an issuer this computer doesn't trust. Browsers warn about the same site
        CertProblem::Untrusted => t(
            "the site's security certificate isn't trusted (it's self-signed or from an unknown issuer), so MDM can't be sure it's the real site (your browser warns about it too)",
        ),
        // i18n: why a download failed: the site's security certificate was made for other site names than the one in the address
        CertProblem::WrongName => t(
            "the site's security certificate is for another site name, so MDM can't be sure it's the real site (your browser warns about it too)",
        ),
        CertProblem::Revoked => {
            // i18n: why a download failed: the issuer of the site's security certificate took it back
            t("the site's security certificate was revoked by its issuer, so MDM won't trust it")
        }
        // i18n: why a download failed: the site's security certificate is made for other uses than a website (its "extended key usage" leaves out web servers)
        CertProblem::NotForWebsites => t(
            "the site's security certificate isn't made for websites, so MDM can't be sure it's the real site",
        ),
        // i18n: why a download failed: the site's security certificate was refused for another reason (a bad signature, a broken certificate)
        CertProblem::Other => t(
            "the site's security certificate was refused, so MDM can't be sure it's the real site",
        ),
    }
    .to_owned()
}

/// A site's refusal to give the file (Google Drive, #34), with what to do about it.
/// A debrid service's refusal (#44), `{service}` its name ("Real-Debrid").
pub fn service(service: &str, fault: &mdm_engine::ServiceFault) -> String {
    use mdm_engine::ServiceFault as F;
    let text = match fault {
        // i18n: a download's error through a debrid account (Real-Debrid…): its sign-in no longer works
        F::SignIn => t("{service}: sign in again (Options → Accounts)"),
        // i18n: a debrid service's error: it wants the user to allow this computer (it sent an email)
        F::NeedsApproval => t("{service} asks you to allow this computer first: see its email"),
        // i18n: a debrid service's error: the account is locked, banned or not activated
        F::AccountBlocked => t("{service}: the account is locked or not activated"),
        // i18n: a debrid service's error: the account has no premium (or it ended)
        F::NotPremium => t("{service}: this needs a premium account"),
        // i18n: a debrid service's error: it can't reach the file's host now; MDM retries later
        F::HostDown => {
            t("{service} can't reach this file host right now; MDM will try again later")
        }
        // i18n: a debrid service's error: the account's limit (traffic) for this host is used up
        F::LimitReached => t("{service}: your limit for this file host is used up for now"),
        // i18n: a debrid service's error: too many downloads at once through the account
        F::TooManyActive => {
            t("{service}: too many downloads at once through your account; MDM will try again")
        }
        // i18n: a debrid service's error: it refuses this computer's address (a VPN or a server address)
        F::IpRefused => t("{service} refuses this connection (a VPN or server address?)"),
        // i18n: a debrid service's error: the file is gone from its host
        F::FileUnavailable => t("{service}: the file is gone or unavailable on the file host"),
        // i18n: a debrid service's error: it won't give this file (not allowed)
        F::FileRefused => t("{service} won't give this file"),
        // i18n: a debrid service's error: the file has a password
        F::PasswordNeeded => t("{service}: this file is password-protected"),
        // i18n: a debrid service's error: too many requests; MDM waits and retries
        F::TooManyRequests(_) => t("{service} asks to slow down; MDM will try again in a minute"),
        // i18n: a debrid service's error: it isn't answering
        F::ServiceDown => t("{service} is not responding; try again later"),
        // i18n: a debrid service's error: it can't get the torrent sent to it (nobody shares it any more, or its magnet link can't be read)
        F::TorrentUnavailable => {
            t("{service} can't get this torrent: nobody shares it, or its link can't be read")
        }
        F::UnsafeName(name) => {
            return fmt(
                // i18n: a torrent through a debrid service: one of its files has a name that would be written outside its folder; nothing was written. {name} the file's name as the service gave it
                t("A file of this torrent can't be saved safely: {name}"),
                &[("name", &ltr(name))],
            );
        }
        F::ChosenFileMissing(path) => {
            return fmt(
                // i18n: a torrent through a debrid service: a file ticked in Add torrent isn't among the files the service has, so nothing was downloaded (rather than every file); {service} its name, {file} the file's path in the torrent
                t(
                    "{service} doesn't list {file}, chosen in Add torrent: nothing was downloaded. Add the torrent again with all its files, or without this one",
                ),
                &[("service", service), ("file", &crate::i18n::isolate(path))],
            );
        }
        F::Other(message) => {
            return fmt(
                // i18n: a debrid service's error in its own words (English); {service} its name
                t("{service}: {message}"),
                &[("service", service), ("message", &ltr(message))],
            );
        }
    };
    fmt(text, &[("service", service)])
}

fn refusal(r: &Refusal) -> String {
    match r {
        Refusal::Drive { message } => fmt(
            // i18n: a download's error; {message} = Google Drive's own explanation, in the language Google chose (often: too many people downloaded the file lately)
            t(
                "Google Drive won't give this file now: {message} (signing in to Google in your browser often helps; otherwise, try again later)",
            ),
            &[("message", &ltr(message))],
        ),
        Refusal::SignIn => {
            // i18n: a download's error: a Google Drive file that isn't shared with everyone
            t("this Google Drive file needs you to sign in: sign in to Google in your browser, then download it from there")
                .to_owned()
        }
        Refusal::NoAccess => {
            // i18n: a download's error: the signed-in Google account may not download this Drive file
            t("your Google account has no access to this file, or its owner turned off downloading")
                .to_owned()
        }
        Refusal::Folder => {
            // i18n: a download's error: the address is a Google Drive folder, which isn't one file
            t("this is a Google Drive folder, not a file").to_owned()
        }
        Refusal::NeedsBrowser { site } => fmt(
            // i18n: a download's error: the address is a site's web page that needs a browser, not the file; {site} = the site's name (gofile)
            t(
                "this {site} link is a web page, not the file: open it in your browser and download from there",
            ),
            &[("site", &ltr(site))],
        ),
        Refusal::Expired { site } => fmt(
            // i18n: a download's error: a file-sending site's link leads to nothing any more (the transfer expired or its sender deleted it); {site} = the site's name (WeTransfer)
            t("this {site} link has expired or was deleted: ask whoever sent it for a new one"),
            &[("site", &ltr(site))],
        ),
        Refusal::NotTaken { site } => fmt(
            // i18n: a download's error: a video site kept answering MDM's request for the file with its download page again; {site} = the site's name (LuluStream)
            t("{site} didn't give the file this time: try again in a moment"),
            &[("site", &ltr(site))],
        ),
        Refusal::Service { service, fault } => self::service(service, fault),
    }
}

/// Why a torrent couldn't be listed or added, in the interface language. librqbit's own errors
/// (`Engine`) come in its English.
pub fn torrent(e: &mdm_torrent::TorrentError) -> String {
    use mdm_torrent::TorrentError as E;
    match e {
        E::NotATorrent => t("this is not a magnet link or a .torrent file").to_owned(),
        E::BadPieces => {
            // i18n: error when opening a .torrent file whose piece size or list of pieces doesn't fit its files (damaged, or made wrong); it isn't added
            t("this .torrent file is damaged: its pieces don't match its files").to_owned()
        }
        E::MetadataTimeout => t("no peer sent the torrent's file list in time").to_owned(),
        E::Unknown => t("this torrent is not in the list").to_owned(),
        // i18n: error when adding a torrent; {name} = a file's path inside the torrent
        E::UnsafeName(u) => fmt(
            t("this torrent has a file name that isn't safe to write, so it wasn't added: {name}"),
            &[("name", &ltr(&u.path))],
        ),
        E::Engine(text) => text.clone(),
    }
}

/// Why the chosen network adapter (#35) didn't let a connection open, in the interface language.
pub fn adapter(e: &mdm_engine::NetError) -> String {
    use mdm_engine::NetError as N;
    match e {
        N::Down { label } => fmt(
            // i18n: an error: the network adapter chosen in Options (a VPN's, usually) is off or gone; {adapter} its name
            t("the network adapter {adapter} is not connected"),
            &[("adapter", label)],
        ),
        N::Family { label, ip } => fmt(
            // i18n: an error: the server's address is IPv6 (or IPv4) and the chosen network adapter has none of that kind; {ip} the address, {adapter} the adapter's name
            t(
                "{ip} can't be reached through {adapter}: it has no address of that kind (IPv4 or IPv6)",
            ),
            &[("ip", &ltr(&ip.to_string())), ("adapter", label)],
        ),
        N::Unbound { label } => fmt(
            // i18n: an error: a server on this computer redirected the download to the internet, which would not go through the chosen network adapter; {adapter} its name
            t(
                "a server on this computer sent the download elsewhere, which would not go through {adapter}",
            ),
            &[("adapter", label)],
        ),
        N::NotSupported { label, what } => fmt(
            // i18n: an error: {what} (e.g. "ftps://", "Video pages (yt-dlp)") can't be held to the chosen network adapter yet, so it isn't sent; {adapter} its name
            t("{what} can't go through a chosen network adapter ({adapter}) yet"),
            &[("what", &ltr(what)), ("adapter", label)],
        ),
    }
}

/// Why yt-dlp or ffmpeg couldn't be installed, in the interface language (mdm-tools words its
/// errors in English, for the command line). File and build names stay as they are.
pub fn tools(e: &mdm_tools::Error) -> String {
    use mdm_tools::Error as E;
    // ffmpeg's list says it is the list that couldn't be fetched, then the server and why.
    if !matches!(e, E::FfmpegList(_) | E::MesaList(_) | E::YtDlpList(_))
        && let Some((host, fault)) = e.network()
    {
        return reach(&host, fault, cause_of(e).as_deref());
    }
    match e {
        E::Http(e) => http(e),
        // i18n: error installing yt-dlp or ffmpeg; {error} = the system's reason
        E::Io(e) => fmt(
            t("its files could not be written: {error}"),
            &[("error", &e.to_string())],
        ),
        E::BadSignature => {
            t("the release's checksum list is not signed by its publisher's key").to_owned()
        }
        E::BadChecksum => t("the downloaded program doesn't match its signed checksum").to_owned(),
        // i18n: error installing yt-dlp or ffmpeg; {what} = what its release lacks (a file name, or e.g. "LGPL Windows build")
        E::Missing(what) => fmt(t("the release has no {what}"), &[("what", &ltr(what))]),
        // i18n: error installing yt-dlp or ffmpeg; {detail} = the technical detail, in English
        E::BadRelease(detail) => fmt(
            t("its release information is not as expected: {detail}"),
            &[("detail", detail)],
        ),
        E::Download { error, .. } => describe(error),
        E::Adapter(e) => adapter(e),
        // i18n: error: a program chosen as yt-dlp or ffmpeg didn't answer as one; {name} = yt-dlp or ffmpeg
        E::NotTheProgram(name) => fmt(t("this program isn't {name}"), &[("name", name)]),
        E::TooOld {
            name,
            version,
            oldest,
        } => fmt(
            // i18n: error: a program chosen as a helper is too old; {name} = gallery-dl, {version} = its version, {oldest} = the oldest one MDM can use
            t("{name} {version} is too old: MDM needs {oldest} or newer"),
            &[("name", name), ("version", version), ("oldest", oldest)],
        ),
        E::Busy(name) => fmt(
            // i18n: error: a helper (yt-dlp, ffmpeg, gallery-dl, Node.js) is being downloaded already, by MDM's automatic update or another copy of MDM; {name} = its name
            t("{name} is being downloaded already: try again in a moment"),
            &[("name", name)],
        ),
        E::FfmpegList(why) => ffmpeg_list(why),
        E::MesaList(why) => mesa_list(why),
        E::YtDlpList(why) => ytdlp_list(why),
        // i18n: error: the Google Play version of MDM downloads no helper program (yt-dlp, ffmpeg...); they come with the app and are updated with it
        E::Frozen => {
            t("this version's helpers come with the app and are updated with it").to_owned()
        }
    }
}

/// Why MDM's list of the software renderers it checked (Mesa's llvmpipe, #476) let none in, in
/// the interface language.
fn mesa_list(why: &mdm_tools::ffmpeg::ListError) -> String {
    use mdm_tools::ffmpeg::ListError as L;
    match why {
        L::Unavailable(e) => fmt(
            // i18n: error installing Mesa's software renderer (it draws MDM's windows where there is no graphics card): MDM installs only builds named in a list it publishes, signed with its key, and that list couldn't be downloaded; {error} = why
            t("MDM's list of checked software renderers could not be downloaded: {error}"),
            &[("error", &tools(e))],
        ),
        L::Unsigned => t(
            // i18n: error installing Mesa's software renderer: the list of builds MDM accepts doesn't carry MDM's own signature
            "MDM's list of checked software renderers isn't signed by MDM's key, so nothing was installed",
        )
        .to_owned(),
        L::Older { .. } => t(
            // i18n: error installing Mesa's software renderer: the list of builds MDM accepts is older than one this copy of MDM already used (it never goes back to an older list)
            "MDM's list of checked software renderers is older than one already used, so nothing was installed",
        )
        .to_owned(),
        L::Unreadable(detail) => fmt(
            // i18n: error installing Mesa's software renderer: the list of builds MDM accepts couldn't be read; {detail} = the technical detail, in English
            t("MDM's list of checked software renderers can't be read ({detail})"),
            &[("detail", detail)],
        ),
        L::NoBuild(_) => t(
            // i18n: error installing Mesa's software renderer: the list of builds MDM accepts has none for this computer's system and processor
            "MDM's list of checked software renderers has none for this computer",
        )
        .to_owned(),
        L::NotListed => t(
            // i18n: error installing Mesa's software renderer: a file downloaded isn't the one named in the list of builds MDM accepts (its checksum differs), so it was thrown away
            "the downloaded software renderer isn't the build MDM's list of checked builds names, so it wasn't installed",
        )
        .to_owned(),
    }
}

/// Why MDM's list of the yt-dlp builds for Windows 7 it checked (Windows 7's build of MDM,
/// mdm_tools' `win7`) let none in, in the interface language.
fn ytdlp_list(why: &mdm_tools::ffmpeg::ListError) -> String {
    use mdm_tools::ffmpeg::ListError as L;
    match why {
        L::Unavailable(e) => fmt(
            // i18n: error installing yt-dlp on Windows 7: MDM installs only the Windows 7 builds named in a list it publishes, signed with its key, and that list couldn't be downloaded; {error} = why
            t("MDM's list of checked yt-dlp builds could not be downloaded: {error}"),
            &[("error", &tools(e))],
        ),
        L::Unsigned => t(
            // i18n: error installing yt-dlp on Windows 7: the list of builds MDM accepts doesn't carry MDM's own signature
            "MDM's list of checked yt-dlp builds isn't signed by MDM's key, so yt-dlp wasn't installed",
        )
        .to_owned(),
        L::Older { .. } => t(
            // i18n: error installing yt-dlp on Windows 7: the list of builds MDM accepts is older than one this copy of MDM already used (it never goes back to an older list)
            "MDM's list of checked yt-dlp builds is older than one already used, so yt-dlp wasn't installed",
        )
        .to_owned(),
        L::Unreadable(detail) => fmt(
            // i18n: error installing yt-dlp on Windows 7: the list of builds MDM accepts couldn't be read; {detail} = the technical detail, in English
            t("MDM's list of checked yt-dlp builds can't be read ({detail})"),
            &[("detail", detail)],
        ),
        L::NoBuild(_) => t(
            // i18n: error installing yt-dlp on Windows 7: the list of builds MDM accepts has none for this computer's processor
            "MDM's list of checked yt-dlp builds has none for this computer",
        )
        .to_owned(),
        L::NotListed => t(
            // i18n: error installing yt-dlp on Windows 7: a file downloaded isn't the one named in the list of builds MDM accepts (its checksum differs), so it was thrown away
            "the downloaded yt-dlp isn't the build MDM's list of checked builds names, so it wasn't installed",
        )
        .to_owned(),
    }
}

/// Why MDM's list of the ffmpeg builds it checked let none in, in the interface language.
fn ffmpeg_list(why: &mdm_tools::ffmpeg::ListError) -> String {
    use mdm_tools::ffmpeg::ListError as L;
    match why {
        L::Unavailable(e) => fmt(
            // i18n: error installing ffmpeg: MDM installs only builds named in a list it publishes, signed with its key, and that list couldn't be downloaded; {error} = why
            t("MDM's list of checked ffmpeg builds could not be downloaded: {error}"),
            &[("error", &tools(e))],
        ),
        L::Unsigned => t(
            // i18n: error installing ffmpeg: the list of builds MDM accepts doesn't carry MDM's own signature
            "MDM's list of checked ffmpeg builds isn't signed by MDM's key, so ffmpeg wasn't installed",
        )
        .to_owned(),
        L::Older { .. } => t(
            // i18n: error installing ffmpeg: the list of builds MDM accepts is older than one this copy of MDM already used (it never goes back to an older list)
            "MDM's list of checked ffmpeg builds is older than one already used, so ffmpeg wasn't installed",
        )
        .to_owned(),
        L::Unreadable(detail) => fmt(
            // i18n: error installing ffmpeg: the list of builds MDM accepts couldn't be read; {detail} = the technical detail, in English
            t("MDM's list of checked ffmpeg builds can't be read ({detail})"),
            &[("detail", detail)],
        ),
        // i18n: error installing ffmpeg: the list of builds MDM accepts has none for this computer's system and processor
        L::NoBuild(_) => t("MDM's list of checked ffmpeg builds has none for this computer").to_owned(),
        L::NotListed => t(
            // i18n: error installing ffmpeg: the file downloaded isn't the build named in the list of builds MDM accepts (its checksum differs), so it was thrown away
            "the downloaded ffmpeg isn't the build MDM's list of checked builds names, so it wasn't installed",
        )
        .to_owned(),
    }
}

/// Why a helper's server (`host`) couldn't be reached, by the kind of failure (#816): a failed
/// connection through the proxy set in Options is that proxy's. `cause`: the system's words,
/// kept for a failure of no known kind.
fn reach(host: &str, fault: mdm_engine::fault::Fault, cause: Option<&str>) -> String {
    use mdm_engine::fault::Fault as F;
    if connecting(fault)
        && let Some(proxy) = own_proxy()
    {
        return fmt(
            // i18n: a helper (yt-dlp, ffmpeg) couldn't be downloaded: the proxy set in Options ({proxy}, its address) didn't let MDM connect
            t("could not connect through the proxy {proxy}"),
            &[("proxy", &ltr(&proxy))],
        );
    }
    let text = match fault {
        // i18n: a helper (yt-dlp, ffmpeg) couldn't be downloaded: its server's name ({host}, such as api.github.com) wasn't found
        F::NoSuchHost => t("{host} could not be found: no connection, or a network that blocks it"),
        // i18n: a helper (yt-dlp, ffmpeg) couldn't be downloaded: its server ({host}) or something on the way refused the connection
        F::Refused => t("{host} refused the connection: a firewall, or a network that blocks it"),
        // i18n: a helper (yt-dlp, ffmpeg) couldn't be downloaded: the connection to its server ({host}) was cut as it opened
        F::Reset => t("the connection to {host} was cut: a firewall, or a network that blocks it"),
        // i18n: a helper (yt-dlp, ffmpeg) couldn't be downloaded: there is no way to its server ({host}); the network may be down
        F::Unreachable => t("{host} could not be reached: check the connection"),
        // i18n: a helper (yt-dlp, ffmpeg) couldn't be downloaded: its server ({host}) didn't answer in time
        F::TimedOut => t("{host} did not answer in time"),
        // i18n: a helper (yt-dlp, ffmpeg) couldn't be downloaded: the secure connection to its server ({host}) failed, usually because an antivirus or a proxy reads secure (HTTPS) connections with a certificate of its own
        F::Secure => t(
            "the secure connection to {host} failed: an antivirus's web filter or a proxy may be reading HTTPS",
        ),
        // i18n: a helper (yt-dlp, ffmpeg) couldn't be downloaded: its server ({host}, such as api.github.com) turned the request away ({status}, such as "403 Forbidden"), usually for too many requests from the same network
        F::Status(403 | 429) => {
            t("{host} refused the request ({status}): too many requests from your network for now")
        }
        // i18n: a helper (yt-dlp, ffmpeg) couldn't be downloaded: its server ({host}) answered with an HTTP error ({status}, such as "404 Not Found")
        F::Status(_) => t("{host} answered {status}"),
        // i18n: a helper (yt-dlp, ffmpeg) couldn't be downloaded: the connection to its server ({host}) closed before all of it came
        F::CutShort => t("the download from {host} was cut short"),
        F::Other => match cause {
            Some(cause) => {
                return fmt(
                    // i18n: a helper (yt-dlp, ffmpeg) couldn't be downloaded: its server ({host}) couldn't be reached, for the system's reason {cause}
                    t("could not reach {host} ({cause})"),
                    &[("host", &ltr(host)), ("cause", cause)],
                );
            }
            // i18n: a helper (yt-dlp, ffmpeg) couldn't be downloaded: its server ({host}) couldn't be reached
            None => t("could not reach {host}"),
        },
    };
    let status = match fault {
        F::Status(code) => {
            reqwest::StatusCode::from_u16(code).map_or_else(|_| code.to_string(), |s| s.to_string())
        }
        _ => String::new(),
    };
    fmt(text, &[("host", &ltr(host)), ("status", &ltr(&status))])
}

/// Whether `fault` is a connection that didn't open (through a proxy, the proxy's).
fn connecting(fault: mdm_engine::fault::Fault) -> bool {
    use mdm_engine::fault::Fault as F;
    matches!(
        fault,
        F::NoSuchHost | F::Refused | F::Reset | F::Unreachable | F::TimedOut
    )
}

/// The address (`host:port`) of the proxy Options → Proxy / Socks sets by hand for secure
/// connections, which the helpers' all are.
fn own_proxy() -> Option<String> {
    match crate::settings::own_net().proxy {
        mdm_engine::Proxy::Manual {
            url, https: true, ..
        } => {
            let u = url::Url::parse(&url).ok()?;
            let host = u.host_str()?;
            Some(match u.port_or_known_default() {
                Some(port) => format!("{host}:{port}"),
                None => host.to_owned(),
            })
        }
        _ => None,
    }
}

/// The system's words for a network failure of `e` (its deepest cause), without an address.
fn cause_of(e: &mdm_tools::Error) -> Option<String> {
    let mdm_tools::Error::Http(e) = e else {
        return None;
    };
    let mut cause = None;
    let mut source = std::error::Error::source(e);
    while let Some(s) = source {
        cause = Some(s.to_string());
        source = s.source();
    }
    cause
        .map(|c| os_text(&c))
        .filter(|c| !c.is_empty() && !c.contains("://"))
}

/// What to do when helper `name` (yt-dlp, ffmpeg, gallery-dl) couldn't be downloaded (#816), for
/// why; None when its message says it all (a disk's error, a release not as expected).
pub fn tools_advice(e: &mdm_tools::Error, name: &str) -> Option<String> {
    use mdm_engine::fault::Fault as F;
    use mdm_tools::ffmpeg::ListError;
    let fault = match e {
        mdm_tools::Error::BadChecksum => F::CutShort,
        // ffmpeg's list: what the failure to fetch it calls for, else another try later.
        mdm_tools::Error::FfmpegList(ListError::Unavailable(e))
        | mdm_tools::Error::MesaList(ListError::Unavailable(e))
        | mdm_tools::Error::YtDlpList(ListError::Unavailable(e)) => return tools_advice(e, name),
        mdm_tools::Error::FfmpegList(_)
        | mdm_tools::Error::MesaList(_)
        | mdm_tools::Error::YtDlpList(_) => F::CutShort,
        _ => e.network()?.1,
    };
    let text = match fault {
        // i18n: what to do when the proxy set in Options didn't let a helper's download connect; {proxy} = the Options tab Proxy / Socks; {name} = yt-dlp, ffmpeg or gallery-dl; {helpers} and {other} = the buttons Helpers and Use another program
        f if connecting(f) && own_proxy().is_some() => t(
            "Check the proxy in Options → {proxy}, or download {name} yourself and choose it in {helpers} → {other}.",
        ),
        // i18n: what to do when a helper couldn't be downloaded because its server limits requests; {name} = yt-dlp, ffmpeg or gallery-dl; {helpers} and {other} = the buttons Helpers and Use another program
        F::Status(403 | 429) => t(
            "Try again in an hour, or download {name} yourself and choose it in {helpers} → {other}.",
        ),
        // i18n: what to do when a helper's download failed on the way; {name} = yt-dlp, ffmpeg or gallery-dl; {helpers} and {other} = the buttons Helpers and Use another program
        F::Status(_) | F::CutShort => {
            t("Try again later, or download {name} yourself and choose it in {helpers} → {other}.")
        }
        // i18n: what to do when a helper's server couldn't be reached; {proxy} = the Options tab Proxy / Socks; {name} = yt-dlp, ffmpeg or gallery-dl; {helpers} and {other} = the buttons Helpers and Use another program
        _ => t(
            "If you use a proxy, set it in Options → {proxy}. Or download {name} yourself and choose it in {helpers} → {other}.",
        ),
    };
    let label = |s: &str| t(s).trim_end_matches(['.', '…']).to_owned();
    Some(fmt(
        text,
        &[
            ("name", name),
            ("proxy", &label("Proxy / Socks")),
            ("helpers", &label("Helpers...")),
            ("other", &label("Use another program...")),
        ],
    ))
}

/// [`tools`], then [`tools_advice`] when there is some: one text for a window that has room for
/// it (or shows it whole on hover).
pub fn tools_and_advice(e: &mdm_tools::Error, name: &str) -> String {
    let problem = tools(e);
    match tools_advice(e, name) {
        Some(advice) => fmt(
            // i18n: why a helper couldn't be downloaded ({problem}), then what to do about it ({advice}, whole sentences)
            t("{problem}. {advice}"),
            &[("problem", &problem), ("advice", &advice)],
        ),
        None => problem,
    }
}

/// A network error in words a user can act on: the server it was asking (#2730: after a
/// redirect, not the address the window shows; its name only, never a path or query), what
/// happened, and the system's own description of the cause (Windows words it in its display
/// language). The engine reads the error once for both its words and these
/// (`mdm_engine::fault::http_failure`).
fn http(e: &reqwest::Error) -> String {
    use mdm_engine::fault::HttpWhat as W;
    let f = mdm_engine::fault::http_failure(e);
    let what = match f.host.as_deref() {
        Some(host) => {
            let text = match f.what {
                // i18n: a download failed: its server ({host}, such as cdn.example.com or 192.168.1.5:8080) didn't answer in time
                W::TimedOut => t("{host} did not answer in time"),
                // i18n: a download failed: its server's name ({host}, such as cdn.example.com) has no address (not found by the DNS)
                W::NoSuchHost => t("{host} could not be found"),
                // i18n: a download failed: its server ({host}) or something on the way refused the connection
                W::Refused => t("{host} refused the connection"),
                // i18n: a download failed: the connection to its server ({host}) was reset (cut by the server or something on the way) before the answer came
                W::Reset => t("the connection to {host} was reset"),
                // i18n: a download failed: there is no way to its server ({host}); the network may be down
                W::Unreachable => t("{host} could not be reached"),
                // i18n: a download failed: the connection to its server ({host}) broke while the file was arriving
                W::Lost => t("the connection to {host} was lost while receiving data"),
                // i18n: a download failed: the secure (HTTPS) connection to its server ({host}) failed
                W::Secure => t("the secure connection to {host} failed"),
                // i18n: a download failed: MDM couldn't open a connection to its server ({host})
                W::CannotConnect => t("cannot connect to {host}"),
                W::Redirects => t("too many redirects"),
                // i18n: a download failed: the connection to its server ({host}) failed, for the reason in brackets after it
                W::Other => t("the connection to {host} failed"),
            };
            fmt(text, &[("host", &ltr(host))])
        }
        // No address in the error (none of the engine's requests): its words without one.
        None => match f.what {
            W::TimedOut => t("the server did not answer in time"),
            W::Lost => t("the connection was lost while receiving data"),
            W::Redirects => t("too many redirects"),
            W::Other => t("network error"),
            _ => t("cannot connect to the server"),
        }
        .to_owned(),
    };
    match f.cause.map(|c| os_text(&c)) {
        Some(c) if !c.is_empty() => fmt(
            t("{problem} ({cause})"),
            &[("problem", &what), ("cause", &c)],
        ),
        _ => what,
    }
}

/// An OS message without its "(os error N)" tail and final period.
fn os_text(s: &str) -> String {
    const TAIL: &str = " (os error "; // not translated: Rust's own wording, parsed
    let s = match s.rfind(TAIL) {
        Some(i) if s.ends_with(')') => &s[..i],
        _ => s,
    };
    s.trim().trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2730: a download's network failure names its server and what happened, in the words
    /// the list, the download's window and Properties show; never the path or query.
    #[test]
    fn a_network_failure_names_its_server() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        // Nothing listens on port 1.
        let e = rt
            .block_on(reqwest::get("http://127.0.0.1:1/file.bin?token=secret"))
            .unwrap_err();
        let text = describe(&Error::from(e));
        assert!(
            text.starts_with("127.0.0.1:1 refused the connection"),
            "{text}"
        );
        assert!(
            !text.contains("token")
                && !text.contains("file.bin")
                && !text.contains("network error"),
            "{text}"
        );
    }

    #[test]
    fn messages_carry_their_data() {
        assert!(describe(&Error::Status(reqwest::StatusCode::NOT_FOUND)).contains("404"));
        let quota = Error::Refused(Refusal::Drive {
            message: "Too many users".into(),
        });
        assert!(describe(&quota).contains("Too many users"));
        // #1460: both sizes, the server's answer's and the browser's file's.
        let short = describe(&Error::NotTheFile {
            size: 123_365_000,
            sent: 4_762,
        });
        assert!(short.contains("117.65 MB") && short.contains("4.65 KB"));
        assert_eq!(
            os_text("Access is denied. (os error 5)"),
            "Access is denied"
        );
    }

    /// #1102: a path too long says so, with this system's limit and the path.
    #[test]
    fn a_path_too_long_says_the_limit() {
        let path = std::path::PathBuf::from(format!("{}.mp4", "v".repeat(250)));
        let said = describe(&Error::PathTooLong(path));
        let limit = if cfg!(windows) { "259" } else { "255" };
        assert!(said.contains(limit), "{said}");
        assert!(said.contains(&"v".repeat(250)), "{said}");
    }

    /// #762: a refused certificate says it is the certificate, and what is wrong with it.
    #[test]
    fn a_refused_certificate_is_named() {
        use mdm_engine::CertProblem as P;
        let all = [
            P::Expired,
            P::NotYetValid,
            P::Untrusted,
            P::WrongName,
            P::Revoked,
            P::NotForWebsites,
            P::Other,
        ];
        let said: Vec<String> = all
            .iter()
            .map(|p| describe(&Error::Certificate((*p).into())))
            .collect();
        for (p, s) in all.iter().zip(&said) {
            assert!(s.contains("certificate"), "{p:?}: {s}");
        }
        assert!(said[0].contains("expired"));
        assert!(said[2].contains("self-signed"));
        assert!(said[3].contains("another site name"));
        assert!(said[5].contains("isn't made for websites"));
        let distinct: std::collections::HashSet<_> = said.iter().collect();
        assert_eq!(distinct.len(), all.len());

        let expired = describe(&Error::Certificate(CertRefusal {
            problem: P::Expired,
            info: Some(Box::new(mdm_engine::CertInfo {
                host: "nas.local".into(),
                port: 8443,
                sha256: "ab".repeat(32),
                problem: P::Expired,
                expired_since: Some("2021-05-25".into()),
                self_signed: false,
                issuer: None,
                subject_cn: None,
                san: Vec::new(),
                not_before: None,
                not_after: Some("2021-05-25".into()),
            })),
        }));
        assert!(expired.contains("2021-05-25"));

        let self_signed = describe(&Error::Certificate(CertRefusal {
            problem: P::Untrusted,
            info: Some(Box::new(mdm_engine::CertInfo {
                host: "nas.local".into(),
                port: 8443,
                sha256: "cd".repeat(32),
                problem: P::Untrusted,
                expired_since: None,
                self_signed: true,
                issuer: None,
                subject_cn: None,
                san: Vec::new(),
                not_before: None,
                not_after: None,
            })),
        }));
        assert!(self_signed.contains("self-signed"));
    }

    /// #816: a helper that couldn't be downloaded names the server and why, and says what to do.
    #[test]
    fn a_helper_failure_names_its_server() {
        let e = mdm_tools::Error::Download {
            host: "api.github.com".into(),
            error: Error::Status(reqwest::StatusCode::FORBIDDEN),
        };
        let text = tools(&e);
        assert!(
            text.contains("api.github.com") && text.contains("403"),
            "{text}"
        );
        let advice = tools_advice(&e, "yt-dlp").unwrap();
        assert!(
            advice.contains("yt-dlp") && advice.contains("Use another program"),
            "{advice}"
        );
        let cut = mdm_tools::Error::Download {
            host: "github.com".into(),
            error: Error::ShortBody,
        };
        assert!(tools(&cut).contains("cut short"));
        let disk = mdm_tools::Error::Io(std::io::Error::other("full"));
        assert!(tools_advice(&disk, "yt-dlp").is_none());
    }

    /// Windows 7's yt-dlp, refused by MDM's list: each refusal says the list (or the build) is
    /// why, and what to do; one that couldn't be fetched names the server and why.
    #[test]
    fn windows_7_ytdlp_refused_by_its_list_says_why() {
        use mdm_tools::ffmpeg::ListError as L;
        let list = |why| mdm_tools::Error::YtDlpList(why);
        let gone = list(L::Unavailable(Box::new(mdm_tools::Error::Download {
            host: "github.com".into(),
            error: Error::Status(reqwest::StatusCode::NOT_FOUND),
        })));
        let text = tools(&gone);
        assert!(
            text.starts_with("MDM's list of checked yt-dlp builds could not be downloaded")
                && text.contains("github.com")
                && text.contains("404"),
            "the list's download failure isn't worded as expected"
        );
        for (why, says) in [
            (L::Unsigned, "isn't signed by MDM's key"),
            (
                L::Older { got: 4, seen: 5 },
                "is older than one already used",
            ),
            (L::Unreadable("x".into()), "can't be read (x)"),
            (
                L::NoBuild("windows7 x86".into()),
                "has none for this computer",
            ),
            (L::NotListed, "the downloaded yt-dlp isn't the build"),
        ] {
            let e = list(why);
            // Fixed words in the failure message: the error's own text never goes to a log.
            assert!(tools(&e).contains(says), "{says:?} isn't said");
            let advice = tools_advice(&e, "yt-dlp").unwrap();
            assert!(
                advice.contains("Use another program"),
                "the advice for {says:?} doesn't offer another program"
            );
        }
    }

    /// ffmpeg's list of checked builds: each refusal says the list (or the build) is why, and
    /// what to do; one that couldn't be fetched names the server and why, as any helper's does.
    #[test]
    fn ffmpeg_refused_by_its_list_says_why() {
        use mdm_tools::ffmpeg::ListError as L;
        let list = |why| mdm_tools::Error::FfmpegList(why);
        let gone = list(L::Unavailable(Box::new(mdm_tools::Error::Download {
            host: "github.com".into(),
            error: Error::Status(reqwest::StatusCode::NOT_FOUND),
        })));
        let text = tools(&gone);
        assert!(
            text.starts_with("MDM's list of checked ffmpeg builds could not be downloaded")
                && text.contains("github.com")
                && text.contains("404"),
            "the list's download failure isn't worded as expected"
        );
        assert!(tools_advice(&gone, "ffmpeg").unwrap().contains("ffmpeg"));
        for (why, says) in [
            (L::Unsigned, "isn't signed by MDM's key"),
            (
                L::Older { got: 4, seen: 5 },
                "is older than one already used",
            ),
            (L::Unreadable("x".into()), "can't be read (x)"),
            (
                L::NoBuild("windows x86".into()),
                "has none for this computer",
            ),
            (L::NotListed, "the downloaded ffmpeg isn't the build"),
        ] {
            let e = list(why);
            // Fixed words in the failure message: the error's own text never goes to a log.
            assert!(tools(&e).contains(says), "{says:?} isn't said");
            let advice = tools_advice(&e, "ffmpeg").unwrap();
            assert!(
                advice.contains("Use another program"),
                "no advice for {says:?}"
            );
        }
    }
}
