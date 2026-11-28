# Global hotkeys and text insertion on Windows, macOS and X11

Research for [issue #3](https://github.com/One946/Parsel/issues/3) (parent map: #1).
Researched 2026-11-28. Scope: Windows, macOS, Linux X11 (Wayland out of scope).

Constraints from the map: push-to-talk is the default, so **key release must be
detected**; toggle mode too. The transcript is inserted into the focused window,
with a clipboard fallback. No automatic Enter by default. Italian accents and
other non-ASCII text must work. The typical target is a terminal running Claude
Code.

## TL;DR

- **Hotkeys with release detection exist on all three OSes**, but the cheapest
  "register a hotkey" APIs differ. Windows `RegisterHotKey` reports only the
  press, so release must come from polling or a low-level hook. macOS Carbon
  `RegisterEventHotKey` reports press and release and needs no permission. X11
  `XGrabKey` delivers `KeyRelease`, but auto-repeat sends fake releases unless
  you turn on detectable auto-repeat.
- **For insertion, use paste as the default in terminals, and typing as an
  option.** Typing synthetic Unicode works on all three OSes, but it is slow
  for long text, sensitive to held modifiers, and a typed `\n` acts as Enter.
  In Claude Code, Enter submits the prompt. Paste (bracketed paste in
  terminals) puts multi-line text in as a block. It needs clipboard save and
  restore.
- **Recommended stack if Rust/Tauri is chosen:** `global-hotkey` (or
  `tauri-plugin-global-shortcut`) for hotkeys, `enigo` for typing and for the
  paste chord, and `arboard` for the clipboard. [Handy](https://github.com/cjpais/Handy)
  (MIT, ~40k stars) is an open-source push-to-talk STT app that uses this exact
  combination. Most of the pitfalls below are documented in its source.
- **macOS permissions:** Accessibility to post events (typing or paste chord).
  Input Monitoring only for listen-only event taps. Microphone needs
  `NSMicrophoneUsageDescription`. Grants are tied to the code signature, so
  unsigned or ad-hoc builds lose them on every update. This matters because the
  map says no signing.
- **Windows elevation (UIPI):** a normal process cannot type into an elevated
  window, and `SendInput` does not say so. Detect it and fall back to the
  clipboard.

## 1. Global hotkeys

### Windows

| API | Press | Release | Notes |
|---|---|---|---|
| `RegisterHotKey` + `WM_HOTKEY` | yes | **no** | The system posts `WM_HOTKEY` only on press. `MOD_NOREPEAT` suppresses auto-repeat notifications. Fails if another app already registered the same combination. F12 is reserved. Needs a message loop on the registering thread. [MS docs][ms-registerhotkey] |
| `SetWindowsHookEx(WH_KEYBOARD_LL)` | yes | yes (`WM_KEYUP`/`WM_SYSKEYUP`) | Sees every key system-wide and can swallow it. The installing thread must pump messages. The callback must return within `LowLevelHooksTimeout` (max 1000 ms on Win10 1709+). **On Windows 7+ a hook that times out is silently removed, and the app is not told.** MS recommends running it on a dedicated thread that hands work off immediately. [MS docs][ms-llkbproc] |
| Raw Input (`RIDEV_INPUTSINK`) | yes | yes | Monitors only and cannot swallow keys. MS suggests it over LL hooks for monitoring. [MS docs][ms-llkbproc] |

How libraries get release on Windows: `global-hotkey` (Tauri) registers with
`RegisterHotKey`. On `WM_HOTKEY` it starts a thread that polls
`GetAsyncKeyState` every 50 ms until the key is up, then emits `Released`
([source][gh-win]). That is good enough for push-to-talk, with up to about 50 ms
of release latency. Hook-based libraries (`handy-keys`, `rdev`, `libuiohook`,
`pynput`, `keyboard`) get key-up directly.

### macOS

| API | Press | Release | Permission | Notes |
|---|---|---|---|---|
| Carbon `RegisterEventHotKey` | yes | yes (`kEventHotKeyReleased`) | **none** | Deprecated-era API that is still used. `global-hotkey` uses it ([source][gh-mac]). Handy reports that it still works while **Secure Event Input** is on ([Handy secure_input.rs][handy-secure]). It cannot register modifier-only hotkeys. |
| `CGEventTapCreate` (`keyDown`/`keyUp`/`flagsChanged`) | yes | yes | Accessibility (active tap) or Input Monitoring (listen-only tap) | "Event taps receive key up and key down events if … the current process is running as the root user [or] access for assistive devices is enabled." If permission is missing, the mask bits are cleared and the call can return NULL ([Apple][apple-tapcreate]). The system disables a slow tap and sends `kCGEventTapDisabledByTimeout` ([Apple][apple-tapdisabled]). Re-enable the tap in the callback. |

Pitfalls:

- **Secure Event Input** is turned on by password fields, Terminal.app's
  "Secure Keyboard Entry" and a stuck `loginwindow`. While it is on, event taps
  stop receiving KeyDown/KeyUp, but FlagsChanged still flows. A tap-based
  hotkey such as Option+Space then dies silently, while modifier-only hotkeys
  keep working ([Handy secure_input.rs][handy-secure], issue cjpais/Handy#1578).
  Handy's workaround polls `IsSecureEventInputEnabled()` and shadow-registers
  keyed bindings through Carbon. Users who dictate into Terminal.app with
  Secure Keyboard Entry enabled are directly affected.
- Taps and Carbon hotkeys need a run loop on the main thread (`global-hotkey`
  README, `golang.design/x/hotkey` README).
- Permission mapping, per Apple DTS on the forums: Accessibility grants both
  posting and listening. Input Monitoring grants only listening.
  `IOHIDRequestAccess()` / `CGRequestListenEventAccess()` add the app to the
  Input Monitoring list ([Apple forums 828052][apple-forum-im]).
  `CGPreflightListenEventAccess`, `CGRequestListenEventAccess`,
  `CGPreflightPostEventAccess` and `CGRequestPostEventAccess` exist from macOS
  10.15 ([Apple][apple-preflight]).
- `rdev::listen` gets **no events and no error** when Accessibility is missing
  ([rdev README][rdev]).

### Linux X11

| API | Press | Release | Notes |
|---|---|---|---|
| `XGrabKey` (passive grab on the root window) | yes | yes | Matches the **exact** modifier state, so NumLock, CapsLock and their combinations must also be grabbed. `global-hotkey` grabs 4 variants ([source][gh-x11]). Fails with `BadAccess` if another client already grabbed the combination ([XGrabKey(3)][xgrabkey]). The key is swallowed. |
| XRecord / XInput2 raw events | yes | yes | Monitors without grabbing. libuiohook can use XRecord. |
| evdev `/dev/input/event*` | yes | yes | Works on X11, Wayland and the console. Needs `input` group membership or a udev `uaccess` rule. `handy-keys` uses it ([README][handy-keys]). |

**Auto-repeat pitfall (important for push-to-talk):** by default the X server
"synthesizes a KeyRelease event for each repeating KeyPress event it
generates". With **DetectableAutorepeat** turned on through
`XkbSetDetectableAutorepeat`, "Xkb generates KeyRelease events only when the
key is physically released" ([XKB library spec §10][xkb]). The
`golang.design/x/hotkey` README warns that Keyup "is triggered automatically and
continuously as Keydown continues" on X11. `global-hotkey`'s X11 backend does
not call `XkbSetDetectableAutorepeat` ([source][gh-x11]). A push-to-talk
implementation on X11 must therefore either enable detectable auto-repeat on its
own connection, or debounce: treat a Release followed within a few ms by a
Press with the same timestamp as repeat. **This needs a prototype test.**

## 2. Text insertion

### Windows

- `SendInput` with `KEYEVENTF_UNICODE`: `wVk = 0`, `wScan` = a UTF-16 code
  unit. The system posts `WM_KEYDOWN`/`WM_KEYUP` with `VK_PACKET`, and
  `TranslateMessage` turns that into `WM_CHAR` ([KEYBDINPUT][ms-keybdinput]).
  Characters outside the BMP (emoji) are sent as two surrogate events, which
  enigo does ([win_impl.rs][enigo-win]). Accents are not an issue, because
  this path ignores the keyboard layout.
- `SendInput` events in a single call are not interleaved with user input. But
  "This function does not reset the keyboard's current state". **If the user
  is still holding the hotkey modifiers, they combine with the injected
  keys.** Wait for release (which push-to-talk does by definition) or check
  `GetAsyncKeyState` ([SendInput][ms-sendinput]).
- **UIPI:** "Applications are permitted to inject input only into applications
  that are at an equal or lesser integrity level", and "neither GetLastError
  nor the return value will indicate the failure was caused by UIPI"
  ([SendInput][ms-sendinput]). An admin terminal therefore silently receives
  nothing. Workarounds: detect the elevated foreground window
  (`OpenProcessToken` + `TokenElevation`, as Handy's `foreground_window_is_elevated`
  does) and fall back to the clipboard with a notification. `uiAccess=true`
  requires Authenticode signing and installation in Program Files, and is
  meant only for assistive technology ([MS docs][ms-uiaccess]). It does not
  fit an unsigned personal tool.
- Windows Terminal had a regression with `VK_PACKET` input (WinCompose broke
  in WT 1.1, microsoft/terminal#7089, fixed in Nov 2020). Current WT accepts it.

### macOS

- `CGEventKeyboardSetUnicodeString` overrides the string a keyboard event
  produces. Apple warns: "application frameworks may ignore the Unicode string
  in a keyboard event and do their own translation based on the virtual
  keycode" ([Apple][apple-setunicode]).
- enigo documents and works around two undocumented limits
  ([macos_impl.rs][enigo-mac]): the string is **truncated to 20 UTF-16 units**
  per event (enigo#68), so enigo sends 20-character chunks; and an event whose
  chunk **starts with `\n`, `\r` or `\t` is dropped silently** (enigo#260).
  enigo also waits about 20 ms per event.
- Posting events requires Accessibility (`AXIsProcessTrustedWithOptions` with
  `kAXTrustedCheckOptionPrompt` to prompt). enigo checks and prompts by
  default ([enigo Permissions.md][enigo-perm]).
- The paste chord must use the keycode that produces `v` **in the current
  layout with Cmd held**. Handy resolves it with `UCKeyTranslate` on the main
  thread and falls back to `kVK_ANSI_V` ([Handy input.rs][handy-input]).

### Linux X11

- XTest `XTestFakeKeyEvent` can press only keycodes that exist in the current
  keymap. To type an arbitrary character, libraries **temporarily remap a
  spare keycode** to the keysym (`ChangeKeyboardMapping`), press it, and then
  restore it. enigo's x11rb backend and xdotool both do this
  ([x11rb.rs][enigo-x11]). Each remap triggers `MappingNotify` in every client,
  which is slow, and some apps (notably some Java/Electron ones) can drop or
  garble characters if the remap races with the key event.
- `xdotool type` waits 12 ms between keystrokes by default ([xdotool.pod][xdotool]).
  libxdo before 4.20260303.1 sends F1-F12 with a spurious Alt under
  xkeyboard-config 2.46 ([enigo KNOWN_ISSUES][enigo-issues]).
- In terminals, `Ctrl+V` does not paste. GNOME Terminal, Konsole and xterm
  family use `Ctrl+Shift+V` or `Shift+Insert`. `Shift+Insert` often reads
  PRIMARY instead of CLIPBOARD, so Handy writes both selections when it uses
  `Shift+Insert` ([Handy clipboard.rs][handy-clip]).

### Typing vs paste

| | Typing (synthetic Unicode keys) | Paste (clipboard + chord) |
|---|---|---|
| Unicode/accents | Windows good. macOS good with 20-char chunks. X11 works through keymap remap but is the most fragile. | Best: the text is transferred verbatim. |
| Speed for ~15 s of speech (~200-300 chars) | Windows: near instant in one `SendInput`. macOS: about 15 chunks × 20 ms. X11: about 12 ms per char with xdotool, so 3 s or more. | Constant, about 100-300 ms. |
| Newlines | **A typed `\n` is Enter. In Claude Code, Enter submits the prompt.** Claude Code inserts a newline with `\`+Enter, Ctrl+J, or Shift+Enter in supported terminals ([Claude Code docs][cc-multiline]). | Terminals with bracketed paste deliver a block. Claude Code supports "Paste directly" for multi-line ([docs][cc-multiline]). |
| Clipboard side effects | none | Must save and restore. Clipboard managers and history see it. |
| Held modifiers | Corrupt output if the hotkey modifiers are still down | Same risk for the chord |
| Terminal paste key | n/a | Differs: Ctrl+V on Windows Terminal, Cmd+V on macOS, Ctrl+Shift+V or Shift+Insert on Linux terminals. Make it configurable. |
| Elevated windows (Win) | blocked silently | The chord is blocked too, but the text stays on the clipboard. This *is* the fallback. |
| Password fields / Secure Input | macOS Secure Input blocks taps, not posting. Behaviour varies. | same |

Recommendation for Parsel: make **insertion mode configurable**, with these
choices: `paste` (default), `type`, `clipboard-only`. Default to paste, with
a per-OS default chord (Win `Ctrl+V`, macOS `Cmd+V`, Linux `Ctrl+Shift+V`)
and a user override. Paste is the robust choice for terminals and accents, and
it avoids premature submission on newlines. Whisper output for short
dictations rarely contains newlines anyway, so `type` remains a valid option.
If `type` is used, strip or convert `\n`.

### Clipboard save/restore

- **Naive approach** (used by most apps and by Handy's legacy path): read the
  text (and the image if there is no text), write the transcript, send the
  chord, sleep, restore. The race: the chord is only *enqueued*. If the target
  reads the clipboard after the restore, the user's *old* clipboard is pasted
  (cjpais/Handy#502).
- **Receipt-based approach** (Handy `paste_tx`, [mod.rs][handy-pastetx]):
  publish the transcript as a *lazy promise* and restore only after the OS
  reports that someone read it:
  - Windows: delayed rendering `SetClipboardData(CF_UNICODETEXT, NULL)`. The
    owner window gets `WM_RENDERFORMAT` on read. Guard with the clipboard
    sequence number.
  - macOS: `declareTypes:owner:`. The pasteboard calls
    `pasteboard:provideDataForType:`. Guard with `changeCount`.
  - Count only reads after the chord. Wait for a 200 ms quiet period after
    the last read, because Chromium reads twice. Use an 8 s ceiling. Never
    restore if the user copied something newer in the meantime.
- Keep the transcript out of clipboard history. On Windows, add the registered
  formats `ExcludeClipboardContentFromMonitorProcessing`, or
  `CanIncludeInClipboardHistory = 0` and `CanUploadToCloudClipboard = 0`
  ([MS clipboard formats][ms-clipformats]). On macOS, use the
  `org.nspasteboard.ConcealedType`/`TransientType` conventions (Handy, by
  convention only).
- Full-fidelity restore means snapshotting every format. Handy skips very
  large formats and non-HGLOBAL handles. A text-only (+image) restore is a
  reasonable MVP.
- **X11 ownership:** the copying app *serves* the data. If the Clipboard
  object is dropped or the process exits, the content can vanish. Keep the
  clipboard object alive for the lifetime of the app ([arboard README][arboard]).

## 3. macOS permissions summary

| Need | Permission | How to request |
|---|---|---|
| Post keystrokes (typing, paste chord) | Accessibility | `AXIsProcessTrustedWithOptions({kAXTrustedCheckOptionPrompt: true})` or `CGRequestPostEventAccess()` (10.15+). The user toggles it in System Settings › Privacy & Security › Accessibility. |
| Listen-only event tap / hook | Input Monitoring (or Accessibility, which covers it) | `CGRequestListenEventAccess()` / `IOHIDRequestAccess()`. Settings › Privacy & Security › Input Monitoring ([Apple support][apple-im]). |
| Carbon `RegisterEventHotKey` | none | — |
| Microphone | Microphone | `NSMicrophoneUsageDescription` in Info.plist is **required** ([Apple][apple-mic]). The prompt appears on first capture. |

**Unsigned-app caveat:** TCC identifies apps by their *designated requirement*.
"Ad hoc signed code does not include a stable DR, and thus macOS is unable to
tell that version N+1 of your app is the 'same code' as version N" (Apple DTS,
[forum 795739][apple-forum-dr]). Without a Developer ID, users must re-grant
Accessibility (and Input Monitoring) after every update. This belongs in the
onboarding ticket on the map. A free Apple Development certificate does not
help users who download the app.

Also: revoking Accessibility while a tap is active has been reported to freeze
system input (Apple forums thread 844416, FB24619068). This is a reported issue,
not confirmed by Apple.

## 4. Cross-platform libraries

Maturity data: GitHub stars and last push as of 2026-11-28, from the GitHub
and crates.io/npm/PyPI APIs.

### Rust (best coverage)

| Crate | Role | Release detect | Platforms | Status |
|---|---|---|---|---|
| [`global-hotkey`][gh-readme] 0.10 (Tauri) | hotkey | **yes** (`HotKeyState::Released`). Win via 50 ms polling, mac via Carbon, X11 via `KeyRelease` | Win/mac/X11 | Active, 3.7M recent downloads. Underlies `tauri-plugin-global-shortcut`. No modifier-only hotkeys. X11 auto-repeat caveat. |
| [`handy-keys`][handy-keys] 0.3.5 | hotkey + recorder | yes | Win (LL hook), mac (CGEventTap, Accessibility), Linux evdev (also Wayland) | Young (38 stars), made for Handy. Supports modifier-only hotkeys and blocking. Linux needs a udev/`input` group rule. |
| [`rdev`][rdev] 0.5.3 | listen + simulate | yes | Win/mac/X11 | crates.io release dates from **2023**. Forks (`rustdesk-org/rdev`) are maintained and used by Handy as a git dependency. Silent failure without mac permission. |
| [`enigo`][enigo] 0.6.1 | typing / key chords | n/a | Win/mac/X11 (+ experimental Wayland/libei) | Active, 1.8k stars, 1.7M recent downloads. `text()` handles Unicode with the workarounds above. |
| [`arboard`][arboard] 3.7 (1Password) | clipboard text+image | n/a | Win/mac/X11 (+ Wayland feature) | Very active, 30M recent downloads. |

### Python

- [`pynput`][pynput] 1.8.2 (LGPL-3.0, 2.2k stars, May 2026): listener with
  `on_press`/`on_release`, plus a controller with `type()`. Limitations
  ([docs][pynput-lim]): on macOS it needs to be trusted for Accessibility; on
  X11 it needs an X server; uinput needs root. On Windows, "virtual events
  sent by other processes may not be received".
- [`keyboard`][keyboard] (boppreh): README says "**This project is currently
  unmaintained**". Linux needs root (reads `/dev/input`). macOS support is
  experimental. Avoid.
- Clipboard: `pyperclip` (text only). Python packaging of a tray app with
  native hooks across 3 OSes is the weakest option.

### Node / Electron

- Electron `globalShortcut`: the callback fires only "when the registered
  shortcut is pressed". **There is no release event** ([Electron docs][electron-gs]),
  so it is unusable alone for push-to-talk.
- [`uiohook-napi`][uiohook-napi] 1.5.5 (MIT, N-API binding of libuiohook):
  `keydown`/`keyup` events, `keyTap`/`keyToggle`. It has no Unicode `type()`.
  Last release Mar 2026.
- `nut.js`: the repo has been inactive since 2024-05 and no longer declares an
  OSS license on GitHub. Avoid.

### Go

- [`golang.design/x/hotkey`][go-hotkey] (MIT): `Keydown()`/`Keyup()`
  channels on Win/mac/X11. The README warns about X11 auto-repeat Keyup spam.
  On macOS it uses a CGEventTap that needs Accessibility.
- [`robotn/gohook`][gohook] (libuiohook) for KeyDown/KeyUp, plus
  [`robotgo`][robotgo] (Apache-2.0, 10.9k stars) for `TypeStr` (Unicode) and
  clipboard. robotgo on macOS needs Accessibility (and Screen Recording for
  screen APIs).

### C / C++

- [`libuiohook`][libuiohook]: C hook + event post library for Win/mac/X11
  (XRecord/XTest/evdev). It is the base of uiohook-napi and gohook. For
  Unicode text and clipboard, use the native APIs directly (see §2).
- Writing directly to the native APIs is small: on Windows `RegisterHotKey`
  or an LL hook plus `SendInput`, on macOS Carbon plus `CGEventPost`, on X11
  `XGrabKey` plus XTest. Most of the effort goes into the pitfalls, not into
  calling the APIs.

### Prior art

**[Handy](https://github.com/cjpais/Handy)** (Tauri 2 + Rust, MIT, very active)
is the closest existing app: hotkey push-to-talk, local Whisper/Parakeet,
paste into the focused app. Its dependencies are `tauri-plugin-global-shortcut`
plus `handy-keys` (switchable at runtime), `rdev`, `enigo` 0.6, `arboard` and
`tauri-plugin-clipboard-manager`. Its source covers almost every pitfall in
this document: secure input fallback, layout-aware Cmd+V, receipt-based
clipboard restore, elevated window detection, and Linux paste tool chains.
Read it before implementing.

## 5. Key facts later tickets depend on

1. **Push-to-talk is feasible on all three OSes.** On Windows, release comes
   from polling or a hook (not `RegisterHotKey` alone). On X11, auto-repeat
   must be handled.
2. **Hotkey choice affects permissions on macOS.** A keyed hotkey through
   Carbon needs no permission and survives Secure Input. A modifier-only
   hotkey (e.g. "hold Right-Option") needs an event tap, and with it
   Accessibility or Input Monitoring.
3. **Accessibility is needed on macOS anyway** to post the paste chord or
   type. Onboarding must therefore guide the user through Accessibility and
   Microphone, plus Input Monitoring only if a tap is used. Because the app is
   unsigned, the grant is lost on every update.
4. **The default insertion should be paste, not typing,** for the
   Claude-Code-in-a-terminal use case. The paste chord must be configurable
   per terminal on Linux. This adjusts the GLOSSARY's "Inserimento" wording
   ("digitandolo come se fosse tastiera"), which should become "typed or
   pasted".
5. **Clipboard restore needs care.** A fixed delay can paste stale content.
   Use a receipt-based restore (Win delayed rendering, mac promise) or accept
   the risk with a generous delay. Exclude the transcript from clipboard
   history.
6. **Windows elevated targets cannot be reached** without uiAccess, which
   requires signing. Detect them and fall back to clipboard-only with a
   notification.
7. **The Rust/Tauri ecosystem is the most complete and proven** for this
   problem (Handy as a reference). Go is the second choice. Python and
   Electron have the gaps described above.

## Open questions for prototypes

- X11: does `XkbSetDetectableAutorepeat` on the hotkey connection give clean
  release events with `XGrabKey`? Or is a debounce needed?
- Claude Code in Windows Terminal, iTerm2/Terminal.app and GNOME Terminal:
  confirm that a pasted multi-line transcript is not submitted. Confirm the
  behaviour of typed accents (`àèéìòù`) through each path.
- How much time typing ~300 characters takes per OS.

## Sources

[ms-registerhotkey]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey
[ms-llkbproc]: https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelkeyboardproc
[ms-sendinput]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput
[ms-keybdinput]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-keybdinput
[ms-uiaccess]: https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-securityoverview
[ms-clipformats]: https://learn.microsoft.com/en-us/windows/win32/dataxchg/clipboard-formats
[apple-tapcreate]: https://developer.apple.com/documentation/coregraphics/cgevent/tapcreate(tap:place:options:eventsofinterest:callback:userinfo:)
[apple-tapdisabled]: https://developer.apple.com/documentation/coregraphics/cgeventtype/tapdisabledbytimeout
[apple-setunicode]: https://developer.apple.com/documentation/coregraphics/cgevent/keyboardsetunicodestring(stringlength:unicodestring:)
[apple-preflight]: https://developer.apple.com/documentation/coregraphics/cgpreflightlisteneventaccess()
[apple-mic]: https://developer.apple.com/documentation/bundleresources/information-property-list/nsmicrophoneusagedescription
[apple-im]: https://support.apple.com/guide/mac-help/control-access-to-input-monitoring-on-mac-mchl4cedafb6/mac
[apple-forum-im]: https://developer.apple.com/forums/thread/828052
[apple-forum-dr]: https://developer.apple.com/forums/thread/795739
[xkb]: https://xorg.freedesktop.org/archive/current/doc/libX11/XKB/xkblib.html#The_DetectableAutorepeat_Control
[xgrabkey]: https://www.x.org/releases/current/doc/man/man3/XGrabKey.3.xhtml
[xdotool]: https://github.com/jordansissel/xdotool/blob/master/xdotool.pod
[cc-multiline]: https://code.claude.com/docs/en/interactive-mode#multiline-input
[electron-gs]: https://www.electronjs.org/docs/latest/api/global-shortcut
[gh-readme]: https://github.com/tauri-apps/global-hotkey
[gh-win]: https://github.com/tauri-apps/global-hotkey/blob/dev/src/platform_impl/windows/mod.rs
[gh-mac]: https://github.com/tauri-apps/global-hotkey/blob/dev/src/platform_impl/macos/mod.rs
[gh-x11]: https://github.com/tauri-apps/global-hotkey/blob/dev/src/platform_impl/x11/mod.rs
[handy-keys]: https://github.com/handy-computer/handy-keys
[rdev]: https://github.com/Narsil/rdev
[enigo]: https://github.com/enigo-rs/enigo
[enigo-perm]: https://github.com/enigo-rs/enigo/blob/main/Permissions.md
[enigo-issues]: https://github.com/enigo-rs/enigo/blob/main/KNOWN_ISSUES.md
[enigo-win]: https://github.com/enigo-rs/enigo/blob/main/src/win/win_impl.rs
[enigo-mac]: https://github.com/enigo-rs/enigo/blob/main/src/macos/macos_impl.rs
[enigo-x11]: https://github.com/enigo-rs/enigo/blob/main/src/linux/x11rb.rs
[arboard]: https://github.com/1Password/arboard
[handy-clip]: https://github.com/cjpais/Handy/blob/main/src-tauri/src/clipboard.rs
[handy-pastetx]: https://github.com/cjpais/Handy/blob/main/src-tauri/src/paste_tx/mod.rs
[handy-secure]: https://github.com/cjpais/Handy/blob/main/src-tauri/src/secure_input.rs
[handy-input]: https://github.com/cjpais/Handy/blob/main/src-tauri/src/input.rs
[pynput]: https://github.com/moses-palmer/pynput
[pynput-lim]: https://pynput.readthedocs.io/en/latest/limitations.html
[keyboard]: https://github.com/boppreh/keyboard
[uiohook-napi]: https://github.com/SnosMe/uiohook-napi
[libuiohook]: https://github.com/kwhat/libuiohook
[go-hotkey]: https://github.com/golang-design/hotkey
[gohook]: https://github.com/robotn/gohook
[robotgo]: https://github.com/go-vgo/robotgo

All links above are the sources cited inline. Library source files were read
at their default branch HEAD on 2026-11-28.
