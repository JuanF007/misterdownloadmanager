# The browser on Android

MDM for Android has its own web browser: tap **Browser** in the bottom bar. Pages open in tabs,
what they download goes straight to MDM's downloads, and ads and trackers are blocked from the
start.

## Browsing

- Type an address or a search in the bar at the top and press **Go**. Searches go to
  Google to begin with, and a new tab opens Google's page; choose another search engine in the
  browser's **Settings**.
- **Back**, **Forward**, **Reload** (or **Stop** while a page loads), the **tabs** and the
  **menu** are at the bottom, where your thumb is. The system's Back gesture closes what is open
  over the page first, then goes back a page, then leaves the browser.
- The lock before the address says the page came over a secure connection; an open lock, that it
  didn't. A site whose certificate isn't valid isn't shown. Tap the lock for the connection's
  details: whether it is secure, and the site's certificate (who it was issued to and by, its
  dates, its SHA-256 fingerprint), the connection's protocol, and the whole certificate chain;
  for a certificate that isn't valid, what is wrong with it.
- The menu: **New tab**, **New private tab**, **Home**, **Share**, **Find in page**,
  **Desktop site** (asks the site for its computer version), **Open in another app**,
  **Copy address**, **Add to MDM** (the page's address in **Add link**), **History**,
  **Downloads** (back to MDM's list) and **Settings**.
- Press and hold a link or a picture to open it in a new or a private tab, copy or share its
  address, or download it with MDM.
- A page can't send you into another app by itself: links to apps (and a site's "open in the app"
  pages, such as TikTok's) only go when you tap them; otherwise you stay on the page, or go to
  the link's own web page when it has one. A site's "open in the app" page that a redirect just
  took you to, and that has no web page to offer, sends you back to the page you were on.
- MDM can be your phone's browser: in Android's **Settings → Apps → Default apps → Browser app**,
  choose Mister Download Manager, and links you tap in other apps open in it.

## Tabs and private tabs

The tabs button shows how many tabs are open; tap it for the tab switcher, as a grid of pages or
a list (the button at the top switches). **Private** shows the private tabs. A private tab keeps
nothing in the history, and on phones whose WebView supports it (most phones with an up-to-date
Android System WebView) its cookies and site data are its own, forgotten when the last private
tab closes. Downloads from a private tab aren't kept in MDM's list once they finish (as with a
desktop browser's private window).

Tabs you aren't looking at keep their place: after a while they let their page go to save
memory, and load it again when you come back to them.

## Downloads and videos

When a page starts a download, MDM shows its file name and size; tap **Download** and it goes to
MDM's downloads with the page's cookies, so files behind a sign-in download too, under their real
name, and keep going in the background. **Show** in the message that follows opens MDM's list.

When a page plays a video, a **Video found** button appears over it: tap it for MDM's
**Download video** window, to choose its quality.

## Click'n'Load

Many link sites have a **Click'n'Load** button that sends all their links to a download manager at
once. MDM's browser can take them, on the phone alone, with no computer in between. It comes in
the version after 0.6.1.

Turn on **Settings → Link grabber → Accept Click'n'Load in MDM's browser** (off by default), then
open the site in MDM's browser and tap its button. A page that was open already must be reloaded
first.

- **The first time a site sends links, MDM asks**, and names the site: **Allow** (from now on its
  links go straight to Link grabber), **Block** (they never do) or **Not now** (these links are
  dropped, and MDM asks again next time). A site opened in a private tab is asked about every
  time, and the answer isn't kept.
- **Nothing is downloaded by itself.** The links open in Link grabber, in the site's package and
  with its archive password. Tick what you want, then tap **Start** or **Add to queue**. Until
  then no request leaves for them. Closing Link grabber goes back to the page.
- **The same limits as on the computer**: 500 links and 256 KB at a time, 10 times a minute for
  one site; links to the phone itself or to your own network are left out. A site brings MDM in
  front once a minute at most: after that a message says its links wait in Link grabber, with
  **Show**.
- **Only in MDM's own browser.** Android stops an app soon after you leave it, so a button in
  another browser would find MDM asleep. MDM opens no port on your phone.
- **MDM doesn't say it is JDownloader.** Some sites check for that program before they show their
  button or send their links, and say it isn't installed. MDM doesn't answer that check, on a
  phone or on a computer: use the site's plain links there.
- The Google Play version of MDM doesn't have Click'n'Load.
- It needs an up-to-date **Android System WebView**; most phones update it by themselves.

## YouTube and the Google Play version

The Google Play version of MDM doesn't download from YouTube: on YouTube its browser shows no
video button and offers no download.

## Ad and tracker blocking

Blocking is on from the start. The shield beside the address shows how many ads and trackers
were blocked on the page. Tap it to see the counts, or to turn blocking off for that site (MDM
remembers it, and the shield is struck out there). To turn blocking off everywhere, open the
browser's **Settings** and switch off **Block ads and trackers**.

MDM blocks with the EasyList and EasyPrivacy lists (easylist.to), downloaded the first time the
browser opens and brought up to date every four days; **Update block lists** in Settings does it
now. The blocker is Brave's adblock-rust. It also hides the empty boxes ads leave in a page.

## Settings

Open them from the browser's menu, or from MDM's **Settings → Browser**:

- **Block ads and trackers**, and **Update block lists**;
- **Search engine**: Google, DuckDuckGo, Startpage, Brave Search, Mojeek, Qwant, Ecosia or Bing;
- **Home page**: the search engine's page, or an address of your own;
- **Clear history**, and **Clear cookies and site data** (signs you out of sites).

The browser sends no usage statistics, refuses third-party cookies and gives pages no access to
your location, camera or microphone.
