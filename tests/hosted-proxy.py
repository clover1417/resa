"""Exercise the installed app with the OS web client on a fresh hosted runner."""
import hashlib
import json
import os
from pathlib import Path
import re
import ssl
import subprocess
import sys
import time

windows = sys.platform == "win32"
if not (__debug__ and (windows or sys.platform == "darwin") and os.environ.get("GITHUB_ACTIONS") == "true"
        and os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"):
    sys.exit("Requires a disposable GitHub-hosted Windows or macOS runner")

folder = Path(sys.argv[1]).resolve()
exe = folder / ("resa.exe" if windows else "resa-cli")
ui = folder / ("resa-desktop.exe" if windows else "Resa")
data = Path(os.environ["LOCALAPPDATA"]) / "Resa" if windows else Path.home() / "Library/Application Support/Resa"
profile = data / "Config/config.json"
cert = data / "Certs/rootCA.pem"
if profile.exists() or cert.exists():
    sys.exit("Expected a clean runner")
for key in list(os.environ):
    if key.lower() in ("http_proxy", "https_proxy", "all_proxy", "no_proxy"):
        del os.environ[key]


def run(*command, timeout=45):
    return subprocess.check_output(command, timeout=timeout, text=True, encoding="utf-8").strip()


def shell(script):
    return run("pwsh", "-NoProfile", "-NonInteractive", "-Command", "$ErrorActionPreference='Stop';" + script)


def proxy():
    if windows:
        return shell(r"""Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings' |
          Select-Object AutoConfigURL,ProxyEnable,ProxyServer,ProxyOverride,ResaAutoConfigURL | ConvertTo-Json""")
    settings = run("/usr/sbin/scutil", "--proxy")
    return re.sub(r"(?m)^[ \t]*ProxyAutoConfigEnable[ \t]*:[ \t]*0[ \t]*\n", "", settings)


def mac_start():
    proc = subprocess.Popen([exe, "on", "--json"], stdout=subprocess.PIPE)
    try:
        deadline = time.monotonic() + 110
        starting = False
        while proc.poll() is None:
            start = time.monotonic()
            status = run(exe, "status", timeout=2)
            assert time.monotonic() - start < 2, status
            starting |= status.startswith("Protection starting")
            assert time.monotonic() < deadline, status
            time.sleep(.02)
        output, _ = proc.communicate(timeout=deadline - time.monotonic())
        assert proc.returncode == 0 and starting, output
        return json.loads(output)
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()


def mac_certificate():
    """Nobody is here to type a password, so close the window and let an admin trust the certificate."""
    proc = subprocess.Popen([exe, "on", "--json"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    try:
        wait_for(lambda: subprocess.run(["pgrep", "-f", "security add-trusted-cert"], stdout=subprocess.DEVNULL).returncode == 0)
        for _ in range(20):
            assert run(exe, "status", timeout=2).startswith("Protection starting")
            time.sleep(.1)
        assert proc.poll() is None and cert.is_file() and proxy() == before
        run("pkill", "-f", "security add-trusted-cert")
        output, _ = proc.communicate(timeout=30)
        assert proc.returncode != 0 and "Keychain" in output, output
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()
    assert json.loads(run(exe, "status", "--json"))["state"] != "on" and proxy() == before
    run("sudo", "-n", "/usr/bin/security", "add-trusted-cert", "-d", "-r", "trustRoot", "-p", "ssl",
        "-k", "/Library/Keychains/System.keychain", cert)
    return hashlib.sha256(ssl.PEM_cert_to_DER_cert(cert.read_text())).hexdigest().upper()


def previous_mac_proxy():
    setup = "/usr/sbin/networksetup"
    service = "Resa's test $(date)"
    source = next(s for s in run(setup, "-listallnetworkservices").splitlines()[1:] if s and not s.startswith("*"))
    run(setup, "-duplicatenetworkservice", source, service)
    try:
        # Keep the fixture off the runner's route to GitHub.
        run(setup, "-setnetworkserviceenabled", service, "off")
        run(setup, "-setwebproxy", service, "127.0.0.1", "9123")
        url = "https://previous.resa-check.invalid/proxy.pac"
        run(setup, "-setautoproxyurl", service, url)
        pac = run(setup, "-getautoproxyurl", service)
        web = run(setup, "-getwebproxy", service)
        assert url in pac and "Enabled: Yes" in pac and "Enabled: Yes" in web, (pac, web)
        status = json.loads(run(exe, "on", "--json", timeout=110))
        assert status["pac"] in run(setup, "-getautoproxyurl", service)
        assert "Enabled: No" in run(setup, "-getwebproxy", service)
        run(exe, "off")
        assert run(setup, "-getautoproxyurl", service) == pac
        assert run(setup, "-getwebproxy", service) == web
    finally:
        run(setup, "-removenetworkservice", service)


def request(url):
    if windows:
        response = shell(f"""
        $client = [Net.Http.HttpClient]::new()
        $r = $client.GetAsync('{url}').GetAwaiter().GetResult()
        [int]$r.StatusCode
        $r.Content.ReadAsStringAsync().GetAwaiter().GetResult()
        """)
    else:
        response = run("swift", "tests/request.swift", url, timeout=90)
    assert response.splitlines() == ["403", "Blocked by Resa"], response


def wait_for(fn):
    for _ in range(100):
        if fn():
            return
        time.sleep(.2)
    raise RuntimeError("Timed out waiting for Resa or system proxy settings")


before = proxy()
profile.parent.mkdir(parents=True, exist_ok=True)
rule = "||ads.resa-check.invalid^"
subscription = "https://lists.resa-check.invalid/block.txt"
cache = (data if windows else Path.home() / "Library/Caches/Resa") / "filters"
cache.mkdir(parents=True, exist_ok=True)
key = hashlib.md5(subscription.encode(), usedforsecurity=False).hexdigest()
cached = cache / (key + ".cache.txt")
cached.write_text("||cached.resa-check.invalid^\n")
lists = [dict(url=subscription, enabled=True, type="custom", name="Previous subscription")]
profile.write_text(json.dumps({"filter": {"filterLists": lists, "rules": [rule]}, "locale": "en-US",
                               "theme": "dark", "certmanager": {"caInstalled": False, "keyStorage": "disk"}}))
# Seed the same RSA/PKCS#8 files the old Windows installer left behind. A hosted
# service cannot answer the CurrentUser root store's interactive consent dialog.
if windows:
    env = json.loads(profile.read_text())
    env["certmanager"]["caInstalled"] = True
    profile.write_text(json.dumps(env))
    cert.parent.mkdir(exist_ok=True)
    thumbprint = shell(r"""
    $rsa = [Security.Cryptography.RSA]::Create(3072)
    $req = [Security.Cryptography.X509Certificates.CertificateRequest]::new(
        'CN=Resa Personal CA',$rsa,[Security.Cryptography.HashAlgorithmName]::SHA256,
        [Security.Cryptography.RSASignaturePadding]::Pkcs1)
    $req.CertificateExtensions.Add([Security.Cryptography.X509Certificates.X509BasicConstraintsExtension]::new($true,$true,0,$true))
    $req.CertificateExtensions.Add([Security.Cryptography.X509Certificates.X509KeyUsageExtension]::new(
        [Security.Cryptography.X509Certificates.X509KeyUsageFlags]::KeyCertSign,$true))
    $root = $req.CreateSelfSigned([DateTimeOffset]::Now.AddMinutes(-5),[DateTimeOffset]::Now.AddHours(2))
    $dir = Join-Path $env:LOCALAPPDATA 'Resa\Certs'
    [IO.File]::WriteAllText("$dir\rootCA.pem",$root.ExportCertificatePem())
    [IO.File]::WriteAllText("$dir\rootCA-key.pem",$rsa.ExportPkcs8PrivateKeyPem())
    $store = [Security.Cryptography.X509Certificates.X509Store]::new('Root','LocalMachine')
    $store.Open('ReadWrite')
    $store.Add([Security.Cryptography.X509Certificates.X509Certificate2]::new($root.RawData))
    $store.Close()
    $root.Thumbprint
    """)
    installed = ssl.PEM_cert_to_DER_cert(cert.read_text())
fingerprint = None
app = subprocess.Popen([ui])
try:
    wait_for(lambda: json.loads(run(exe, "status", "--json")).get("running") is not False)
    assert app.poll() is None
    if windows:
        wait_for(lambda: shell("Get-Process resa-desktop | Where-Object MainWindowTitle -eq 'Resa' | Select-Object -ExpandProperty Id"))
    else:
        wait_for(lambda: "--window" in run("ps", "-axo", "command") or app.poll() is not None)
        assert app.poll() is None
    assert rule in run(exe, "rules")
    assert subscription in run(exe, "lists")
    if windows:
        import winreg
        run_key = r"Software\Microsoft\Windows\CurrentVersion\Run"
        legacy = subprocess.list2cmdline([str(exe), "--start", "--hidden"])
        expected = subprocess.list2cmdline([str(ui), "--start", "--hidden"])
        with winreg.CreateKeyEx(winreg.HKEY_CURRENT_USER, run_key, access=winreg.KEY_QUERY_VALUE | winreg.KEY_SET_VALUE) as key:
            winreg.SetValueEx(key, "Resa", 0, winreg.REG_SZ, legacy)
            assert "login: on" in run(exe, "autostart")
            assert winreg.QueryValueEx(key, "Resa") == (expected, winreg.REG_SZ)
            winreg.SetValueEx(key, "Resa", 0, winreg.REG_SZ, legacy)
            run(exe, "autostart", "off")
            try:
                winreg.QueryValueEx(key, "Resa")
            except FileNotFoundError:
                pass
            else:
                raise AssertionError("Legacy sign-in entry survived autostart off")
    run(exe, "autostart", "on")
    assert "login: on" in run(exe, "autostart")
    if windows:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, run_key) as key:
            assert winreg.QueryValueEx(key, "Resa") == (expected, winreg.REG_SZ)
    run(exe, "autostart", "off")
    if not windows:
        fingerprint = mac_certificate()
    status = json.loads(run(exe, "on", "--json", timeout=110)) if windows else mac_start()
    assert status["state"] == "on" and cert.is_file(), status
    anchor = cert.read_bytes()
    if windows:
        assert ssl.PEM_cert_to_DER_cert(cert.read_text()) == installed
    wait_for(lambda: status["pac"] in proxy())
    request("https://cached.resa-check.invalid/player.js")
    for scheme in ("http", "https"):
        request(scheme + "://ads.resa-check.invalid/player.js")
    events = json.loads(run(exe, "log", "--json"))
    for scheme in ("http", "https"):
        assert any(e["kind"] == "block" and e["url"].startswith(scheme + "://ads.resa-check.invalid/")
                   and e["process"]["id"] for e in events), events
    run(exe, "off")
    wait_for(lambda: proxy() == before)
    if not windows:
        previous_mac_proxy()
        wait_for(lambda: proxy() == before)
    status = json.loads(run(exe, "on", "--json", timeout=110))
    assert cert.read_bytes() == anchor
    if windows:
        shell("Stop-Process -Name resa-core -Force")
    else:
        run("pkill", "-KILL", "-x", "resa-core")
    wait_for(lambda: json.loads(run(exe, "status", "--json")).get("state") == "on" and
             json.loads(run(exe, "status", "--json")).get("pac") != status["pac"])
    run(exe, "off")
    wait_for(lambda: proxy() == before)
finally:
    app.terminate()
    app.wait(timeout=15)
    if windows:
        assert len(thumbprint) == 40 and all(c in "0123456789ABCDEF" for c in thumbprint)
        shell(rf"Remove-Item -LiteralPath Cert:\LocalMachine\Root\{thumbprint}")
    elif fingerprint:
        run("sudo", "-n", "/usr/bin/security", "delete-certificate", "-Z", fingerprint, "/Library/Keychains/System.keychain")
    run(exe, "cleanup", timeout=90)
    wait_for(lambda: proxy() == before)
    assert not cert.exists()
    saved = json.loads(profile.read_text())
    assert saved["certmanager"]["caInstalled"] is False
    assert saved["filter"]["rules"] == [rule] and saved["filter"]["filterLists"] == lists
    assert saved["theme"] == "dark" and cached.read_text() == "||cached.resa-check.invalid^\n"
