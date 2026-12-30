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

// Pass paths as separate arguments so they cannot change the AppleScript.
func security(args ...string) error {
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

func (cs *DiskCertStore) installCATrust() error {
	return security("add-trusted-cert", "-d", "-r", "trustRoot", "-p", "ssl", "-k", systemKeychain, cs.certPath)
}
func (cs *DiskCertStore) uninstallCATrust() error {
	return security("delete-certificate", "-Z", fmt.Sprintf("%X", sha256.Sum256(cs.cert.Raw)), "-t", systemKeychain)
}
