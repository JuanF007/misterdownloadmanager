# How do I stop MDM from catching downloads from a site?

[← Back to docs index](README.md)

Add the site to **Options → File types → Don't start downloading automatically from the following sites**, or switch on **Never take downloads from** the site in the browser add-on's popup. Its downloads then stay with the browser. You can also leave out one file type, one browser, or a single click (hold the key chosen in **Options → General → Keys...**, **Alt** by default), or turn the browser integration off altogether.

## Leave one site to the browser for good

1. Open **Downloads → Options** (or **Options** on the toolbar) and go to the **File types** page.
2. In **Don't start downloading automatically from the following sites**, add the site's name, for example `example.com`. Separate several names with spaces.
3. Click **OK**.

A name covers the site's subdomains too: `example.com` covers `www.example.com` and `dl.example.com`. It also covers the files its pages link to on another server, such as a download server. `*` matches anything, as in `*.example.*`.

![Options, File types, with the box of sites MDM leaves to the browser ringed](images/help/howto-catch-sites.webp)
*Add the site to this box, separated by spaces, then OK.*

To leave one address alone rather than a whole site, click **Edit list ...** under **Don't start downloading automatically from the following addresses:** on the same page, and add the address there.

The add-on does the same as the sites box in one click: click MDM's button on the browser's toolbar, open the **This page** tab, and switch on **Never take downloads from** the site. It puts the site in that box for you; switching it off takes it out again.

## Leave one site to the browser for now

At the top of the add-on's popup, **Pause on** the site sends that site's downloads to the browser's own download manager until you close the browser, or until you click it again. MDM's button shows **II** on that site's tabs while it is paused. Use it for a site that lets only browsers through.

## Leave one file type to the browser

On the same **File types** page, **Automatically start downloading the following file types** lists the types MDM takes. Remove the type you want the browser to keep, for example `PDF`, and click **OK**. **Default** puts the original list back.

To take every file that has an extension, put a single `*` in the box instead.

![Options, File types, with the list of file types MDM takes ringed](images/help/howto-catch-types.webp)
*Remove a type from this list to leave it to the browser.*

A PDF, a song or a video that the browser would open itself also goes to MDM when its type is on the list. To leave those to the browser, untick **Also take files the browser would open** in **Options → General → Keys...**.

## Leave small files to the browser

On the **File types** page, **Don't take files smaller than (KB, 0 = any size):** leaves files under that size to the browser, when their size is known. 0, the default, takes files of any size.

## Leave one download to the browser

Hold the key chosen in **Options → General → Keys...** (**Alt**, or **Option** on a Mac, by default) while you click the link. The browser opens or downloads it as it would without MDM, and MDM leaves it alone.

## Leave one browser alone

1. Open **Options** and stay on the **General** page.
2. Under **Capture downloads from the following browsers**, untick the browser MDM should leave alone.
3. Click **OK**.

## Turn browser integration off

On the **General** page, untick **Use advanced browser integration** and click **OK**. Every download then stays in the browser, and the download button over videos goes away too. Tick it again to bring it all back.

In one browser only, the add-on's popup has **Settings → Take downloads from this browser**: off, every download stays with that browser until you turn it on again.

![Options, General, with Use advanced browser integration and the list of browsers ringed](images/help/howto-catch-general.webp)
*Untick Use advanced browser integration to keep every download in the browser, or untick one browser below it.*

## Stop MDM from offering links you copy

When you copy a link to a file, MDM offers to download it. To stop that, untick **Offer to download links copied to the clipboard** on the **General** page of **Options**, and click **OK**.

## Next steps

- [How do I stop MDM from catching magnet links? →](guide-stop-magnet-links.md)
- [How do I hide the Download video button? →](guide-hide-video-button.md)
- [Browser integration in detail →](browser-integration.md)
- [All how-to guides →](how-to.md)
