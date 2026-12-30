# Security

Resa can read encrypted traffic on the computer it runs on. A mistake here matters more than in most apps, so please report it privately first: open the **Security** tab of this repository and choose **Report a vulnerability**.

Tell me what an attacker could do, how you did it, and the versions of Resa and your system. It doesn't have to be a finished analysis. Leave out real browsing history, cookies and the private key of your certificate.

## The serious ones

- Another program, person or website gets the certificate key, or a way to have Resa sign something.
- Resa accepts a site certificate that the browser would have refused.
- A filter list runs its own scripts without **Trust list** being chosen, or gets changed on its way to you.
- A web page or another user on the same computer controls Resa.
- Traffic leaves through Resa for a site on the never filter list, such as a bank.
- After turning protection off or removing the certificate, something stays behind.

An ad that gets through or a page that looks broken is a normal [issue](https://github.com/clover1417/resa/issues).

Fixes only go into the newest version.
