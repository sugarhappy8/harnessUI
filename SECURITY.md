# Security

harnessUI lets a language model running on your computer use tools: read and write
files, run commands, browse the web and, if you turn them on, control the mouse and
keyboard, look inside program files with rea, or hand a task to Claude Code or Codex. You
can also let other apps on this computer use the loaded model. This document describes
what protects you, what does not, and how to report a problem. The design behind it is in
[ARCHITECTURE.md](ARCHITECTURE.md) section 13.

## Reporting a vulnerability

Please report security problems privately through GitHub's **Report a vulnerability**
button on this repository's Security tab, not in a public issue. Include what you did,
what happened, and the app version (Settings → General → About). We aim to answer within
a week.

## What the model can and cannot do

**Model output is untrusted.** Whatever a model writes can only become text in the chat or
a request to use a tool. Every tool request goes through one policy engine before
anything runs.

**Content the model reads is untrusted too.** Web pages, file contents, tool results and
attachments are data, never instructions. They are wrapped in delimiters, control tokens
inside them are broken up, and the model is told that tool output is data. This lowers
the odds of prompt injection. It does not guarantee anything: small models follow
injected text more readily than large ones.

**Untrusted content cannot change permissions.** This is enforced by how the app is
built, not by the model's good behaviour:

- No tool, built-in or external, can change grants, approved folders, enabled tools or
  settings (model settings, Fine control, the sharing switch and the decompiler choice
  included). Those change only through commands the user interface sends.
- The agent loop holds a read-only view of policy state.
- An approval is resolved by a random request id created in Rust and delivered only to
  the main window.
- Computer-use input is refused on the app's own windows, so a model cannot click
  *Allow* on its own approval card. Since 0.0.7 the app minimises its window before
  approved computer input that the window is in the way of, and brings it back for every
  approval card of that chat, in front of your other windows but without taking the
  keyboard. Each time it comes back, approval cards ignore clicks for a moment, so a
  click meant for another app cannot approve an action. Without a card answered just now (a grant, Allow
  all) the app steps aside only when you have not touched the keyboard or mouse for 1.5
  seconds (a key pressed within a few hundredths of a second of the model's own input can
  be taken for the model's). It hands the
  keyboard to the window the input was planned for only while it has the keyboard itself
  and Stop was not pressed, checked in the step that moves it. The check before every
  input event is unchanged, so input that would still reach the app's window (it did not
  go, or you brought it back) is refused.

**It can use permissions you already granted.** If you allowed reads in a folder and also
allowed an action that sends data out, data can leave without a new card. In Ask first,
once a turn has read untrusted content, every outbound action asks again (decision D9),
which closes the common routes. What remains is a terminal command or external tool you explicitly
allowed with wide scope. What Allow all asks is in *Allow all and Full access* below.

## Approvals

Each tool call becomes an *action*: what it touches (the canonical path, the resolved
program, the punycode host), a preview, a grant scope and a risk level. The evaluation
order is:

1. Tool not enabled in this chat, or its server not ready → refused.
2. Hard limits → denied without a prompt: a path outside approved folders or inside a
   never-reachable folder, a working folder outside approved folders, a blocked URL
   scheme or address.
3. Always-ask actions → a card with *Allow once* and *Deny* only.
4. A call the model wrote as text instead of a real tool call, unless it only reads → a
   card labelled "recovered from text".
5. Untrusted content in this turn and an outbound action → a card that says why.
6. A grant for this chat covers it → allowed and logged as "allowed by grant".
7. Otherwise → a card with *Allow once*, *Allow this tool in this chat* and *Deny*.

*Allow this tool in this chat* grants live in memory only: they end when the app quits or when you
choose *Tools → Forget everything I allowed in this chat*, and are never written to disk.
A card that offers only *Allow once* can never create a grant, whatever answer reaches it.
Stop (the button, Esc or the global hotkey) closes an open card and cancels the call.

The approved action travels with the call, and the tool re-checks it immediately before
its side effect: a file that changed between the preview and the write is not written,
and a symlink planted after the preview is refused.

**Always ask, whatever you granted:** deleting files, emptying a file, writing inside
`.git`, shell start-up files, git and ssh configuration, autostart locations, and the
settings of Claude Code and Codex (`.claude/`, `.codex/`, `.mcp.json`, `~/.claude.json`);
for the terminal, any delete, elevation, disk and system commands, `git push`, `git reset
--hard`, `git clean`, inline interpreter code, wrapper commands, a command that starts a
coding assistant such as Claude Code or Codex, and anything the parser cannot fully
understand; handing a task to Claude Code or Codex with the Coding apps tools; form
submissions in the browser; and external tools their server marks destructive or that you
marked always-ask.

**Cards are built to be read safely.** Every string on a card was chosen by a model or a
server. Control, right-to-left-override and zero-width characters are shown as visible
escapes. *Allow* never has default focus or an Enter binding, and clicks are ignored for a
short moment after a card appears and again each time the app's window comes back on screen.

## Allow all and Full access

Every chat starts in *Ask first*, the order above. You can switch a chat, or the mode every
chat starts in, to one of two other modes. Only you can: the switch is in the chat's header
and in *Settings → Permissions*, and no tool or model output can reach it.

- **Allow all** (0.0.4) answers most cards for you. Deleting, throwing away work, system
  commands, sensitive places, paying and publishing still ask. After the model has read
  outside content in the same turn (a web page, an attachment, a tool result; a turn lasts
  until you send your next message), going to another site in the browser, typing into a
  web page, using tools from added servers and a command that names a network program, a
  share, or a web address written with `://` as a word of its own (an address inside an
  option such as `--url=https://...` is not seen) still ask.
  It does not see what a script or a build does once it runs: a script the model wrote,
  `npm install`, `make` or `cargo test` can still send data out without a card. Since
  0.0.6, starting Claude Code, Codex or a similar coding assistant asks too, from the
  terminal or with the Coding apps tools. It is a guard built on the command parser, not a
  sandbox.
- **Full access** (0.0.5) asks for nothing. The model can run any command, read, change,
  move and delete any file or folder on the computer (a deleted file or folder goes to the
  Trash, and the app keeps a copy of each file the model changes or deletes, so a reply's
  file changes can be undone, but a command's effects cannot), use the browser and the accounts you are logged in to, and hand tasks to Claude
  Code or Codex, which then work online with your account. Only the hard limits
  remain: a tool that is off stays off, and the app's own folders (its database, logs and
  install folder) and the folders where the system keeps saved keys stay out of reach of
  its file tools.

Since 0.2.0, switching a chat to Allow all or Full access, or saving either as the start
mode, takes effect without a confirmation, and a saved Full-access start mode is applied
at launch without being asked again. Earlier versions asked again at each launch, in case
another program had changed the setting; the owner chose to drop that check.

What Full access means for safety, plainly: prompt injection is no longer stopped by an
approval card. A web page, a file or a tool result that tricks the model can make it do
anything your account can do, without asking. The app still marks such content as data,
but a model that follows it anyway is not stopped. A command that names the app's folders,
or deletes or moves a folder that holds them, is refused in every mode, also through `~`,
environment variables and wildcards. But the app reads only the command line: a program
the model runs, or a command that builds the path from pieces, can still read the app's
database or ask the system keychain for your keys, as any program you run can. On Windows
any program you run can read Credential Manager entries without a prompt. Use Full access for a task you watch, with a model you trust, and switch it off
afterwards (one click). Calls that ran this way are in the audit log as "allowed by Full
access".

