## Write one rule per line

Rei saves your edits automatically. Open Activity to see which rule matched a request.

* `||ads.example.org^` blocks requests to the domain and its subdomains.
* `@@||ads.example.org^` allows matching requests.
* `example.org##.ad-banner` hides elements with that class on the site.
* `! Temporary exception` is a comment.

An exception still sends traffic through the proxy. To skip the proxy for a host entirely, add it to **Ignored hosts** in Settings while protection is paused.

## Syntax references

Rei implements a subset of the formats described in the [AdGuard filter manual](https://adguard.com/kb/general/ad-filtering/create-own-filters) and the [Adblock Plus cheat sheet](https://adblockplus.org/filter-cheatsheet).
