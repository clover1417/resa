## Start filtering

On the last setup screen, **Turn on protection** starts Rei immediately. **Finish** leaves it off. In **Overview**, click the red handle, drag it up to **ON**, or press **Ctrl+Space**. The train starts moving when protection is on. If you prefer to check the text, it says **Protection is on** right next to the handle.

Rei runs a local proxy for apps that use your desktop's proxy settings. The first start loads filter lists and may ask for permission to install a local certificate authority (CA). This lets Rei inspect HTTPS requests on your computer before it connects to the destination.

## Check your browser

Open **Rules** with **Ctrl+4**. Paste `||example.org^$document` on its own line. Open `https://example.org/?rei-check` in your browser. Look for **Blocked by Rei**, then open **Activity** and search for `example.org`. The matching list should say **My rules**. Delete the test line and reload the page.

If Activity is empty, clear the search and turn off **Blocked only**. Check that your browser uses the system proxy and that **Settings > App routing** includes it. Open a fresh page. A browser can reuse a cached response without sending Rei a request.

## Find out why a page broke

Reload the page with protection on. The **Blocked** counter opens Activity with **Blocked only** selected. The smaller **Blocked** button beside **Recent requests** filters just the last 30 requests. In a narrow window, use the dropdown.

Search Activity for the hostname, process name, HTTP method, list name or part of a rule. Open a row to see its full URL and any matching rules. If you see **My rules**, edit the matching line in **Rules**. Changes save automatically. Reload the page after each edit.

If a subscription blocked something you need, **Allow domain** saves an exception in **Rules**. For `media.example.org` it adds `@@||media.example.org^`. This covers that host and its subdomains across sites. Delete the line to undo it. For a narrower exception, open **Rules > Help**.

The **Allow** button on a blocked page works differently. It makes a temporary exception for the matching rule. Turn protection off and back on to clear temporary exceptions.

## The article loads but the player is blank

A page can load a demo from another host. For example, a lesson on `web.dev` can load its editor from `codepen.io`. Clear **Blocked only**, search for the editor's hostname and reload the lesson. Scroll to the demo so the browser actually requests it.

**Allowed** reports the filter decision. The connection can still fail. If the frame shows a connection error, open **Technical details** and use **Retry** to reload that frame. If the player loaded but disappeared, check your element hiding rules in **Rules**. A network exception won't bring back a hidden element.

## Change filter lists

In **Filters**, search by name or URL. Switch one list off, reload the affected page, then switch it back on. That gives you a useful comparison before you change any rules.

Choose **Add list** to subscribe to a list URL. Leave **Trusted** off unless you trust the publisher to run JavaScript in pages. The menu beside **Add list** imports and exports custom subscriptions as JSON. Personal rules live in **Rules**.

## Leave one app or host alone

To exclude an app, open **Settings > App routing**, choose **Filter all apps except selected**, then **Add app**. Select the executable shown under **Path** in the request details. Reconnect the app. Routing changes apply to new connections.

**Filter only selected apps** reverses the selection. An empty selection in this mode leaves every app unfiltered.

If an app rejects Rei's certificate for a specific service, turn protection off, open **Settings > Proxy settings > Ignored hosts** and enter the hostname on its own line. Use `service.example.org` without `https://` or a path. Turn protection back on. Apps using Rei's proxy script will connect to that host directly.

## A work or local hostname stopped resolving

In **Settings > Encrypted DNS**, add the domain to **Domains that use system DNS**, one per line. Rei uses your system resolver for those names. Other lookups keep using the selected provider. **System DNS** uses the system resolver for all names.

You can change DNS, app routing, lists and rules while protection is on. Turn protection off before changing ports, ignored hosts or the certificate.

## Keyboard and motion

**Ctrl+1** through **Ctrl+5** open Overview, Activity, Filters, Rules and Settings in order. **Tab** and **Shift+Tab** move between pages. **Ctrl+K** opens the command menu. Type part of a command and press Enter.

In **Settings > Show custom picture**, pick a WebP, GIF or PNG for **When on** and **When off**. Rei remembers the file paths. To use the picture folder instead, choose **Open folder** and add `on.webp` and `off.webp`. GIF and PNG work too. Use the reset arrow to return to the folder image.

**Play animations** controls the picture. **Reduce motion** also pauses the skyline and makes menus and page changes instant.

## Stop protection or remove the certificate

With a tray, closing the window leaves Rei running. Without a tray, closing the window quits. **Quit Rei** or **Ctrl+Q** stops the proxy and exits.

To remove the local CA, turn protection off and choose **Settings > Local certificate > Uninstall CA**. If you've already quit, run `rei-core --uninstall-ca` from the application directory. On Linux, browsers with a separate NSS database may need `certutil` installed.