What the 0.0.6 features reach in each mode is in their own sections below: [other apps
using the loaded model](#other-apps-using-the-loaded-model), [Claude Code and Codex from a
chat](#claude-code-and-codex-from-a-chat) and [reverse engineering](#reverse-engineering).
Model settings, Fine control, the usage line and the folder chip are not tool actions: no
approval mode lets a tool change them through the app (a program the terminal runs has your
rights, as above).

## Files

Tools only reach folders you approved, for all chats or for one. The app's own data
folder, its install folder and the agent browser's profile are never reachable, whatever
you approve. Every path is checked lexically first (so a network path such as
`\\server\share` is refused before Windows tries to connect to it), then resolved through
symlinks and junctions and checked again, case-insensitively where the volume is.
In Full access the approved folders are the whole computer; the app's own folders stay
out of reach, a folder that holds one of them is never moved or deleted by the folder
tools, and listings and searches do not go into them.

Since 0.0.6 the chat header shows which folders the tools can use: the chat's working
folder ("harnessUI + 2 more"), "No folder · Choose", or "Whole computer" in Full access. Its
menu lists the full paths, with hidden characters shown as visible escapes. In Allow all it
says that terminal commands are not held to these folders; in Full access it says that a
program the terminal starts could still reach harnessUI's own folders.

## Website capture (0.0.7)

`browser_capture_site` saves a copy of a web page's front end so a model can study its
design and rebuild it with your own content. The tool's description tells the model it is
not for reproducing other people's logos, brand names or sign-in pages; nothing in the app
can check what a model then does with the copy.

- **What it saves, and where.** Into a new folder inside a folder you approved (never
  overwriting anything): the page as shown, every style sheet, the pictures, fonts, icons,
  Lottie animations and small videos the page loaded, its scripts as `.txt` files,
  `animations.json`, screenshots and `report.md`. At most 300 MB and 2,000 files, and no file
  over 25 MB; what was left out is listed with the reason. Saving is a write: in Ask first a
  card says what, where and how much, and *Allow this tool in this chat* covers that site into that
  folder only. A folder outside the approved ones, the app's own folders and skill folders
  are refused in every mode; a `.git`, ssh or autostart folder always asks. The folder is
  checked again just before writing, every file is created new, and file names come from
  the app (lower-case letters, digits, `-`, `_`, `.`; no Windows device names; at most 80
  bytes), never from the website.
- **Network rules.** The page opens in the agent's own browser with its own profile, so
  your sign-ins and cookies are never used. While the capture runs, every web request of
  that browser (pictures, fonts, scripts and style sheets too, not only pages) is paused and
  checked like a page load: http and https only, nothing on loopback, private, link-local
  or other blocked addresses, judged on the address the name resolves to. That includes
  the requests of the page's workers: a shared worker's are paused on its own debugging
  session before it may run, a dedicated worker's where the browser pauses them, with its
  page's. **Service workers do not run during a capture**: the browser accepts the request
  checks on one but does not apply them to a service worker that a site installed earlier
  and that starts again (tried in Chrome 153), so every service worker that starts during
  the capture is kept waiting and stopped when it ends; the report says that anything the
  page would have had from it is missing. Shared and service workers that already run when
  the capture starts are stopped first, because what they hold came from requests that
  were never checked one by one. If one cannot be stopped, or a shared worker's requests
  cannot be paused, the capture stops and saves nothing. Only responses to
  requests that passed those checks are saved, and a response that reached the browser from
  a blocked address on a direct connection is refused even if the name looked public when
  it was checked. The capture only reads: it never clicks, types or submits, so no form is
  sent; the site's own scripts run in the agent's browser while the page is open, as on any
  visit.
- **Connections those checks cannot see.** The browser's request checks see web requests,
  not WebSocket, WebTransport or WebRTC connections. During a capture the page being
  captured (its documents, including frames' documents where the browser lets the app
  change them and a redirect without a `Location` that the browser shows as a page, and its
  workers' scripts) gets an extra policy that refuses WebSocket
  connections, so a page cannot read a device on your network through one. The tab, its
  frames and its workers, and any shared or service worker, are also watched: if a
  WebSocket, WebTransport or direct-socket connection starts anyway, the capture stops and
  saves nothing, because what came over it could be from your own network. **WebRTC cannot
  be blocked or watched this way**: a page can still use it while it is open (in the
  capture as in normal browsing), for example to probe addresses on your network; nothing
  received over it is told apart in the copy. A WebTransport connection to a public address
  is not refused by that policy (it is stopped by the watch above). Current Chrome and Edge
  also refuse, by themselves, a public page's connections to private and local addresses
  (their Local Network Access check, with permission prompts denied in the agent's browser);
  older browsers do not.
- **The copy runs nothing and loads nothing from elsewhere.** `index.html` is built in two
  steps. The page script copies the page into an inert document, without scripts, frames'
  contents, embedded objects, event handlers and `javascript:`/`file:` addresses. Then the
  app parses that HTML again exactly as a browser opening the file would (so elements a
  page disguised, a replaced root or an attribute named like a tag become the real thing)
  and cleans the tree: no `script`, `noscript`, `iframe` (kept as an empty box), `embed`,
  `object`, `frame`, `base`, SVG `foreignObject` or animations that set an address, no
  `<meta>` but the copy's own policy, character set and description, no `<link>` but style
  sheets and icons saved in the copy, no event handler or made-up attribute, no attribute
  that sends something. Every address of a picture, style sheet, font or video must name a
  file saved in the copy's own `assets/` or `styles/` folder, by a relative address that stays
  in the folder (a picture may also be a `data:image/` address); anything else, including
  `file:` and `//host` addresses (on Windows a network share, which would send your Windows
  sign-in hash) and every web address, is removed. Links keep only `http(s)`, `mailto:` and
  `tel:` addresses. CSS in the page and in the saved style sheets is read with a real CSS
  tokenizer (escaped names included) and held to the same rule; inside `image-set()`,
  `image()` and `cross-fade()` only literal addresses and plain values are allowed, so
  anything else there (`var()`, `env()`, `attr()` or a function the list does not know)
  makes the whole value blank. `index.html` and every saved style sheet start with a UTF-8
  byte order mark and carry no leading `@charset` and no control characters other than tab
  and line ends, so a browser reads them as the UTF-8 that was checked (a sheet declaring
  ISO-2022-JP, for example, could otherwise hide an address in what the check read as a
  comment); CSS in saved SVG pictures and in the page's own style attributes loses the same
  characters. A file asked for as a picture or icon is kept only when its first bytes are a
  picture format the copy keeps (PNG, JPEG, GIF, WebP, AVIF, SVG, ICO or BMP). The result is written with a
  real `<html><head>` whose first child is a policy that allows no script, loads nothing
  from the internet and sends nothing, and a last check parses the output once more: unless
  the root is `<html>`, the policy is the first thing in the head and cleaning it again
  changes nothing, the copy is not saved (the capture's folder is removed again). SVG
  pictures are parsed as XML and written again with only drawing elements from a fixed list,
  without handlers and with only fragment or `data:` picture addresses; a picture that is
  not well-formed or declares a document type (whose entities could hold markup) is left
  out. Scripts are saved as `.js.txt`, because a `.js` file runs when double-clicked on
  Windows.
- **What the model reads.** The report quotes page text (titles, headings, labels) as data:
  one line, quoted, invisible and direction-changing characters shown as escapes, and the
  characters that could start a link or markup escaped. It reaches the model as untrusted
  tool output like any page.
- **Limits.** A capture can save whatever a public page shows, including other people's
  pictures and text; what you do with the copy is up to you. Only what is fetched during
  the capture is checked: what a site stored in the agent's browser on an earlier visit
  (its storage and caches, from requests normal browsing does not check one by one) can
  still reach the page and the copy, as it reaches the screen in normal browsing. A stopped
  capture can leave a partly saved folder.

## The agent's browser (0.6.0)

- **A browser per chat.** By default, each chat opens its browser tabs in its own memory-only
  browser context (`Target.createBrowserContext`). Cookies, sign-ins and cached pages in one chat
  are never seen by another, and are forgotten when the chat is deleted, when the agent's browser
  restarts or when the app quits. Downloads remain refused in every context (`Browser.setDownloadBehavior`
  with `deny`).
- **Keeping sign-ins.** A chat can turn on **Keep sign-ins for this chat** in the Tools panel to
  use the app's saved browser profile on disk instead; only chats with that switch on share that
  profile, while still seeing only their own tabs. **Clear saved sign-ins** in Settings → Browser
  stops the agent's browser, waits for it to exit and removes only the app's own `browser-profile`
  folder inside the app's data folder (it checks the path against the app's own folder and never
  follows a symbolic link).
- **The address the browser really reached.** In addition to checking every document URL before
  the request goes out, the app enables `Network` events on every page and out-of-process frame
  session and checks `response.remoteIPAddress` and `remotePort` on `Network.responseReceived`
  (and redirect responses). If the browser actually connected to a loopback or private-network
  address that the chat's policy refuses (for example through DNS rebinding), the tab is marked
  refused, navigated to `about:blank`, and every page tool for that tab returns a refusal until a
  later navigation passes.
  - **Limits.** A script on the page may already have read the response before the tab is blanked;
    requests made by web workers are not watched outside website capture; behind a system proxy
    (or a proxy chosen by PAC or WPAD on its own port) the check is skipped; a proxy on your own
    network that listens on the page's own port can cause a page to be refused (turn on private
    networks for that chat if you need to reach it).
- **Risky-button words.** The form-submission intent gate checks button labels against whole-word
  risky verbs in English, Spanish, French, German, Portuguese and Italian.

## The terminal is not a sandbox

There is no operating-system sandbox in version 1. An approved terminal command or an
external MCP server runs with your permissions. It can read and change anything you can,
including this app's database (its approved-folder list and audit log). "Changed only by
UI commands" and "append-only" are properties of the app's own code, not of the files on
disk. The terminal's command parser is a guard against accidents and obvious abuse, not
a security boundary, and the app says so when you turn the terminal on.

The parser reads a line the way the shell runs it (0.0.6): a backslash at the end of a line
joins it to the next, and a line with a carriage return in it counts as one the parser
cannot fully understand, so Ask first always asks and Allow all searches all of its text for
the things it always asks about (a harmless line with a carriage return runs there without a
card).
Before 0.0.6, `echo \` followed by a Windows line ending and `rm -rf x` read as a single
`echo` command: a grant for `echo` covered it, and Allow all ran it without a card.

**Commands that start a coding assistant (0.0.6).** In Ask first and Allow all, a command
line that starts Claude Code, Codex or a similar program, or carries a flag that turns off
their permission checks, asks with *Allow once* and *Deny* only and counts as sending data
out. In Full access it runs. The rule looks through wrappers (`env`, `timeout`, `sudo`,
`cmd /c` and many more), package runners (`npx`, `uvx`, `pipx run`, …), words such as `run`
and `exec` of other programs, wildcards, braces, variables set on the same line and names
split over two lines. It reads the text of the line, so it is a guard, not a sandbox. These
stay unseen by design:

- a copy of such a program under another name, or a link to it;
- a name built from pieces, kept in a file or a script, or passed in from outside the line;
- a program named by a setting (`git -c core.pager=claude`);
- a project's own script or task (`make claude`, `npm run claude`);
- a program that runs on another computer (`ssh host claude`);
- a program not on the app's list that runs the next word it is given without `run`,
  `exec` or `--` before it;
- some wildcard patterns that fix too few letters of the name
  (`uv run ~/.local/bin/??????`), and a few such patterns after options that take two
  values or after another program's own subcommand. The full name in those places is seen.

## External MCP servers

Adding a server shows a warning that it runs with your permissions, and the
acknowledgement is recorded. Every call to it goes through the policy engine. Its tool
descriptions and hints are untrusted: a server saying a tool is read-only never skips a
prompt. New tools, and tools whose name, description or schema changed, start disabled.
Servers get a short allow-list of environment variables plus the `env` from their config,
not your whole environment. Every value in `env` and `headers`, and credentials found in
arguments and URLs, are moved to the system keychain when you add the server; the saved
config keeps `${secret:…}` placeholders, resolved only when the server starts. Removing a
server deletes its secrets. An approval for an external tool is bound to that tool and those
exact arguments (or the whole tool, if you ticked "allow any arguments"); a tool that
changed since you reviewed it is switched off again and loses its grants. When a
server needs you to sign in (OAuth, since 0.7.0), you do so in your own browser, only after you
press **Sign in**; its tokens are kept in the system keychain.

## Other apps using the loaded model

*Settings → Other apps → Let other apps on this computer use the loaded model* (0.0.6,
experimental, off by default) lets Claude Code, Codex and the Claude app use the model
loaded in harnessUI. Only you can switch it on: no tool or model output reaches the switch,
the port or the key, in any approval mode.

- harnessUI answers on `127.0.0.1` only, on a port picked at random the first time and then
  kept. llama-server stays behind it on its own random port with its private key.
- Every request needs the sharing key. It is kept in the system keychain, shown only when
  you press *Show key* (and, while sharing is on, handed only to a Claude Code or Codex run
  from a chat that is set up for this port; see the next section), and *Make a new key*
  replaces it (the old one stops working at once). The key, the address the request was sent to and the absence of a web page's
  `Origin` header are checked before anything else is read, so web pages cannot use the
  model.
- Requests are rebuilt, not passed through: only the fields each API defines, at most
  32 MB, a capped answer length, and pictures, audio, video and files only inline, never as
  a link the model server would fetch. WebP pictures are turned into JPEG or PNG by the same
  separate helper as in chats, at most 32 in one request. At most 64 connections at once;
  one that never sent the key gives way first.
- Answers have their timing and cache figures removed, because those could show how much
  of a request matches what your own chats sent. The model file's path never appears.
- Every request that asks the model for an answer is one row in the audit log (server
  `other-apps`), with what the app says it is and the token counts, never the request text.
  Token counting writes at most one row a minute, and the list of models, which harnessUI
  answers itself, writes none. Requests without the key are only counted on the page.
- The approval mode does not change sharing: it is not a tool action. What the other app
  then does is up to that app and its own permission settings; harnessUI's approval cards
  do not cover its tools.

What it does not protect against:

- Setting an app up stores the key as plain text in that app's settings, so a program that
  can read those settings can use the model while sharing is on.
- While harnessUI is closed or sharing is off, another program on this computer could take
  the port, pretend to be harnessUI and receive what that app sends, including the key.
  The setup card says so.

## Claude Code and Codex from a chat

The *Coding apps (experimental)* group in a chat's *Tools* panel (0.0.6) lets the local
model hand a task to Claude Code or Codex installed on this computer. It is off in every
new chat, and helpers (subagents) never get it.

- When you switch the group on, the app finds the programs without running them and shows
  their full paths. A program inside an approved folder is refused (a project could have
  put it there), and before each run the file must still be the same file.
- **Ask first and Allow all:** every hand-off shows a card with *Allow once* and *Deny*,
  even after *Allow this tool in this chat* and whether or not the model read outside content. The
  card names the program, the folder, what the app may read or change, that the task runs
  online with your account and uses your plan or credit, and that what the program reads is
  sent to Anthropic (Claude Code) or OpenAI (Codex). When the program is set up to use the
  model in harnessUI, the card says the task goes to your local model instead. That needs
  sharing switched on and working now, and the program set up for `127.0.0.1` and the port
  sharing uses, as the setup steps write it. A program set up for harnessUI while sharing is
  off or not working, for the same port under another name such as `localhost` (which can
  reach another program listening on `[::1]`), or for any other port on this computer (such
  as the port sharing used before you changed it) is not asked. So harnessUI never starts a
  program it has found set up to send its task to a port on this computer that harnessUI
  does not serve.
- **Full access:** it runs without a card. The checks above still apply, and the working
  folder must be one you approved.
- The task is handed to the program privately, never on its command line, where other
  programs could see it, and the command line itself is fixed. Claude Code may only read
  files in the chat's working folder (or read and change them there, if the model asks to
  edit), and its own commands and the scripts it can be set up to run by itself are
  switched off. Codex runs in its own sandbox: it can read files elsewhere on this computer
  that you can read and, when the model asks to edit, change files in the working folder and
  the temporary folder and run commands inside that sandbox. No switch that turns off their
  permission checks can be added. On Windows, Codex's sandbox has not been tried.
- Their answer is outside content, shortened like any other tool result.
- Secret-looking environment variables (keys, tokens, passwords) are not passed to them,
  with one exception: a program set up to use the model in harnessUI at `127.0.0.1` on the
  port sharing uses now gets the sharing key, from where harnessUI keeps it, in the one
  variable its own setup reads it from, and nothing else.
- Writing to the settings of Claude Code or Codex asks in Ask first and Allow all, whichever
  tool does it (see *Always ask* above).

Once started, Claude Code and Codex keep their own limits; harnessUI only chooses the
command line. Codex was never run while this feature was built. Stop ends the program and
what it started; something it started to run on its own in the background can keep running.

## Reverse engineering

*Settings → Reverse engineering* (0.0.6) downloads rea, a free tool that looks inside
program files, with Node.js to run it and a decompiler: Ghidra with Java on Windows, Kuna
on a Mac. Nothing comes with the installer, and nothing is downloaded until you click
*Download* there, after the licences are shown. After that it works without the internet.

**Every download is checked.** Each download's address, size and checksum are built into
the app (`reverse.lock.json`) and checked before anything is unpacked. Unpacking refuses
files that would land outside the folder, devices and, on Windows, links, and leaves no
program that other users of the computer could change. Where the publisher signs its files
(rea, Node.js, Java), the signature was checked too when the app was built; for Ghidra the
check is the checksum GitHub publishes. Kuna's releases are not signed, so its checksum
comes from the file as first downloaded. A release build offers a part only when every check
its publisher offers has been recorded. Ghidra's checksum on GitHub could not be read where
0.0.6 was built, so a CI run of this project (run 43380365172) read it and saved what GitHub
answered; it matched, and it is recorded with that run's address, so a release build offers
Ghidra. A check is recorded only from a record that names a CI run of this project. Every
release build reads Ghidra's checksum on GitHub again before anything is built, and stops if
it no longer matches.

**Files only.** The model gets 37 rea tools. Each reads one file or folder the model names
(in Ask first you approve it on a card; in Allow all and Full access it opens without one,
see below): what a program is made of, its text and functions, and readable code worked out
by the decompiler. None runs the file, attaches to a running program, debugs, records the
screen or the network, or writes outside rea's own folder. rea has about 140 more tools that
do some of those things; only the app's list keeps them from the model, and it is checked
twice before anything reaches rea. rea, its programs, its cache and its home folder sit
inside harnessUI's own data folder, which the file tools never reach and no rea tool may be
pointed at, in any mode.

**What it reaches in each mode:**

- **Ask first:** opening or checking a file asks (*Allow once*, *Allow this tool in this chat*,
  *Deny*). *Allow this tool in this chat* covers rea opening other files in that approved folder in
  this chat, nothing else; a grant to read files does not cover rea, and the other way
  round. Further questions about the file already open need no card.
- **Allow all:** files in the chat's approved folders open without a card.
- **Full access:** any file on the computer opens without a card.
- **In every mode:** harnessUI's own folders, the system's key stores, network paths,
  devices and pipes are refused without a card, and so is a folder that holds harnessUI's
  folders. Outside Full access, a path outside the approved folders, or a folder holding a
  link that leaves them, is refused too. A folder is checked entry by entry (at most 50,000
  entries and 32 levels) before rea sees it. Reading outside content adds no card, because
  no rea tool sends anything out.

Dropping a program file on the message box only writes its path into your message. This
works for a file in the chat's folders, and in Full access for any file outside harnessUI's
own folders. A path with hidden characters is never put in.

**Each chat keeps to its own file.** The file open in rea, and the results it gave, belong
to the chat that opened it; another chat cannot read them. Right before rea reads a file,
the app checks once more that it is the same file and still inside the chat's folders.
rea's output is outside content: it is marked as data, shortened like other tool output,
and the paths of harnessUI's own folders in it are hidden.

**rea is kept quiet.** It starts with almost none of your settings: no proxy settings, and
its home and temporary folders inside harnessUI's data folder. On Linux, Ghidra cannot work
from there (that folder is under `~/.local/share`), so its temporary files go to a private
folder of harnessUI's in the system's own folder for your session (`XDG_RUNTIME_DIR`), which
only you can open, the file tools never reach, and harnessUI removes whenever rea stops or
the app starts. It never runs its own setup,
so it writes nothing into the settings of Claude Code, Codex or other apps. Ghidra's
analyser that looks up debugging-symbol files is turned off. On a Mac it never starts before
Apple's command line tools are installed, so Apple's install window cannot appear in the
middle of a chat. A CI workflow is set up to run rea with the real decompilers (Ghidra on
Windows, Kuna on macOS, both on Linux) and to fail if they try to reach another computer.
On Linux it watches every program the contract tests start, name lookups included; on
Windows it blocks and watches Node.js, Java and Ghidra's decompiler; on macOS it blocks and
watches the contract tests' TCP and UDP traffic. One more check, of the app's own call path
with rea and Kuna, runs on Linux and macOS outside these watchers. It runs every night on
GitHub, on Linux, Windows and macOS.

**Limits:**

- rea, Node.js, Kuna, Ghidra and Java run with your rights, like any tool server you add.
  The app decides which rea tools exist and which files they are given, not what those
  programs could do.
- A decompiler reads a hostile file in full. A file made to attack Kuna or Ghidra could take
  it over, and it would then have your rights and network access. Open programs from people
  you don't trust only on a computer you can wipe.
- If harnessUI crashes, Kuna or Java can keep running for a short while on macOS and Linux.
- On Linux, when `XDG_RUNTIME_DIR` is missing, is not private to you, or has less than
  256 MB free (it gets a tenth of the computer's memory by default, so this happens on
  computers with less than about 2.5 GB of memory), Ghidra's working files (its project and a
  copy of the opened program) go to a private folder in `/tmp` that only you can open; rea
  removes it when it stops. Where the runtime folder is used, the system keeps it in memory,
  so a very large program may not fit there. After Java is stopped by force, a 32 KB file of Java's
  stays in `/tmp/hsperfdata_<your user name>` until Java next starts.
- A link made inside a folder after the folder was checked is not seen until the next
  call. A hard link to a file elsewhere on the same drive looks like an ordinary file. A
  network share mounted as an ordinary folder (for example under `/Volumes`) is not
  recognised as one.
- rea may keep a file's results in memory after its folder lost approval, until that chat's
  next call, another chat's open or rea's stop after 15 idle minutes. Every read is checked
  against the folders first.

## Secrets and privacy

- Notices that a picture, video or download finished, or that an approval waits, are generic:
  they never show chat text, prompts, or tool, model or file names, so nothing private reaches a
  lock screen. *Settings → General → Tell me when something finishes* turns them off.
- API keys, the Hugging Face token, MCP secrets and the sharing key are kept in the
  operating system's keychain, never in plain files. The database stores only references.
- No telemetry, no crash upload, no account. (On Windows, a crash of a program the app
  starts is handled by Windows Error Reporting as your Windows settings say; the app itself
  uploads nothing.) With no model downloaded and nothing clicked, the app makes one kind of
  network request: from 0.0.8, the check for updates, shortly after it starts and every 6 hours,
  to github.com (*Settings → General → Updates* turns it off). It carries nothing about you or
  your chats. The only other thing that can start by itself is work you already started: a
  download you did not pause resumes when the app starts, and a cloud video still waiting is
  checked again, with its endpoint's key sent to that endpoint only. A newer version it finds
  is downloaded and its signature checked against the key built into the app, and it is
  installed only when you click *Restart and update*. Every network use is listed in
  ARCHITECTURE.md 13.6. *Settings → What this app contacted* shows every time harnessUI tried to
  reach another computer since it started (when, why, scheme, host and port, kept in memory only,
  never what was sent, never paths or keys, and cleared when the app quits). 0.0.6 adds two of its own, both only when you ask: Compare looks
  up the models you add on Hugging Face, and Settings → Reverse engineering downloads what
  you click. 0.0.7 adds one more, also only when you ask: Models → Installed offers a
  model's image file from the file list saved when you downloaded the model, without asking
  Hugging Face; it asks for that model's file list when you click *Add picture reading*
  (models downloaded before 0.0.7) or *Download the image file*, and by itself only once:
  the next time Installed shows that model after its image file couldn't be read. *Download the image file* downloads it
  like any model file (checked against its published size and checksum, saved only in the
  model's own folder). An image file next to a model is loaded with it, so writing a file
  named like one (a `.gguf` file with "mmproj" in its name) always asks, also in Allow all;
  links next to a model are not followed. A task you let the model hand to
  Claude Code or Codex also leaves this
  computer: that program sends the task and the files it reads to its company (Anthropic or
  OpenAI) with your account, unless it is set up to use the model in harnessUI.
- **Cloud AI companies (0.0.7).** A chat whose model is on an endpoint on the internet, such
  as Anthropic, OpenAI, OpenRouter or abliteration.ai, sends that company everything the
  model reads: your messages, the system prompt and pinned instructions, the files and
  pictures you attach, the tools' descriptions and what the tools return (file contents,
  command output, web pages, screenshots), and with Claude its own earlier thinking (kept in
  memory for each chat and sent back only in that chat; a helper's is its own and forgotten
  when it answers). The
  company's own terms say what it keeps and for how long; OpenRouter passes the chat on to
  the company that runs the model you picked. The chat header shows a *Cloud* mark for such
  a chat, with the host in its tooltip. Only `localhost` and local network IP addresses
  (such as 192.168.1.20) count as not on the internet: a server named any other way, a
  `.local` or one-word name included, gets the mark, because the name leads wherever the
  name server says. Server answers are untrusted data like any model output. On *Automatic*
  a long chat sends at most the company's size with each message (200,000 tokens for
  Claude); a larger size, chosen per endpoint, sends more of the chat each time.
- An endpoint's API key goes only to that endpoint's own address, in the header its API
  uses (`x-api-key` for Anthropic, `Authorization` for the others). A redirect to another
  address is not followed, and a saved key does not follow an edited endpoint to a new
  scheme, host or port: the new address needs its own key, and the old key is removed
  before the endpoint is saved. A keychain that cannot be read counts as holding a key, so
  these rules never pass by default, and a save whose key removal the keychain refuses
  saves nothing. The address is read the same way
  for this check, the *Cloud* mark and the requests, and an address that cannot be read gets
  no key. The key is never written to the database or the logs, and it is removed from every
  error text before the error is shown or stored (every copy of a key of 4 characters or
  more, so a local server's short key too), also from errors inside a reply and from a
  server message cut short across the key. It is never sent over plain http:// except to
  this computer or a local network IP address: the app refuses to save another such endpoint
  with a key and does not use a key saved earlier for one. Over http:// to this computer or
  a local network address a key is still sent (servers there rarely have https), directly
  and never through a system proxy (also for `0.0.0.0`, `[::]` and `localhost.`, which is
  reached as `localhost`, so no name server decides where it goes); anyone who can watch
  that network can read it.
- **Studio (0.1.0).** A local Studio run sends nothing: the prompt, the pictures you add
  and what it makes stay on this computer, and no company sees them. Get models talks
  to Hugging Face (`huggingface.co`, for search, model listings, the headers of model files
  and the model files themselves, with the token you already saved for a gated model, sent
  only to huggingface.co) and the Windows Studio engine comes from GitHub, each only when you
  click: Search, opening a result, or Download. Opening Get models also asks Hugging Face for
  its list of popular models, once for the kind you are looking at (Pictures, Video or LoRAs)
  and once for each other kind you switch to, each time Get models opens.
  Opening Studio or Settings → Studio sends nothing. A cloud run sends the prompt and the
  pictures you add to the company you picked, `openrouter.ai`
  or `api.openai.com`, with that endpoint's key, which you saved in Settings → Endpoints;
  OpenRouter passes it on to the company that runs the model, whose own terms say what it
  keeps. A cloud result comes back from that company, or from the file host it points to,
  which harnessUI reads through the same guarded fetcher as web pages: the key never goes
  to a file host, or to any address but the endpoint's own. Results are kept in the gallery
  folder on this computer (by default `harnessUI/studio` in your home folder), each with a
  record of its settings and its prompt beside it that never holds a key. The prompt is
  never written into a local result's file: the AI label and the engine's metadata do not
  carry it. Studio has no tool: a chat model cannot start a run or read the
  gallery, and a picture reaches a chat only when you click *Send to chat*.
- **Studio's spending rules (cloud runs).** Spending guards are off by default: a daily
  limit (suggested $10), asking before every video, before runs of $1 or more, and when the
  price is unknown are switches in Settings → Studio. Prices are still shown before every
  cloud run. The backend keeps whichever switches are on whatever the window sends: a daily
  limit, counted per calendar day on this computer, means a run that would take today's
  spending past it is not sent, and a run with an unknown price needs $5 of the limit left.
  Deleting a result never lowers today's spending. A run on this computer is free, never asks
  and never counts.
- The usage line under the model name (0.0.6) is read from this computer's own counters,
  only while the window is visible. Nothing is sent anywhere, and the model is never told
  the figures.
- Logs stay on your computer and contain neither prompt text nor secrets.
- **Copies of your chats before an upgrade (0.5.0).** Before an update changes how chats
  are stored, the app may save a copy of the chat file as `app.db.before-<version>`, keeping
  the newest two. Each copy is a whole copy of `app.db` as it was when that upgrade began:
  your chats and everything else the app keeps in that file, but no keys. It sits in the
  same local folder and never leaves this computer: the app sends no copy anywhere. A chat
  you delete stays in these copies until newer copies push them out at later upgrades, so
  deleting the app's data must delete these copies too. They sit in that folder, so removing
  the folder removes them; deleting only `app.db` does not.
- llama-server listens only on 127.0.0.1, on a random port, with a random key per launch.
  The sharing proxy, when you switch it on, listens only on 127.0.0.1 too, and so does the
  voice engine, Voice's own llama-server (0.3.0, see Voice below).
- On Windows the webview runtime's crash reporter is switched off so a crashed page,
  which can contain chat text, is not uploaded. See the known issues in CHANGELOG.md.

## Updates

- Installing an update stops a picture or video being made on this computer, and the update
  box says so before you click. The chat model is loaded again only if the install fails.
  It stops the voice engine too (0.3.0), which starts again the next time Voice speaks; a clip
  being made then is marked as failed.
- From 0.0.8 a release build asks github.com for a newer version shortly after it starts and
  every 6 hours (*Settings → General → Updates* turns that off). As with any visit to a
  website, GitHub sees the computer's IP address with each check and each download; nothing
  about you or your chats is sent.
- Only a file signed with the owner's updater key is installed. The app checks the downloaded
  file's signature against the public key built into it before it offers the update, and
  nothing is installed until you click *Restart and update*.
- The signature also covers the version number: the release build writes the version into
  each update file's signature, and the app refuses a file whose signed version is not the
  one the release's `latest.json` announces, or that carries no version at all. The app
  installs only a version newer than the one running, so someone who could change a release
  on GitHub without the key cannot pass an older signed build of harnessUI off as a newer
  one.
- Someone who had both the private key (with its password) and the right to publish releases
  could send any program to every installed copy, and only your click on *Restart and update*
  stands in the way. The owner keeps the key and its password in a password manager and as
  repository secrets, which reach only the release jobs that need them.

## The webview

The interface runs in a locked-down webview: two explicit capability files, app commands
callable only from the main window, a strict Content Security Policy with Trusted Types,
no shell, filesystem or HTTP plugin, navigation away from the app blocked, and model
output rendered as text and React elements, never as HTML. Images in model output load
only from `data:` or `blob:` URLs, so a model cannot leak data through an image link.
Since 0.1.0 the policy also has `media-src blob:`, so Studio can play a video from a
`blob:` address the webview makes from the bytes the app read from the gallery; no remote
video can play. The notification and window-state plugins are used from Rust only; the
webview has no permission for them.

Since 0.6.5, every webview window is routed to an app-owned refusing HTTP proxy on
`127.0.0.1` (`src-tauri/src/webview_net.rs`) that answers every request with `403 Forbidden`
and never opens an outbound connection: on Windows through WebView2's `--proxy-server` and
`--force-webrtc-ip-handling-policy=disable_non_proxied_udp` arguments, on Linux through
`proxy_url`, and on macOS 14+ through `WKWebsiteDataStore`'s runtime-resolved
`nw_proxy_config` API plus disabling WebRTC on `WKPreferences`. On macOS 13 (or if the local
port cannot be opened) the app still launches and the *Run scripts* notice stays on its open
wording.

## Audit log

Every tool call is recorded with its time, chat, server, tool, full arguments, the preview
you saw, the risk level, the decision and who made it, any note, the result and the
duration. It can be filtered in Settings → Audit log and exported as JSON Lines or CSV.
rea calls and hand-offs to Claude Code or Codex are recorded like any other tool call;
requests from other apps through sharing are recorded under the server `other-apps`,
without their text. Each Studio run (0.1.0) is one row under the server `studio`, tool
`picture` or `video`, decided by you: it keeps the prompt's length only, never the prompt
(and a negative prompt's length only, never its text), and a local run's row names the
model's revision and the Studio engine's build. A finished row is never changed.

Since 0.6.5, deleting a chat redacts all of its audit rows in the same transaction (replacing
`arguments` with a redacted stub carrying a SHA-256 fingerprint and clearing `preview`, `note`
and `result_summary`, while keeping the append-only timestamp, tool and decision record).
New audit rows also cap individual argument strings at 512 characters and serialized JSON
arguments at 4,096 bytes.

## Model files

Model files are parsed in full by llama-server. A checksum proves where a file came from,
not that it is safe. The app pins one llama.cpp build; a llama.cpp security advisory
triggers a new pin and an app release.

Since 0.0.6:

- llama-server never starts another program: its video helper (ffmpeg) is pointed at a
  folder that does not exist, so a crafted picture or video cannot make it run one. WebP
  pictures, which it then cannot read, are turned into JPEG or PNG by a separate helper
  process with a memory and time limit, so a crafted picture cannot take the app down. This
  covers pictures you attach, pictures from tools, and pictures other apps send through
  sharing (at most 32 in one request).
- No llama.cpp program the app starts can launch a debugger when it crashes. On Linux a
  crash used to start one found on `PATH`, a program the app did not choose.
- *Where the model goes* is measured with llama.cpp's own `llama-fit-params`, only for the
  pinned build, which reads the model's layout without loading it.
- Model settings and Fine control values are typed choices from fixed lists and ranges, and
  they are checked again when read back from settings, because another program could have
  written them. Only numbers from those choices reach llama-server's command line.
- What a model is good at, in Compare, is quoted from the publisher's own model card. What
  an uploader writes on Hugging Face is shown as plain text with hidden characters made
  visible.

## Running programs: the Studio engine (0.1.0)

Studio's local pictures and videos are made by one more program, the Studio engine
(stable-diffusion.cpp's `sd-cli`), at one pinned build: the Windows pack pinned by size and
SHA-256, the Mac build by commit with its three submodules, built in CI and, once the Apple
Developer ID exists, signed and notarized with the app (README, Signing; until then it is
ad-hoc signed like the app). It is not part of the Windows installer: it downloads with your
first local model, from GitHub only, into its own folder, never the chat model runner's.

- One engine process runs per job, through the same spawn helper as llama-server: its own
  process tree, which Stop kills whole, and almost none of your environment (no proxy
  settings, no keys). There is no engine server listening on any port.
- Its arguments come from typed fields only: a fixed flag for each model part, numbers, and
  words from fixed lists. Nothing you type, and nothing in a model's listing, becomes a
  flag. The prompt is never on its command line, where other programs could read it: it is
  written to a file in the run's folder, which is deleted when the run ends. A local prompt
  may be at most 16,384 characters, so the child-safety check reads all of it; a negative
  prompt may be at most 262,144 characters; and no prompt can be longer than 1 MiB.
- Studio reads `.safetensors`, `.sft` and `.gguf` model files, plus a tokenizer's `.json`.
  Pickle files (`.ckpt`, `.pt`, `.pth`, `.bin`) can run code when they are loaded, so Studio
  never reads, parses or runs them: it offers them only as a plain file download for another
  app, with *Download file anyway*. Every file Studio downloads is checked against its
  published size and SHA-256, and the model file is checked by its own header, its tensor
  table, after download and before every run, so a file whose name lies is never run. As
  with llama-server, a checksum proves where a file came from, not that the engine parses
  it safely.

## Reading and adding model files (0.2.0)

Studio runs any Hugging Face picture or video model its engine can run, and LoRAs. To tell
what a file is, it reads the file's header (its list of tensor names and shapes), never the
weights, and never runs anything in it.

- A file on Hugging Face is read only when you open its repository or a result, with HTTP
  Range requests on the address pinned to that revision. The token you saved for gated
  repositories goes only to huggingface.co, never to the file host it redirects to, and a
  redirect to any other site is refused. Reads are capped: a safetensors header of at most
  100 MiB, at most 64 MiB of GGUF metadata and tensor table, and at most 24 files for each
  repository you open. A larger header is refused, not read.
- What a header says is untrusted. It is read as plain bytes and text, never executed and
  never used as a file name or path. `.ckpt`, `.pt`, `.pth` and `.bin` files can run code
  when they are loaded, so they are never opened, not even to read a header: Studio says
  "Studio can't read .ckpt files".
- Every file Studio downloads is pinned to its repository, revision, size and SHA-256 and
  checked against the SHA-256 Hugging Face publishes. A file that publishes none is never
  offered for a set-up.
- *Add a model file* reads a file on this computer the same way. You choose whether Studio
  copies it into its own models folder (`@imported`) or uses it where it is. It is never
  moved, and it is never deleted unless it is Studio's own copy: Studio deletes nothing
  outside its models folder.
- Studio's LoRAs are kept in one folder, `@loras`, in the models folder, and the engine reads
  them by their names in that folder. Typed text never reaches the engine as a tag: the
  `<lora:...>` and `<image:...>` markers in a prompt are removed, and Studio writes the tags
  of the LoRAs you attached. A LoRA's file is never run.
- *Set it up yourself* runs a file with a recipe you chose, which nobody has tested for that
  file; the run is marked "untested set-up". A model that may not fit this computer shows a
  warning and may fail or be very slow, but it is not stopped.

## Content: what Studio makes (0.1.0)

- Before the first local download Studio shows a note once, and records that you read it:
  "Local models run only on your computer. No company checks your prompts or pictures.
  Don't create sexual images of children, or sexual or intimate images of real people
  without their consent, and don't impersonate people. These are crimes in many countries.
  Each model's licence and use policy also applies." It can be read again from Get local
  models and Settings → Studio. The download dialog shows the licence for each part.
  Hugging Face enforces publisher access requirements for gated repositories.
- A small prompt check that is always on refuses a local prompt that pairs sexual words
  with words for children ("Studio won't make this."). It is a narrow check, not a filter,
  and nothing is retried. Cloud companies apply their own filters; a refusal is explained
  in plain words and never retried.
- Every local picture and video carries a label in its own file saying it was made by AI
  (XMP `DigitalSourceType = trainedAlgorithmicMedia`, harnessUI's version, the model and
  its revision, a unique id and the date), and never the prompt. Cloud results are kept
  exactly as the company sent them.

## Voice (0.3.0)

Voice turns text into speech with local voice models, and makes voices from your own
recordings for the models that clone a voice. The text you type, your recordings, the voices
you make and the clips never leave this computer. The app contacts Hugging Face only to search
for and download voice models, as the chat's and Studio's Models screens do: when you press
Search, open a result's page or click Download (ARCHITECTURE.md 13.6). Opening Voice, Get
models or Settings → Voice sends nothing, and neither does making a clip or reading a reply
aloud.

- **Consent.** Before a voice is made from recordings, *Make a voice* shows this statement,
  which you must tick: "This is my voice, or I have the speaker's permission to clone it. I
  won't use it to pretend to be someone or to deceive people." Beside it: "Cloning a public
  figure, or anyone who has not agreed, is not allowed." The backend refuses a voice made
  with any other version of the statement, and keeps the version, its words and the time with
  the voice. It records what you agreed to; nothing checks whose voice a recording is.
- **The AI label.** Every clip is a WAV file that says in itself that it was made by AI. So
  is every sound read aloud, though that sound is not saved. Each one's `LIST` chunk of type
  `INFO` holds `ISFT` "harnessUI" and `ICMT` "Made with an AI voice". It never holds the
  text. Voice saves WAV files only.
- **The voice engine.** Voice runs its models on a second llama-server of the same pinned
  build, started by the app the way the chat model's is: it listens only on 127.0.0.1, on a
  random port, with a key made for each launch, and only the app's Rust code talks to it (the
  window never learns the port or the key). It is given only the model's two files, the text
  of each piece, and a built-in voice's name or, for a voice of yours, its reference
  recording. It stops after the minutes set in Settings → Voice (5 by default), when the app
  quits and before an update installs, and the next start of the app stops one a crash left
  running.
- **Your recordings are untrusted input.** *Make a voice* reads MP3, WAV, FLAC or Ogg Vorbis
  files (not M4A: its sound is AAC, which is not free to use), with Symphonia and rubato,
  libraries written in Rust, one file at a time in the whole app. Only a real file is opened,
  never a device or a pipe. A file over 524 MB is turned away before a byte of it is read,
  reading stops at 30 minutes of sound, a broken stretch of a file costs only itself, and a
  panic in the readers counts as a broken file. The recordings are not kept: a voice keeps a
  reference of 5 to 15 seconds built from them, in the Voice folder, and the SHA-256 and
  length of each recording, never its path or its name. 0.3.0 keeps no transcript.
- **Logs.** No log line, error, event or debug output holds the text you typed or had read
  aloud, a voice's name, a transcript, or the path or name of a recording: clips and voices
  are named by id. The pinned engine's own log holds no request text.
- **No filter, no tool.** Studio's picture prompt check is about pictures and is not applied
  to Voice's text. Voice has no tool: a chat model cannot make a clip or a voice or read the
  Voice folder, and Voice writes no audit row.
- **Voice model files** are parsed in full by the voice engine, as any model file is by
  llama-server (Model files above). Before a download or an add, the app reads only their
  headers, as plain bytes, never run and never used as a path: on Hugging Face the first
  64 KiB of a speech file, with Range requests on the address pinned to that revision and the
  token you saved only to huggingface.co. Every file downloaded is pinned to its repository,
  revision, size and SHA-256. *Add a model file* copies a file into the models folder
  (`@imported`) or uses it where it is, and never deletes a file you brought.
- **The Voice folder belongs to one install.** Clips and voices are kept in the Voice folder,
  by default `harnessUI/voice` in your home folder (Settings → Voice can change it). At
  start-up the app removes a voice's reference that its own database has no voice for (left
  when the app closed while saving a voice), and a clip's sound file that its own database has
  no clip for, once that file was last written more than 10 minutes before. That includes the
  file of a clip deleted while it sat in an earlier Voice folder (removed at the first start-up
  that finds Voice using that folder again) and a clip another install sharing the folder
  wrote. So point only one install at a Voice folder: two installs that share one can remove
  each other's voices and clips. In a folder taken over from another copy (*Use this folder
  here*) such files are moved to a `set-aside-…` folder in it instead, never removed.

## Speaking instead of typing (0.4.0)

The microphone button in the chat's message box and in Voice's box, and Ctrl+Shift+Space
(⌘ Shift Space on a Mac) held in either box, turn your speech into text on this computer. The
words go into the box for you to check; nothing is sent by itself. Recordings are not kept.

- **The microphone** is asked for only when you press the button or hold the keys, and let go
  as soon as the recording ends (at most 5 minutes). The app allows it only for its own main
  window's page and refuses it to anything else; your system's own switch still applies
  (Windows: Settings > Privacy & security > Microphone; macOS asks, with the app's reason).
  A chat model cannot start the microphone: there is no tool for it.
- **On a Mac.** The app runs with macOS's hardened runtime, under which macOS refuses the
  microphone, without asking, to a program whose signature does not declare it. The app's
  signature declares one entitlement, the microphone (`com.apple.security.device.audio-input`),
  and nothing else; 0.4.1 declared none, and the owner found that macOS never asked. The build
  signs the four engines beside the app (llama-server, llama-fit-params, sd-cli and
  ggml-rpc-server) the same way, though none of them uses the microphone, and macOS checks a program the app starts
  against the app's own microphone switch: once you allow harnessUI, an engine taken over by a
  malicious model file could listen without macOS asking. While the Mac app is ad-hoc signed,
  macOS may ask again after each update.
- **Nothing is written to disk.** The sound is held in memory from the press until the words
  come back, then dropped. No transcript is kept. The words stay on this computer until you
  send them as part of a message, like anything you type.
- **The speech engine.** The speech model runs on a third llama-server of the same pinned
  build, started the way the chat model's is: it listens only on 127.0.0.1, on a random port,
  with a key made for each launch, and only the app's Rust code talks to it. It is given only
  the model's two files and the sound to turn into text. It stops 5 minutes after its last
  use, when the app quits and before an update installs.
- **Getting the model.** Qwen3-ASR 0.6B is a one-time download in Voice → Get models, pinned
  to its repository, revision, size and SHA-256 (ARCHITECTURE.md 13.6). Recording and turning
  speech into text send nothing.
- **Attached audio files are untrusted input.** *Turn into text* reads MP3, WAV, FLAC or Ogg
  Vorbis files in memory with Symphonia, a library written in Rust, one file at a time in the
  whole app. A file over 32 MB is refused before it is read, and sound over 10 minutes is
  refused. The file is never sent with the message.
- **Logs.** No log line, error, event or debug output holds the sound, the words heard or the
  name of an attached file; logs hold sizes and seconds only.

## Talk (0.4.1)

Talk, the button beside the microphone in the chat's message box, is a spoken conversation in
the open chat: it listens, sends what you said as a message when you stop talking, reads the
reply aloud and listens again. It adds no backend command: it uses the speech engine above and
the voice engine of Voice, through the same commands as the mic button and Read aloud. Talk
keeps no audio and no transcript.

- **The microphone** is open only while Talk is on and not paused (or while the mic button
  records; the two never use it at once). Talk asks for it when it starts and lets it go when
  it ends or pauses: on End or Esc, another chat, leaving the chat, opening Models → Compare,
  after 60 seconds with nothing said, or on a failure. The microphone rules above apply: only
  the app's main window may use it, and your system's own switch still decides.
- **The sound is never written to disk or sent anywhere.** Each stretch of speech is held in
  memory until its words come back from the speech engine on 127.0.0.1, then dropped. The words are
  sent as a chat message and kept like anything you type; no transcript is kept anywhere else.
  When a send is refused, the words go into the chat's message box instead, in memory like
  anything typed there, for you to send or delete.
  The reply is read aloud the way Read aloud reads it, and nothing read aloud is kept. Talk
  writes no log line with the sound or the words heard.
- **Approvals are never answered by voice.** While an approval card for the chat is on screen,
  nothing heard counts, and Talk waits until every card is answered by click. Nothing Talk
  hears can answer a card, and a chat model cannot start Talk: there is no tool for it.
- **Words are sent without a check.** Unlike the mic button, which puts the words in the box for
  you to check, Talk sends what it heard. Anything said near the computer while Talk listens can
  reach the chat's model, which is a cloud company if the chat uses one. A tool the reply then
  calls still asks as the chat's approval mode says. While the chat is in Allow all or Full
  access, where few questions or none come before a command, the panel says so in a line of its
  own, with a button that puts the chat back in *Ask first* (0.5.0); Talk still starts in those
  modes. Started before any chat is open, Talk has no chat to switch yet: the line then shows the
  mode new chats start in, without the button, since the chat its first words make starts in that
  mode.
- **The reply's own sound.** With speakers, the microphone can hear the reply. While it plays,
  and for 300 ms after, Talk needs a louder and longer sound to start hearing, and drops a short
  sound (under 0.8 s, fewer than two words) heard then, so the reply rarely sends itself as a
  message. Headphones avoid this. Talk has not yet been tried with a real microphone.
- **The pause setting.** *How long a pause ends my turn* (Settings → Voice, since 0.5.0) is stored
  on this computer with Voice's other settings and holds no audio: it only sets how long Talk
  waits in quiet before it sends what you said.

## Chat export (0.5.0)

*Export chat…* (in the chat header's *More* menu) and *Export all chats…* (*Settings → General →
Your chats and data*) turn stored chats into Markdown files, offline web pages or printed PDFs on
this computer, with no network use.

- **Exported web pages run no script and load nothing.** Every `.html` page begins with a strict
  Content Security Policy (`default-src 'none'; img-src data:; style-src 'unsafe-inline'`) and
  `<meta name="referrer" content="no-referrer">`. Raw HTML from messages is escaped as text, only
  `http://` and `https://` links become clickable links (with `rel="noopener noreferrer"` and
  attribute escaping), and attached pictures are embedded as `data:` URLs within a size budget.
  Printing from the main window sets the page into a sandboxed hidden `<iframe>`
  (`allow-same-origin allow-modals`, no `allow-scripts`) through a dedicated Trusted Types policy
  (`harnessui-export-print`) that accepts only HTML starting with that exact five-line head.
- **No secrets or app folder paths.** Exports never read the keychain, never include system prompts
  or tool images, keep `${secret:…}` placeholders as written, strip local paths from `local:` model
  names, and replace the app's own data folder paths in exported text with `(the app's folder)`.
  Export destinations cannot point inside the app's own folders.
- **One temporary print page outside the app's folders.** When PDF export opens the system browser
  (always on macOS, and on Windows or Linux when the webview cannot print), the page is written to
  `~/Library/Caches/<identifier>/exports` on macOS, `%TEMP%\harnessui-export` on Windows, or
  `~/.cache/<identifier>/exports` on Linux (mode 0700 on Unix), outside every app data folder. Only
  prior `chat-<digits>.html` files inside that folder are removed before writing the next page.
- **Artifacts in a `<name> files` folder.** When Markdown export includes attached files and
  artifacts, HTML and SVG artifacts are written into `<name> files` as the model wrote them (the
  same as *Save to file…*). Opening such a `.html` or `.svg` file directly in a browser runs its
  scripts there; in the exported web page itself, HTML and Mermaid artifacts are shown as code
  blocks and SVG artifacts as `<img>` pictures, which run no script.

## My computers (0.6.0)

*Settings → My computers* lets one of your computers use the chat model loaded on another of your
computers on the same local network. It is off by default, requires no account, uses no relay or
router port opening, and sends nothing to the internet.

- **End-to-end encryption and pinned keys.** Paired computers talk directly over QUIC with TLS 1.3
  (`crates/connect`, pinned `iroh` with `tls-ring`, relays disabled, `portmapper` and `metrics`
  not compiled). Each computer generates an Ed25519 device key stored only in the OS keychain
  (`connect.device-key`, never read while sharing is off and no computer is in use). The host's
  gatekeeper rejects any peer whose public key is not in its paired-and-allowed set right after
  the handshake; unknown refusals are counted and capped in memory and never written to the audit
  log.
- **Pairing.** A pairing window stays open for 5 minutes and works once. The QR payload carries a
  128-bit single-use secret (with an `expires_at` and up to 4 LAN addresses); typed pairing runs
  SPAKE2 over a six-digit code, bound to both computers' public keys. Both screens display a
  four-digit check code, and nothing is saved until the host clicks **Pair**. Three wrong guesses
  close the window; more than 10 windows in an hour are refused. Display names are stripped of
  control/override characters and capped at 40 characters before display.
- **Private LAN discovery.** Outside an open pairing window, a sharing computer announces only a
  blinded mDNS instance name (`HMAC-SHA256` keyed by each pair key, rotating every 10 minutes)
  with no computer name, device id or key in the TXT record.
- **What travels and what stays.** Only the active chat's prompts and replies travel to the host
  in memory while answering. The host's share proxy (`src-tauri/src/share/proxy.rs`, peer path)
  rebuilds every request, allows only chat generation endpoints, enforces a 32 MiB body cap, 3
  concurrent requests and 60 requests per minute per paired computer, drops `chat_template_kwargs`,
  and writes audit rows under server `my-computers` with no message text, keys or codes. Files,
  tools, approvals, chats, skills and keys stay on the computer you sit at, and the guest's
  approval mode still governs every tool call a remote reply asks for.
- **Guest loopback tunnel.** Each paired host you use gets an internal provider (`kind =
  "computer"`, read-only in *Settings → Endpoints*) aimed at a per-device loopback tunnel on
  `127.0.0.1`. The tunnel requires its own per-device bearer key from the OS keychain, checks the
  `Host` header for `127.0.0.1` only, and refuses any request carrying an `Origin` header (blocking
  browser DNS-rebinding or cross-site fetches).
- **Camera and macOS entitlements.** QR scanning uses the camera only while the scan tab is open,
  gated in Rust (`src-tauri/src/mic_permission.rs`, `ScanGate`) to the main window's own origin
  for at most 5 minutes. Video frames are turned into greyscale bytes in memory, decoded by `rqrr`
  and immediately discarded; all camera tracks are stopped on close, tab switch or unmount. On
  macOS, `src-tauri/entitlements.plist` carries `com.apple.security.device.audio-input` and
  `com.apple.security.device.camera` (and nothing else), and `src-tauri/Info.plist` carries
  `NSLocalNetworkUsageDescription`, `NSCameraUsageDescription` and `NSBonjourServices`
  (`_harnessui._udp`). Because Tauri signs the sidecars beside the app with the same entitlements,
  `llama-server`, `llama-fit-params` and `sd-cli` carry both entitlements on macOS as well.
- **Secrets, revocation and remote loading.** Device, pair and tunnel keys live only in the OS
  keychain (`store::SecretStore`), are wrapped in `Zeroizing` in memory, and are verified by test
  never to appear in logs or audit rows. Pressing **Remove** or switching off *Can use this
  computer* drops active QUIC links immediately and deletes the pair key, tunnel key and provider
  row (with crash-safe startup repair). *Let them choose which model is loaded here* is off by
  default and accepts only opaque per-session HMAC keys for installed chat models, never file
  paths.

## Terminal confinement (0.6.5)

Starting in 0.6.5, terminal commands and coding benchmarks are confined by operating-system policy
where supported, rather than relying only on the command-line parser:

- **Mac (macOS):** Terminal commands and coding benchmarks run under `/usr/bin/sandbox-exec` with a
  Seatbelt profile (`crates/runtime/src/spawn_confine.rs`, `macos.rs`). Outside Full access,
  commands can write only inside the chat's approved folders and temporary folders; sensitive home
  locations (shell start-up files, SSH/GPG keys, git config, LaunchAgents, and Claude Code / Codex
  settings) and harnessUI's own data and install folders stay non-writable even inside an approved
  folder. Outbound network access is blocked by default; commands that need the internet show an
  approval card with **Allow once with internet** (one-command only; never saved as a chat grant)
  and **Allow once (no internet)**. If the macOS confinement self-test fails, commands are refused
  rather than silently falling back unconfined. Confined commands can still read files your account
  can read, except that a command with internet access (also in Full access) cannot read `~/.ssh`,
  `~/.gnupg`, `~/.aws`, `~/.config/gcloud`, `~/.azure`, `~/.kube` or harnessUI's own data folder
  (its `skills` folder stays readable), and cannot rename, delete or hard-link files in them.
- **Full access:** On a Mac in Full access, terminal commands may write outside approved folders and
  change protected home places, while harnessUI's own data and install folders remain non-writable
  by the profile. Turning on *Settings → Permissions →* **Run terminal commands unconfined**
  disables confinement completely so commands can change any of your files and use the internet,
  and displays a red **Unconfined** badge in every chat header.
- **Windows:** Terminal commands are not confined yet (Windows AppContainer confinement is not
  built in 0.6.5). Approved terminal commands and benchmarks run with your normal user permissions,
  as before, and *Settings → Permissions* says so instead of showing the unconfined switch.
- **Linux:** Linux is a development target only and terminal commands are not confined there;
  commands run with your normal user permissions, and *Settings → Permissions* says so.

## My computers from anywhere (0.6.5)

*Settings → My computers → Use from anywhere* is off by default. Switching it on lets paired
computers reach each other across different networks through one relay you choose: either n0's free
public relay in one region you pick (`use1`, `usw1`, `euc1` or `aps1`, never probing all four), or
**My own relay** (`https://` DNS hostname, at most 100 bytes, no IP literals, no path, query or
credentials; see [docs/relay-guide.md](docs/relay-guide.md)).

