---
name: Link grabber
title: Link grabber: download all links from a page, a folder, Drive, GitHub or a pasted list
headline: Every link on a page. Only the ones you tick.
line: A page's links gathered, sorted into packages and checked online, then the archives unpacked when they arrive.
lede: Link grabber collects many links at once, from the browser, a text file or the clipboard. It sorts them into packages, shows which ones are really there, and MDM can unpack the archives once they are downloaded.
description: Mister Download Manager's Link grabber lists every link on a page, in a folder, in a shared Google Drive folder or a GitHub release, checks them, sorts them into packages and unpacks the archives.
group: downloading
order: 70
since: 0.5
shot: images/help/link-grabber.webp
shot_alt: Link grabber listing the links of a page in packages, with their names, sizes and whether they are online
where: Tasks → Link grabber...
help: link-grabber.md
---

## Links from anywhere

Right-click a page in the browser for **Download all links with Mister Download Manager**, or
select part of it for **Download selected links with Mister Download Manager**. The page's referrer and cookies go with each
link. You can also import a text file or an `.ef2` export with **Tasks → Import**, drop a list on
the download list, or open **Tasks → Link grabber...** and paste any text with **Ctrl+V**: every
web address in it is added. Copied a list of links, or a forum post with links in it?
**Tasks → Add batch download from clipboard** (Ctrl+B) opens Link grabber with every http, ftp and
magnet link in the text, each once, ticked. A `thunder://`, `flashget://` or `qqdl://` link is
unwrapped to the address inside it.

A link that is already in your download list goes under **Already in the list**, unticked.

## A page's files, from Add URL

In **Add URL**, tick **Add the page's files instead of the page** and paste a web page's address:
MDM reads the page and lists the files it links to (not the page itself, not other pages) in Link
grabber, all ticked, in a package named after the page. Pick the ones you want with **Check all**
and **Uncheck all**, a click, **Shift**+click for a run of rows, **Ctrl**+click to add or drop one,
and **Space** to tick or untick the picked rows; only the ticked files become downloads. Add URL
stays open while the page is read; a page with no files, or an address that isn't a page, isn't
added, and Add URL says so. The box stays
as you left it. See [Link grabber](/help/link-grabber.html#where-links-come-from).

## Models, datasets and releases

Paste the address of a **Hugging Face** model or dataset, or of a folder in one, or of a **GitHub
release**, and Link grabber lists every file in it with its size and folder, unticked. Tick what
you need: it downloads as one group into a folder named after the address, with the repository's
folders kept, and each file is checked against the SHA-256 the site publishes. Gated models work
with your Hugging Face access token, saved in **Options → Sites Logins**. See
[Models, datasets and releases](/help/link-grabber.html#models-datasets-and-releases).

## Sorted into packages

The volumes of one split archive (`movie.part1.rar`, `movie.part2.rar` and so on) form one
package, the other links of a page another, and the rest go into **Various files**. Tick a
package to take all its links. Each package has its own folder, an archive password, and
**Extract when done**.

**Start** adds the ticked links to the **Main download queue** and starts it; **Add to queue**
adds them without starting.

## Checked before you download

As links arrive, MDM asks each server about its file, a few at a time. Each link then shows its
real name and size, and whether it is **Online**, **Offline (404)**, **Needs a login** or
**Busy, try later**. Offline links come unticked, so you don't queue what isn't there. Links to
web pages are hidden by default.

Some file hosts count a look-up as a download: turn the look-ups off in **Options → Archives**.

## Archives unpacked when they arrive

![Options on its Archives page: extracting archives when they are downloaded, and Link grabber's look-ups](images/help/options-archives.webp)
*Options → Archives: extract every archive, or only the packages that ask.*

MDM extracts ZIP (encrypted ones too), TAR, TAR.GZ, TAR.XZ, GZ and XZ itself. 7z and RAR need
7-Zip, a free program: RAR's own extraction code can't be part of a free program like MDM. When
7-Zip isn't installed, a window says so, with a button to get it.

A split archive is extracted once its last volume is in. Extraction is careful: a name that
would lead outside the folder is left out, an archive that would fill the disk stops first, and
an existing file is never overwritten. The archive itself goes to the Recycle Bin only when you
ask.

<!--@coming 0.6.0-->

## Whole folders

Give it an FTP folder or a web server's "Index of" page and it lists every file in it, keeping
the folder tree. See [Folders, Drive, GitHub and ZIPs](/features/pick-files.html).

## Click'n'Load

A link site's **Click'n'Load** button can send its links, with their archive password, to Link
grabber. It is off by default, works on this computer only and asks for each site.

On an Android phone, the version after 0.6.1 takes the button in [MDM's own
browser](/help/android-browser.html#clicknload): also off by default, and not in the Google Play
version.
