# F4.3: the owner's signing checklist (Mac stopgap)

This is the checklist for testing the free Mac stopgap in 0.5.0 (F4). One fixed certificate, made on your Mac, signs every build. The test: after you grant the microphone once, the next build must not ask again. Tick each box as you go. At the end write PASS or FAIL.

Never paste the certificate, its password or the base64 text into a file, a chat, an issue or a commit. Keep the `.p12` file and its password in your password manager only.

## Read first: a run started by hand can publish the release

The last job of the release workflow, "Verify and publish the release", publishes the release when every check passes. That is true for a run started by hand on a branch too. A published release gets the tag `v<version>` at the commit the run built, and installed copies of harnessUI can offer it as an update when its version is newer than theirs.

Start the run in step 4 only when you accept that. If you do not, stop before step 4 and ask for the workflow to be changed first. That is an owner decision.

The recommended route is a draft guard: one condition on the last job, so that a run started by hand on a branch other than main leaves its release as a draft. Then you download the disk image from that draft, as step 5 says. The guard changes `.github/workflows/release.yml`, so it is its own pull request and needs the T4 read before it is merged. Ask Claude Code to make it before step 4.

Without the guard, a second run cannot reuse the release that the first run published, because the action reuses only a draft that has the tag. Step 6 says what to do about that.

## Before you start

- [ ] The version in `src-tauri/tauri.conf.json` on the branch has no release yet: the Releases page has no `v<version>` for it. A version that already has a release will not do, and `v0.4.1` is one. If the branch says such a version, or you are not sure, ask Claude Code which version to use before step 4.
- [ ] I have read "Read first". I accept that step 4 publishes a release, or the draft guard is in the workflow (Claude Code confirms which).
- [ ] The branch has the microphone entitlements file: `src-tauri/entitlements.plist` exists, and `src-tauri/tauri.macos.conf.json` lists it under `bundle.macOS.entitlements`. It comes with task F4.1, which is part of A11. If the branch does not have it, stop and ask Claude Code.
- [ ] The updater key secret `TAURI_SIGNING_PRIVATE_KEY` is set on GitHub (with its password, if you set one). The run stops at its first job when it is missing.
- [ ] Your password manager is open, ready to keep the certificate file and its password.
- [ ] The speech model is on this Mac. In the app, open Voice, then its Get models page: the speech model is listed at the top. If it has a download button, use it and wait until the download is finished. Do not press the microphone button to check: that asks for the microphone before the test starts.
- [ ] A copy of the app's data folder is saved somewhere safe, made with harnessUI closed. The folder is `~/Library/Application Support/io.github.sugarhappy8.harnessui` (in Finder: Go > Go to Folder, then paste the path). Step 5 runs the app on that folder.

## 1. Make the certificate (on the Mac)

- [ ] Open Keychain Access: press Command+Space, type `Keychain Access`, and press Return. (On macOS 26 it is no longer in Applications > Utilities.)
- [ ] Menu: Keychain Access > Certificate Assistant > Create a Certificate.
- [ ] Name: `harnessUI Local Signing`
- [ ] Identity Type: Self Signed Root
- [ ] Certificate Type: Code Signing
- [ ] Tick "Let me override defaults" and, on the pages that follow, set the validity period to 3650 days (10 years).
- [ ] Finish. The certificate is listed under My Certificates in the login keychain, with its private key.

## 2. Export it and make one line of text

- [ ] Right-click `harnessUI Local Signing` > Export. Choose the Personal Information Exchange (.p12) format and save it as `harnessui-signing.p12`.
- [ ] Set a password for the file. Save the file and the password in your password manager.
- [ ] In Terminal, in the folder where you saved the file, run:

  ```
  base64 -i harnessui-signing.p12 | tr -d '\n' | pbcopy
  ```

  The clipboard now holds the certificate as one line of text.

## 3. Add the three secrets (GitHub)

On GitHub, in this repository: Settings > Secrets and variables > Actions > New repository secret. Type each name exactly.