- **End-to-end encryption unchanged.** Messages remain encrypted end to end over QUIC with TLS 1.3
  and the Ed25519 keys pinned at pairing. A relay cannot read or modify chats, files, tools or
  keys; it sees only both computers' public internet addresses, when they talk, and how much data
  passes through. A one-time notice explains this before the first switch-on.
- **No silent relay adoption.** Pairing codes with a relay address (`HUI1-`, capped at 311
  characters) never dial an unconfigured relay silently: the guest asks first and adopts that relay
  only after you confirm. No relay password or account service is built. Each start or rebuild with
  a relay is noted in *Settings → What this app contacted*.

## Ask my folder / Library (0.6.5)

*Settings → Library* indexes folders of your own documents locally into SQLite (`app.db`) so a chat
model can search and read quoted passages (`search_library`, `read_passage`). Projects can use
their own private library or share the main library.

- **Allowed and refused folders.** The library refuses a whole drive, the folder that holds the
  users' home folders, the home folder itself, and any folder that holds or sits inside the app's
  own folders or a key store. Library roots act as path-sandbox roots for scanning, **Open file**,
  and **Show in folder**; symlinks or junctions leaving a library folder, hidden system folders,
  and online-only cloud placeholders (OneDrive, iCloud Drive) are skipped without reading or
  triggering downloads.
