# F4.3: the owner's signing checklist (Mac stopgap)

This is the checklist for testing the free Mac stopgap in 0.5.0 (F4). One fixed certificate, made on your Mac, signs every build. The test: after you grant the microphone once, the next build must not ask again. Tick each box as you go. At the end write PASS or FAIL.

Never paste the certificate, its password or the base64 text into a file, a chat, an issue or a commit. Keep the `.p12` file and its password in your password manager only.

## Read first: a run started by hand can publish the release

The last job of the release workflow, "Verify and publish the release", publishes the release when every check passes. That is true for a run started by hand on a branch too. A published release gets the tag `v<version>` at the commit the run built, and installed copies of harnessUI can offer it as an update when its version is newer than theirs.

Start the run in step 4 only when you accept that. If you do not, stop before step 4 and ask for the workflow to be changed first. That is an owner decision.

## Before you start

- [ ] The release branch `claude/0.5.0` has the F4.1 entitlements file (`src-tauri/entitlements.plist`) and the F4.2 changes.
- [ ] The updater key secret `TAURI_SIGNING_PRIVATE_KEY` is set on GitHub (with its password, if you set one). The run stops at its first job when it is missing.
- [ ] Your password manager is open, ready to keep the certificate file and its password.

## 1. Make the certificate (on the Mac)

- [ ] Open Keychain Access (Applications > Utilities).
- [ ] Menu: Keychain Access > Certificate Assistant > Create a Certificate.
- [ ] Name: `harnessUI Local Signing`
- [ ] Identity Type: Self Signed Root
- [ ] Certificate Type: Code Signing
- [ ] Tick "Let me override defaults" and, on the pages that follow, set the validity period to 3650 days (10 years).
- [ ] Finish. The certificate is listed under My Certificates in the login keychain, with its private key.

## 2. Export it and make one line of text

- [ ] Right-click `harnessUI Local Signing` > Export. Choose the Personal Information Exchange (.p12) format and save it as `harnessui-signing.p12`.
- [ ] Set a password for the file. Save the file and the password in your password manager, then delete the loose copy of the `.p12` from the folder you saved it in.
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
- [ ] Leave `APPLE_ID`, `APPLE_PASSWORD` and `APPLE_TEAM_ID` unset. If one of them already exists, delete it. Tauri notarizes only when all three are present, and a self-made certificate cannot be notarized.
- [ ] Clear the clipboard: in Terminal, run `pbcopy < /dev/null`.

## 4. Run the release workflow by hand (first build)

- [ ] On GitHub: Actions > Release > Run workflow. Choose the branch `claude/0.5.0` and start it.
- [ ] Wait until every job is green. If the run fails, write FAIL with the first red error line (never a secret value) and stop here.
- [ ] Write down the commit the run built (the run page shows it).

## 5. Install the first build and grant the microphone

- [ ] Download `harnessUI_<version>_universal.dmg` from this run's release page.
- [ ] Open the disk image and drag harnessUI.app into Applications.
- [ ] Open harnessUI with right-click > Open, then Open in the dialog. If macOS refuses to open it, go to System Settings > Privacy & Security and click Open Anyway. macOS does not trust a self-made certificate, so the first open needs that extra step (the README describes both ways).
- [ ] If macOS says the app is damaged, write FAIL with the exact message. Do not run the `xattr` command from the README for this test: it hides the result.
- [ ] Press the microphone button in the app. Choose Allow when macOS asks for the microphone.
- [ ] Quit harnessUI (harnessUI menu > Quit harnessUI).

## 6. Install the second build and check the microphone

- [ ] Start the release workflow a second time on `claude/0.5.0`, as in step 4 (see Read first). Write down the commit it built.
- [ ] Quit harnessUI if it is open. Download the `.dmg` from the second run's release page.
- [ ] Drag the new harnessUI.app into Applications and replace the old copy.
- [ ] Open it the same way as in step 5 if macOS blocks it (right-click > Open, or Open Anyway in Privacy & Security).
- [ ] Press the microphone button. The microphone must not ask again. If macOS asks again, write FAIL.
- [ ] Quit harnessUI.

## 7. Check the signature (Terminal)

- [ ] Check the installed app:

  ```
  codesign -dv --verbose=4 /Applications/harnessUI.app 2>&1 | grep -E "^(Authority|TeamIdentifier|Signature)"
  ```

  Write down the Authority and TeamIdentifier lines. The Authority must be `harnessUI Local Signing`. `TeamIdentifier=not set` is expected for a self-made certificate. A `Signature=adhoc` line means the build is not signed with the certificate: FAIL.

- [ ] List the programs in the app (the main program and the three helpers), then check each of the three helpers:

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
  codesign -d --entitlements :- /Applications/harnessUI.app 2>/dev/null | grep -A1 audio-input
  ```

  It must show `com.apple.security.device.audio-input`, with `<true/>` on the line below it.

## 8. Result

Write PASS only if all of these hold:

- the microphone did not ask again for the second build;
- the app and all three sidecars show `Authority=harnessUI Local Signing`;
- the entitlement check shows the microphone entitlement;
- no step above failed.

Otherwise write FAIL and say which step failed, with the exact message.

- Result (PASS or FAIL): ______
- Commit of the first build: ______
- Commit of the second build: ______
- Date: ______
