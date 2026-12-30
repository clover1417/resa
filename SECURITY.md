# Security

Resa can read encrypted traffic on the computer it runs on. That makes a mistake here worse than in most apps, so please report it privately first, with **Report a vulnerability** in the **Security** tab of this repository.

Tell me what an attacker could do and how you did it. I also need your system and your version of resa, but it doesn't have to be a finished analysis. Leave out real browsing history, cookies and the private key of your certificate.

## The serious ones

- Another program, person or website gets the certificate key, or a way to have resa sign something.
- Resa accepts a site certificate that the browser would have refused.
- A filter list runs its own scripts without **Trust list** being chosen, or gets changed on its way to you.
- A web page or another user on the same computer controls resa.
- Traffic leaves through resa for a site on the never filter list, such as a bank.
- After turning protection off or removing the certificate, something stays behind.

An ad that gets through or a page that looks broken is a normal [issue](https://github.com/clover1417/resa/issues).

Fixes only go into the newest version.
