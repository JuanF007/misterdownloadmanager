# What does "this site lets only browsers through; &lt;key&gt;+click the link" mean?

[← Back to docs index](README.md)

The site's bot check (Cloudflare's, for one) turned MDM away, even after MDM asked again the way your browser connects, with your browser's cookies for that site. Hold the key MDM names in the error (**Alt**, or **Option** on a Mac, by default) and click the link in the browser: the browser opens it, runs the site's check, and keeps the download that comes after it. The key is chosen in **Options → General → Keys...**. For a site where this happens every time, switch on **Pause on** the site in the add-on's popup.

## Download it now

1. Go back to the page with the link in your browser.
2. Hold the key MDM names (**Alt**, or **Option** on a Mac, by default; chosen in **Options → General → Keys...**) and click the link.
3. The browser opens it in the tab and runs the site's check there ("Just a moment...", sometimes a box to tick).
4. The browser then downloads the file itself. MDM leaves that download alone for a minute after your click.

## Every time on this site

- For now: click MDM's button on the browser's toolbar and switch on **Pause on** the site, at the top of the popup. Its downloads go to the browser's own download manager until you close the browser.
- For good: switch on **Never take downloads from** the site on the popup's **This page** tab, or add the site to **Options → File types → Don't start downloading automatically from the following sites** (see [How do I stop MDM from catching downloads from a site?](guide-stop-catching-downloads.md)).
- Or try **Always connect the way a browser does** for the site, in **Options → Connection → Site rules...**: MDM then connects the way a browser does from the first request. A site whose check needs a click in a browser still refuses it.

## "The site sent a web page instead of the file"

A different message: the link led to the site's own page, such as a countdown, a captcha, a **Download** button to press, or a sign-in. MDM never saves that page as your file. Click **Open in browser** in the download's progress window (or open the link yourself), finish there, and when the browser starts the real download, MDM's add-on hands it to MDM.

## Next steps

- [A download says Error: every reason →](troubleshooting.md#a-download-says-error)
- [Keys to force or prevent capture →](browser-integration.md#keys-to-force-or-prevent-capture)
- [Why doesn't MDM catch my downloads? →](guide-mdm-not-catching-downloads.md)
- [All how-to guides →](how-to.md)
