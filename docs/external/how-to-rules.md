## Write one rule per line

Open **Rules** with **Ctrl+4**. Changes save automatically. Reload the page and look in **Activity** under **My rules**.

## Same player, two sites

I clicked **Allow domain** to get the player working. That gave every site permission to load everything from the host. I only needed one script for the lesson.

![Watch the exception change, then compare the shop and lesson requests in Activity](../exception-demo.gif)

Keep the first line. Replace the broad `@@||localhost^` exception with the second line:

```text
||localhost/player.js$script
@@||localhost/player.js$script,domain=lesson.example
```

The first rule blocks the script. The second starts with `@@` and makes an exception for the referring site. In the recording the shop gets **403** and the lesson gets **200**. The `?from=` labels help you tell the requests apart. Resa uses the referrer to decide.

For your own player, use the host and path from **Activity**. Check **Referer** in the details. If the blocked resource is the frame itself, use `subdocument`:

```text
@@||media.example.org^$subdocument,domain=news.example.org
```

If the frame opens but playback fails, look for the next blocked script or video request.

## Disable one rule from a list (linux)

If a subscription blocks the player on every site, copy the matching rule from **Activity**. Keep its pattern and modifiers in the same order and append `,badfilter`. For example, to disable `||media.example.org/player.js$script`, add this line to **Rules**:

```text
||media.example.org/player.js$script,badfilter
```

If the original has no modifiers, append `$badfilter` instead. Keep the `@@` prefix when disabling an exception. Other rules can still block requests to this host. Delete the line to restore the subscription's rule.

For a rule with a list of included domains, you can disable it on just one of those domains. For example, `||media.example.org/player.js$script,domain=lesson.example,badfilter` leaves the block in place on `shop.example` if the original specifies `domain=lesson.example|shop.example`. If the list includes an exclusion such as `~support.shop.example`, copy the entire rule.

## Block a host or a page

```text
||ads.example.org^
```

`||` starts at a domain boundary. The final `^` matches a separator or the end of the URL. This covers `cdn.ads.example.org` and leaves `ads.example.org.uk` alone.

Typing an address into the browser tests a different case. To block a page you open directly, use `$document`:

```text
||example.org^$document
```

## Block a response by its headers (linux)

```text
||media.example.org^$script,header=x-source:ad
```

Resa sends the request to the server. If the response includes `X-Source: ad`, resa blocks delivery of the script to the browser. Use `header=x-source` to match any value, or `header=x-source:/^ad-/` to match values beginning with `ad-`. To keep the request from reaching the server at all, use a URL rule without `header`.

## The content loaded, then disappeared

```text
example.org##.ad-banner
```

This hides elements with the CSS class `ad-banner`. The browser can still fetch their contents.

Try `@@||example.org^$generichide` to disable generic hiding rules on that site. Replace it with `@@||example.org^$elemhide` to disable site-specific hiding as well. Both leave network filtering in place. Remove the test line afterward.

## Leave a note

A leading `!` comments out a line. Future me rarely remembers which video broke.

```text
! The lecture player moved here too. Only block the ads folder.
! ||media.example.org^
||media.example.org/ads/
```

Resa supports part of the syntax in the [adguard filter manual](https://adguard.com/kb/general/ad-filtering/create-own-filters/) and the [Adblock Plus cheat sheet](https://adblockplus.org/filter-cheatsheet).
