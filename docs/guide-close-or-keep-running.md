# Why doesn't MDM close when I click X?

[← Back to docs index](README.md)

Closing the main window hides MDM in the notification area (the tray, near the clock), so downloads, queues and schedules carry on. To quit, choose **Tasks → Exit**, or right-click MDM's icon in the notification area and choose **Exit**. To make the X button quit MDM, untick **Keep running when closing the window** in **Options → General**.

## Quit MDM

- **Tasks → Exit** in the main window.
- Or right-click MDM's icon in the notification area and choose **Exit**. The icon may be behind the **^** of hidden icons.
- On macOS, press **Cmd+Q**.

## Make the X button quit

1. Open **Downloads → Options** (or **Options** on the toolbar). The **General** page opens.
2. Untick **Keep running when closing the window**.
3. Click **OK**.

![Options, General, with Keep running when closing the window and Minimize to the notification area ringed](images/help/howto-close-keep-running.webp)
*1 untick to make X quit MDM, 2 untick to minimize to the taskbar instead of the tray.*

Closing the window now quits MDM, and its downloads stop. Start them again later and they go on from where they stopped, when the server allows it.

## Bring the window back

- Double-click MDM's icon in the notification area (Windows).
- Or click it once: a small panel shows what is downloading, with **Open Mister Download Manager** at its bottom.
- Or start MDM again from the Start menu.

## Minimize to the taskbar instead of the tray

**Minimize to the notification area**, on by default, makes the Minimize button hide MDM in the notification area too. Untick it in **Options → General** to keep the minimized window on the taskbar.

When there is no icon for MDM in the notification area at all, the window minimizes to the taskbar instead, so it stays reachable. On Windows, the line under the download list then says **No icon in the notification area**. MDM keeps offering its icon to Windows, and a window you closed moves to the notification area once the icon is there. If it doesn't come, restart Windows Explorer in Task Manager, or sign out of Windows and in again. On Linux desktops without a tray, closing the window quits MDM.

## Keep MDM running without an icon

Untick **Show the icon in the notification area** in **Options → General**, or **View → Tray icon**. Closing the window then keeps MDM running with no icon at all, while **Keep running when closing the window** is on. Start MDM again to bring its window back, or choose **Tasks → Exit** to quit. See [Hide MDM's tray icon](options-general.md#tray-icon).

## Hide only one download's window

A download's progress window has its own **Hide to the notification area** button, left of Minimize in its title bar. Double-click the download in the list to bring it back.

## Next steps

- [The tray icon and mini mode →](getting-started.md#the-tray-icon)
- [How do I stop MDM from starting with Windows? →](guide-start-with-windows.md)
- [How do I make MDM shut down the computer when downloads finish? →](guide-shut-down-when-done.md)
- [All how-to guides →](how-to.md)