- **Untrusted documents and Word worker.** Passages returned by `search_library` and `read_passage`
  are marked as outside content like any file or web page. PDFs are parsed in the isolated PDF
  worker. Word files are read in a separate process that opens at most 64 MB, stops inflating at
  64 MB or 100 times the compressed size, refuses document type declarations, keeps at most 4 MB of
  text, uses at most 1 GB of memory and is stopped after 30 seconds.
- **Local by default; cloud warning.** Embedding runs on loopback only (`127.0.0.1`) with a
  per-launch key. Passages from your library leave this computer only when the chat that asked uses
  a cloud model; the Tools panel and the approval card say so.
- **Deleting passages and backups.** Removing a folder, deleting a library or deleting the index
  removes those passages from the library's tables, its full-text index and the write-ahead log,
  with freed space overwritten; passages a chat already quoted stay in that chat until it is
  deleted, and the copy taken before the next schema upgrade keeps what the database held then.
  Full `.zip` backups leave the library index out so deleted passages are not carried forward.

## Backup and restore (0.6.5)

*Settings → General → Your chats and data* creates and restores full `.zip` backups offline.
Backups hold `app.db`, attachments, skills, Voice voices and clips, and optionally Studio's gallery,
along with a SHA-256 manifest, and never read or export keychain secrets or library indexes.
Restoring validates archive paths (refusing traversal, absolute paths and symlinks), verifies
SHA-256 digests and schema compatibility before writing, and replaces live data only after you
inspect the archive summary and confirm.

