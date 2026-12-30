package certstore

/*
This file contains code from the mkcert project,
licensed under the BSD 3-Clause License:
Copyright (c) 2018 The mkcert Authors. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:
- Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.
- Redistributions in binary form must reproduce the above
copyright notice, this list of conditions and the following disclaimer
in the documentation and/or other materials provided with the
distribution.
- Neither the name of Google Inc. nor the names of its
contributors may be used to endorse or promote products derived from
this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
*/

import (
	"crypto/sha256"
	"fmt"
	"os"
	"os/exec"
	"strings"
)

var firefoxProfiles = []string{os.Getenv("HOME") + "/Library/Application Support/Firefox/Profiles/*"}

// caFolderName defines the name of the folder where the root CA certificate and key are stored.
// It is capitalized to follow the general convention of using capitalized folder names on macOS.
const caFolderName = "Certs"

// hardwareKeyName is the keychain application tag of the root's hardware key. The bundle
// identifier is the natural namespace for it.
const hardwareKeyName = "com.github.clover1417.resa.rootca"

func systemTrustAvailable() bool { return true }

const systemKeychain = "/Library/Keychains/System.keychain"

func security(args ...string) (string, error) {
	out, err := exec.Command("/usr/bin/security", args...).CombinedOutput()
	if err != nil {
		return "", fmt.Errorf("Keychain: %w: %s", err, out)
	}
	return string(out), nil
}

func loginKeychain() (string, error) {
	out, err := security("login-keychain")
	return strings.Trim(strings.TrimSpace(out), `"`), err
}

// Pass paths as separate arguments so they cannot change the AppleScript.
func asAdmin(args ...string) error {
	const script = `on run argv
        set cmd to "/usr/bin/security"
        repeat with arg in argv
            set cmd to cmd & " " & quoted form of (contents of arg)
        end repeat
        do shell script cmd with administrator privileges
    end run`
	cmd := exec.Command("/usr/bin/osascript", append([]string{"-e", script, "--"}, args...)...)
	if exec.Command("/usr/bin/sudo", "-n", "/usr/bin/true").Run() == nil {
		cmd = exec.Command("/usr/bin/sudo", append([]string{"-n", "/usr/bin/security"}, args...)...)
	}
	if out, err := cmd.CombinedOutput(); err != nil {
		return fmt.Errorf("Keychain: %w: %s", err, out)
	}
	return nil
}

// Trust it for this person only. macOS asks for their own password once, and nobody has to be an
// admin. With -d it's the whole Mac, an admin, and since macOS 26 two password windows in a row.
func (cs *DiskCertStore) installCATrust() error {
	if cs.caTrustedBySystem() {
		return nil
	}
	login, err := loginKeychain()
	if err != nil {
		return err
	}
	_, err = security("add-trusted-cert", "-r", "trustRoot", "-p", "ssl", "-k", login, cs.certPath)
	return err
}

// -t takes the trust away too. Without it the certificate disappears, but a new copy of it would
// still be trusted.
func (cs *DiskCertStore) uninstallCATrust() error {
	hash := fmt.Sprintf("%X", sha256.Sum256(cs.cert.Raw))
	login, err := loginKeychain()
	if err != nil {
		return err
	}
	// Zen Desktop put it in the system keychain, where only an admin can remove it.
	for _, keychain := range []string{login, systemKeychain} {
		found, err := security("find-certificate", "-a", "-Z", keychain)
		if err != nil {
			return err
		}
		if !strings.Contains(found, hash) {
			continue
		}
		args := []string{"delete-certificate", "-Z", hash, "-t", keychain}
		if keychain == systemKeychain {
			err = asAdmin(args...)
		} else {
			_, err = security(args...)
		}
		if err != nil {
			return err
		}
	}
	return nil
}
