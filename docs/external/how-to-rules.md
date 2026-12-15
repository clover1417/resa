## Write one rule per line

Open **Rules** with **Ctrl+4**. Rei saves edits automatically. Reload the page after a change, then open **Activity** and search for the hostname. A match from this editor appears under **My rules**.

## Block a request

Suppose `news.example.org` loads this script:

```text
https://ads.example.org/banner.js
```

To block requests to the ad host and its subdomains, add:

```text
||ads.example.org^
```

The leading `||` starts the match at a domain boundary. The `^` matches a separator or the end of the address. That keeps `ads.example.org.uk` out of the match.

To block only the script, replace that line with:

```text
||ads.example.org/banner.js$script
```

Opening the URL yourself is a different test. Rei lets you follow a link unless a blocking rule explicitly covers that navigation. To block a page you open directly, use `$document`:

```text
||example.org^$document
```

## Allow an embed on one site

A filter subscription blocks a player you want on `news.example.org`. If the player loads in an iframe, try:

```text
@@||media.example.org^$subdocument,domain=news.example.org
```

`@@` makes an exception. `subdocument` limits it to embedded documents. `domain=` identifies the site loading the frame. The player may fetch video, scripts or images separately. Check those requests in **Activity** if the frame opens but playback fails.

The **Allow domain** button adds the broader `@@||media.example.org^`. Remove that line before testing a narrower rule, or the broad exception will still be in effect.

## Hide an element that already loaded

```text
example.org##.ad-banner
```

This hides elements with the CSS class `ad-banner` on that site. It doesn't prevent the browser from requesting their contents.

To check whether a generic hiding rule removed useful content, add `@@||example.org^$generichide` and reload. Site-specific hiding rules still apply. To test with both kinds of element hiding disabled, use `@@||example.org^$elemhide` instead. Neither exception allows blocked requests. Remove the test line when you're done.

## Keep track of changes

Start a line with `!` to turn it into a comment. That also lets you disable a rule without losing it.

```text
! The player moved to the same host as the ads.
! ||media.example.org^
||media.example.org/ads/
```

Rei implements a subset of the syntax in the [AdGuard filter manual](https://adguard.com/kb/general/ad-filtering/create-own-filters/) and the [Adblock Plus cheat sheet](https://adblockplus.org/filter-cheatsheet).