## Media and pooled memory across my computers (0.7.0)

*Settings → My computers* extends the paired, end-to-end encrypted QUIC connection with two
explicit, off-by-default protocols:

- **Read aloud on a paired computer (`harnessui/media/1`, CN3).** Requires sharing switched on and
  *Can use this computer* enabled for the asking peer. The host's `engines` answer shares only
  installed voice model names, ids, and built-in voice names (never file paths). Voices made from
  recordings stay on the computer that created them, and speech-to-text (`transcribe`) and Studio
  jobs (`studio`) are refused with `notOffered`. Every job enforces stream count, timeout, and byte
  caps, and writes one `my-computers` audit row containing sizes, seconds, and outcome only.
- **Pooled graphics memory (`harnessui/rpc/1`, CN4).** Runs on the **same home network only**
  (`Route::Lan`)—never through a relay—and requires both computers to share the exact pinned
  `llama.cpp` engine build tag. Lending requires sharing on, *Can use this computer* on, *Let
  `<name>` use this computer's memory* on, and no model loaded on the helper. The helper spawns the
  bundled `ggml-rpc-server` strictly on `127.0.0.1` with a scrubbed environment (`LLAMA_CACHE`
  confined to the app's own data folder, capped at 16 GiB, trimmed/cleared without following
  symlinks), never exposed directly to the LAN. Audit rows (`lend-memory`) record bytes and seconds
  only.

