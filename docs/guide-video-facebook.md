# How do I download a video from Facebook?

[← Back to docs index](README.md)

Point at the video in your browser and click MDM's **Download video** button over it, then pick a quality. The button passes your Facebook sign-in on, so videos only your friends or a group can see work too. Without the extension, copy the video's link and paste it into **Tasks → Download video from a page**.

## With the button over the video

1. Open Facebook in your browser, with MDM's extension added ([Catch downloads from your browser](guide-catch-browser-downloads.md)).
2. Point at the video: MDM's **Download video** button appears over it. In your feed, the button finds the post the video belongs to by itself.
3. Click it and choose a quality, or **Audio** for the sound only.
4. MDM downloads it like any file.

If the button turns amber and says **Open the post to download it**, the feed didn't say which post the video belongs to: click the post's date, or open the video on its own page, and use the button there.

## Facebook Stories

Open the individual story in your signed-in browser and pause it so it stays on the screen.
Click **Download video** over the player. The extension looks for that story's own MP4
or its DASH or HLS stream.
If you opened the story from the tray, the extension may request the same story page again
to find the file. If Facebook only supplies a video ID, MDM tries the video's watch page.
Pasting a `/stories/…` address into MDM doesn't use the extension's lookup.

Facebook can leave an earlier story in the address bar. The button first matches the MP4
the player loaded against the paused video (duration, size and tracks), so the story on
screen is the one sent. What the page itself says about the story in the address is used only
when it names the player's own video or its file is as long as the video in the player.
If two files match, or nothing can be tied to the player, the button shows a warning instead
of guessing: let the story play for a moment, pause it and click again.

Some stories play as separate picture and sound tracks. Then the button sends the video's
own page (`facebook.com/watch/?v=…`, the video the player's picture track belongs to), and
MDM joins both tracks into one file.

When a story shares a reel and the story file is unavailable, the button can follow the
story's own reel link, including **View reel on Instagram**. MDM offers the full reel,
which may be longer than the preview in the story. Check the title, choose a quality
and click **Download now**.

If the story changes during the lookup, pause the one you want and click again.
Expired stories, photos and stories without an identifiable video may have no download.

## With the video's link

1. Copy the video's own link: open the video or the post on its own page and copy the address. A reel's (`facebook.com/reel/...`), a video's (`facebook.com/watch/?v=...`) and a post's own address work; your feed's address doesn't.
2. In MDM, choose **Tasks → Download video from a page**, paste it into **Page address** and click **Look up**.
3. Pick a quality and click **Download Now**.

A video that isn't public needs your sign-in with a pasted link: choose your browser in **Options → Sites Logins → Cookies for video sites** (Firefox on Windows), or **From a file** with a `cookies.txt` you exported from your browser. See [How do I download a video that needs me signed in?](guide-video-signed-in.md)

## A lower quality than in your browser? {#lower-quality}

MDM lists the qualities Facebook gives for the video. To a viewer who isn't signed in (a pasted link with **Cookies for video sites** off), a site may give fewer or lower qualities, or none. Use the button over the video, which passes your sign-in, or set **Cookies for video sites** (your browser, or **From a file**), and look it up again. If the higher quality still isn't listed, Facebook isn't giving it to programs, and MDM can't get it. More in [The quality is lower than in the browser](guide-video-sites.md#lower-quality).

## Still failing?

Update yt-dlp: **Download video from a page → Helpers... → Check for updates**. Facebook changes its pages often, and a newer yt-dlp follows it. See [Which sites can MDM download videos from, and why does one fail?](guide-video-sites.md#fails)

Download only videos you have the right to.

## Next steps

- [How do I download a video from Instagram? →](guide-video-instagram.md)
- [How do I choose a video's quality, MKV or only the sound? →](guide-video-quality-format.md)
- [All how-to guides →](how-to.md)
