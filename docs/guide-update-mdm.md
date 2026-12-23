# How do I update MDM to the newest version?

[← Back to docs index](README.md)

Choose **Help → Check for updates...**. When a newer version is out, the window says what is new in it, and **Update now** downloads it, checks it, puts it in place and restarts MDM. Your list, settings and downloads stay as they are. **Check for updates at every start** in the same window lets MDM look by itself.

## Steps

1. In MDM's main window, choose **Help → Check for updates...**.
2. If a newer version is out, read what is new, and click **Update now**.
3. MDM downloads the new version, checks it, and restarts.

![Check for updates, here up to date, with Check for updates at every start ringed](images/help/howto-update.webp)
*Up to date here; when a newer version is out, this window shows Update now.*

On a computer, MDM installs an update only when it is signed by MDM's release key and the file matches; anything else is refused, and **Download** opens the [Releases](https://github.com/anefzaoui/misterdownloadmanager/releases) page instead.

## What Update now does, by how you installed MDM

| You installed | What Update now does |
|---|---|
| Windows, the setup | Runs the new setup without its windows. An installation for all users asks for the administrator's permission. |
| Windows, the portable or plain zip | Replaces the programs in their folder (a portable copy's `data` folder is kept). |
| Mac | Replaces the app in Applications. |
| Linux, the AppImage or the .tar.gz | Replaces the AppImage, or the programs in their folder. |
| Linux, the .deb or .rpm | Opens the checked package in your system's package installer, which asks for your password. |
| Android, the APK from GitHub (after 0.6.1) | Downloads the new APK, checks it and asks Android to install it; Android asks you to confirm ([more](android.md#update-it)). Google Play updates its own version. |
| Linux, another package manager's package | Nothing: the window says so, and your system's updates bring the new version. |

## Which version do I have?

**Help → About Mister Download Manager** shows it.

## "Too many requests from your network"

MDM asks GitHub for the newest version, and GitHub answers a limited number of such questions an hour for each internet address. On a network many people share, others can use them up; MDM then reads GitHub's release pages instead. If GitHub refuses those too, try again in an hour, or from another network.

## Updating the video helpers

yt-dlp, ffmpeg and the other helpers MDM downloads keep themselves up to date, apart from MDM: see [Why can't MDM download a YouTube video?](guide-youtube-video-fails.md#2-update-yt-dlp).

## Next steps

- [Updates, in detail →](troubleshooting.md#updates)
- [How do I move MDM to a new computer? →](guide-move-to-new-computer.md)
- [Releases and what changed →](https://github.com/anefzaoui/misterdownloadmanager/releases)
- [All how-to guides →](how-to.md)
