## Turn protection on

Click the switch or **Turn on protection**, or press **Ctrl+Space**. Rei loads your filter lists and starts a local proxy. When you turn protection off, Rei keeps compiled rules in memory for up to five minutes. Turning protection back on reuses them if the lists and rules are still current and you added no temporary exceptions. The first start can ask permission to install a local certificate for HTTPS filtering.

Click **Turn off protection** to stop filtering. You can also drag the switch up to **ON** or down to **OFF**. Closing the window keeps the engine running if your desktop has a system tray. **Quit Rei** stops the proxy and exits both processes.

## A page broke. What did I block?

In **Recent requests**, the result appears beside each domain. Select **Blocked** above the rows to see recent blocks and **All** to clear the filter. In a narrow window, use the dropdown. Click a row to see details.

For older requests, select the blocked count above the list. Search the activity log for the site, open a request and check the matching list and rule. **Allow domain** adds an exception to Rules. Remove that line whenever you want to undo it.

For embedded players and demos, Rei ignores subscription rules based solely on the element type or its dimensions. Domain, URL and ad-specific rules still apply. A standalone `$generichide` exception keeps site-specific styles and skips generic ones. A standalone `$elemhide` exception skips both. Neither allows network requests. **Allowed** means Rei passed the request on. If the connection fails, use **Retry** inside the frame to reload just that player or demo.

You can change DNS servers, app routing, filter lists and rules while protection is on. DNS changes apply to new lookups and routing changes to new connections. Pause before changing ports, excluded hosts or certificates.

## Keyboard

* **Ctrl+K** opens the command menu. Type a few letters and press Enter.
* **Tab** opens the next page and **Shift+Tab** opens the previous page.
* **Ctrl+1** through **Ctrl+5** select the five pages.
* **Ctrl+Q** quits Rei.

## Pictures and motion

In **Settings**, turn on **Show custom picture**. Select **When on** or **When off** and pick a WebP, GIF or PNG. Choose the size and frame, then return to **Overview**. Keep the original files in place. Rei saves their locations.

To use the picture folder, choose **Open folder** and add files named **on.webp** and **off.webp**. GIF and PNG work too. Use the reset arrow beside a selected file to return to the folder image.

Turn off **Play animations** to freeze the picture. The train parks when protection is off. **Reduce motion** also pauses the sky and switches menus and pages instantly.

## Certificate removal

Pause protection and choose the certificate removal button in Settings. To remove the certificate after quitting, run **rei-core --uninstall-ca** from the application folder. On Linux, install the NSS tools if your browser has a separate trust database.
