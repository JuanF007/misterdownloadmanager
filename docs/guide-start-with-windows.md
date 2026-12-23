# How do I stop MDM from starting with Windows?

[← Back to docs index](README.md)

Open **Options**, and on the **General** page untick **Launch Mister Download Manager on startup**, then click **OK**. MDM then starts only when you open it, or when the browser hands it a download. Tick it again to have MDM start, hidden in the notification area, each time you sign in.

## Steps

1. Open **Downloads → Options** (or **Options** on the toolbar). The **General** page opens.
2. Untick **Launch Mister Download Manager on startup** to stop it, or tick it to start MDM with Windows.
3. Click **OK**.

![Options, General, with Launch Mister Download Manager on startup ringed](images/help/howto-startup.webp)
*Ticked, MDM starts with Windows; unticked, only when you open it.*

## What it does when ticked

MDM starts when you sign in, in the notification area with its window hidden, and its downloads, queues and Scheduler run. Click its icon there, or start MDM again, to show the window. With [the icon turned off](options-general.md#tray-icon), nothing shows until you start MDM again.

It is off by default. On Linux and macOS, it starts MDM with your session the same way. In a portable copy, which writes nothing to the registry, the box is greyed.

## MDM still starts by itself

- The browser add-on starts MDM when you click a download link and MDM isn't running. To stop that, see [How do I stop MDM from catching downloads?](guide-stop-catching-downloads.md).
- A queue with a start time can wake the computer, and MDM has to be running for it: see [Queues and the Scheduler](queues-and-scheduler.md#wake-the-computer-to-run-a-queue).

## Next steps

- [Why doesn't MDM close when I click X? →](guide-close-or-keep-running.md)
- [Every General setting →](options.md#general)
- [All how-to guides →](how-to.md)