- [ ] `APPLE_CERTIFICATE`: paste the clipboard (Command+V).
- [ ] `APPLE_CERTIFICATE_PASSWORD`: the password of the `.p12` file.
- [ ] `APPLE_SIGNING_IDENTITY`: `harnessUI Local Signing`
- [ ] Leave `APPLE_ID`, `APPLE_PASSWORD` and `APPLE_TEAM_ID` unset. If one of them already exists, tell Claude Code before deleting it (GitHub cannot show a secret's value again). Tauri notarizes only when all three are present, and a self-made certificate cannot be notarized.
- [ ] Clear the clipboard: in Terminal, run `pbcopy < /dev/null`. If you use a clipboard manager, delete the base64 text from its history too.
- [ ] Check that the copy of the file in your password manager opens, with its password. Then delete the loose `harnessui-signing.p12` from the folder where you saved it.

## 4. Run the release workflow by hand (first build)

- [ ] On GitHub: Actions > Release > Run workflow. Choose the branch Claude Code names (`claude/0.5.0` for the first try) and start it. Without the draft guard, this run publishes the release when it passes (see "Read first").
- [ ] Wait until every job is green. With the three secrets from step 3, the first run is likely to stop at the signing step, because the build may not find a self-made certificate on its own. That is expected, and it is not a FAIL. If a job fails, read the first red line of its log (never copy a secret value):
  - If the red line is about signing (it mentions the signing identity, the certificate, codesign or the keychain; for example "failed to resolve signing identity" or "no identity found"), do not write FAIL. Copy that one line into the chat for Claude Code. It will add the workflow step that makes the certificate usable (task F4.2a) and name the branch to run. Then do this step again on that branch.
  - Any other red line: write FAIL with that line, and stop here.
- [ ] Write down the commit the run built (the run page shows it).

## 5. Install the first build and grant the microphone

- [ ] Quit harnessUI if it is open. In Terminal, reset only harnessUI's microphone permission, so that step 5 is a first ask:

  ```
  tccutil reset Microphone io.github.sugarhappy8.harnessui
  ```

- [ ] Download `harnessUI_<version>_universal.dmg` from this run's release page.
- [ ] Open the disk image and drag harnessUI.app into Applications, replacing any older copy.
- [ ] Open harnessUI: right-click it in Applications > Open, then Open in the dialog. If the dialog has no Open button, or macOS refuses to open the app, go to System Settings > Privacy & Security and click Open Anyway.
- [ ] If macOS says the app is damaged, write FAIL with the exact message. Do not run the `xattr` command from the README for this test: it hides the result.
- [ ] Press Dictate, the microphone button in the chat box (its name is "Dictate: speak instead of typing", and its tooltip says "Speak instead of typing"). Then:
  - If macOS asks for the microphone, click Allow. The timer under the box then counts up (0:01, 0:02, ...). The line says "Listening..." from the first press, but the count starts only once the microphone is open, so the timer is the sign. Press the button again to stop.
  - If macOS does not ask, stop here: the test has not started. Tell Claude Code.
  - If the box says the app needs its speech model, the test has not started either. Tell Claude Code.
  - If you clicked Don't Allow, the test has not started: run the `tccutil` line again, then press the button again.
  - If a red line says harnessUI can't use the microphone, and you did not click Don't Allow, the test has not started. Tell Claude Code.
- [ ] Quit harnessUI (harnessUI menu > Quit harnessUI).

## 6. Install the second build and check the microphone

- [ ] Ask Claude Code to prepare the second run. It will add one small commit to the branch, so the second build is a different build of the same version. If the draft guard is not in place, it will also tell you what to clear first: the first run's published release and its tag. Clearing them is public, and installed copies may already have seen the release as an update. Do not start the second run until Claude Code says it is ready.
- [ ] Start the release workflow a second time, as in step 4, on the same branch. Wait until every job is green (the same rule as step 4 applies). Write down the commit it built.
- [ ] Quit harnessUI if it is open. Download `harnessUI_<version>_universal.dmg` from the second run's release page.
- [ ] Drag the new harnessUI.app into Applications and replace the old copy.
- [ ] Open it the same way as in step 5 if macOS blocks it.
- [ ] Press the microphone button. The timer under the box must count up (0:01, 0:02, ...), and macOS must not ask for the microphone again. Press the button again to stop. If macOS asks again, write FAIL. If a red line says harnessUI can't use the microphone, write FAIL with that line. If the box says the app needs its speech model, the test has not run: tell Claude Code.
- [ ] Quit harnessUI.

## 7. Check the signature (Terminal)

- [ ] Check the installed app:

  ```
  codesign -dv --verbose=4 /Applications/harnessUI.app 2>&1 | grep -E "^(Authority|TeamIdentifier|Signature)"
  ```

  Write down the Authority line and the TeamIdentifier line. The Authority must be `harnessUI Local Signing`. `TeamIdentifier=not set` is expected for a self-made certificate. A `Signature=adhoc` line means the build is not signed with the certificate: FAIL.

- [ ] List the programs in the app (the main program and the three sidecars), then check each sidecar:

  ```
  ls /Applications/harnessUI.app/Contents/MacOS
  for f in llama-server llama-fit-params sd-cli; do
    echo "== $f"
    codesign -dv --verbose=4 "/Applications/harnessUI.app/Contents/MacOS/$f" 2>&1 | grep -E "^(Authority|TeamIdentifier|Signature)"
  done
  ```

  Each sidecar must show the same Authority line as the app. A sidecar signed differently breaks the app: FAIL.

- [ ] Check the microphone entitlement:

  ```
  codesign -d --entitlements :- /Applications/harnessUI.app 2>/dev/null | plutil -p -
  ```

  The output must show one key, `"com.apple.security.device.audio-input" => true`, and no other key.

## 8. Result

Write PASS only if all of these hold:

- the microphone asked once, in step 5, and in step 6 its timer counted up without macOS asking;
- the app and all three sidecars show `Authority=harnessUI Local Signing`;
- the entitlement check shows only the microphone entitlement;
- no step above failed, and no step said to tell Claude Code.

Otherwise write FAIL and say which step failed, with the exact message. A step that says to tell Claude Code has not finished: tell Claude Code, and do not write a result yet.

- Result (PASS or FAIL): ______
- Authority line of the installed app: ______
- TeamIdentifier line of the installed app: ______
- Commit of the first build: ______
- Commit of the second build: ______
- Date: ______
