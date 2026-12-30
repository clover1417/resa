## Turn on protection

Click the red lever in **Overview** or press **Ctrl+Space**. Wait for **Protection is on**. On first use, resa downloads your lists and may ask to install a root certificate so it can inspect HTTPS locally. Apps need to use the system proxy.

## What blocked the player?

In this recording I gave a test page one script. Then I blocked it. The giveaway is **My rules** at the bottom of the request details.

![Watch resa block player.js, show the matching rule and let the next request through](block-demo.gif)

Click the **Blocked** counter to open **Activity**. Search for the host or process and open the red row. If the rule is yours, edit it in **Rules** (**Ctrl+4**) and reload the page. Resa saves as you type.

**Allow domain** adds a permanent exception. For example, `@@||media.example.org^` covers that host and its subdomains on every site. Delete the line to undo it. See **Rules > Help** to allow a single script on one site.

The **Allow** button on a block page is temporary. Turn protection off and back on to clear it.

## The player is still blank

Clear **Blocked only**. On a web.dev lesson, search for `codepen.io`, reload and scroll to the demo. The browser may wait until the frame is visible to fetch it.

**Allowed** means resa let the request through. If the connection failed, open **Technical details** in the frame and choose **Retry**.

If the player appeared and then vanished, a page rule may be responsible. Add `@@||example.org^$elemhide` to **Rules** to stop hiding elements on that site, or `@@||example.org^$jsinject` to stop running scripts in it. Reload the page after each one.

## Nothing in Activity?

Try a fresh request. Paste this into **Rules** on its own line:

```text
||example.org^$document
```

Open `https://example.org/?resa-check` in your browser. Look for **Blocked by Resa**, then delete the line and reload. If Activity is still empty, clear the search and check **Settings > App routing** and your browser's proxy settings.

## Change filter lists

In **Filters**, search by name or URL. Turn one list off, reload the page, then switch it back on to compare.

Use **Add list** for a subscription URL. Every list can block requests, hide elements and run the built-in scriptlets. A **Trusted** list can also add its own javascript and CSS to pages and use `trusted-` scriptlets. Only grant that to a publisher you trust. The list has to come over HTTPS, so nobody can change it on its way to you. If you trusted an `http://` list in an older version, resa keeps its blocking rules, turns its scripts off and tells you once. Your own rules in **Rules** are always trusted.

The adjacent menu imports and exports custom subscriptions as JSON. An imported list blocks ads right away, but it can't run its own scripts until you choose **Trust list**. That holds even when the file says the list is trusted.

## Make an exception for an app or service

**One app:** In **Settings > App routing**, choose **Filter all apps except selected** and **Add app**. Select the executable shown under **Path** in Activity. Reconnect the app. With **Filter only selected apps**, an empty selection leaves every app unfiltered.

**One host:** If an app rejects resa's certificate, turn protection off. In **Settings > Proxy settings > Ignored hosts**, enter a hostname such as `service.example.org` on its own line. Leave out the scheme and path. Turn protection back on. Many banks, wallets, password managers and sign-in pages are [on the list already](https://github.com/clover1417/resa/blob/qt-ui/internal/sysproxy/exclusions/common.txt). Apps using resa's proxy script will connect directly to that host.

**Internal DNS:** If a work hostname stops resolving, add it under **Settings > Encrypted DNS > Domains that use system DNS**. Other names still use your chosen provider.

## Keyboard and motion

**Ctrl+1** through **Ctrl+5** open Overview, Activity, Filters, Rules and Settings. **Tab** and **Shift+Tab** move between pages. **Ctrl+K** opens the command menu.

In **Settings > Show custom picture**, choose a WebP, GIF or PNG for **When on** and **When off**. Alternatively, choose **Open folder** and add `on.webp` and `off.webp`. The reset arrow restores the folder image.

**Play animations** controls the picture. **Reduce motion** pauses the skyline and skips menu and page transitions.

## Quit or remove the certificate

Closing the window leaves resa running if you have a system tray. **Ctrl+Q** stops the proxy and quits.

To remove the root certificate, turn protection off and choose **Settings > Local certificate > Uninstall CA**. Uninstalling resa altogether? Quit it and run `resa cleanup` first. That also restores the proxy settings and turns off startup at sign-in. On linux, browsers with separate NSS databases may need `certutil`.
