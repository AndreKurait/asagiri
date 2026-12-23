# Native window regression checks

These checks require the named native desktop. A passing browser suite or
cross-compilation does not count as a pass. Record the source commit, OS,
WebView2 version on Windows, observations, and any failure.

## Windows: close to tray (#168)

1. Open Asagiri, start a container terminal, and enter a command that prints
   a counter once a second. Leave text in a second terminal's input.
2. Record the process tree and private working sets for Asagiri's WebView2
   renderer processes. Close the window using its close button.
3. Confirm the tray remains available and containers keep running. With a
   debugger or WebView2 instrumentation, confirm the controller's
   `IsVisible` is false and `ICoreWebView2_3::IsSuspended` becomes true.
   Memory reclamation is best effort; a fixed megabyte threshold is not
   the acceptance criterion.
4. Reopen from the tray. Confirm the same tabs, terminal history, typed
   input, selected page, and current container state are present.
5. Repeat close/reopen rapidly at least 20 times. After every reopen,
   confirm the page accepts input and updates; a late suspension callback
   must not leave a visible window suspended.
6. Close while the page is first loading, then reopen. Repeat while setup
   completes and while terminal output is streaming. Confirm hidden
   updates do not permanently wake the renderer, and reopening does not
   lose terminal output.
7. Repeat with light, dark, and system theme settings.

## macOS: traffic lights after theme changes (#187)

1. Open a native Asagiri window on a test Mac.
2. Switch repeatedly among light, dark, and system themes. Confirm the
   close/minimize/zoom controls remain centered in the 44-point strip.
3. Repeat after resizing, leaving full screen, and changing focus.
4. Repeat in a right-to-left language and with macOS appearance changes
   while Asagiri follows the system theme.

The pure `window_buttons_stay_centered_in_the_strip_in_both_directions`
test checks the geometry. It does not verify AppKit's layout timing.

`tests/mac-theme-position.swift` drives steps 2 to 4 through the
Accessibility API and fails when a control is more than one point from its
place. Open the window on Settings, then:

```sh
swift tests/mac-theme-position.swift <ui pid> ~/.asagiri/ui.json <language tag>
```

It presses the theme buttons, resizes, enters and leaves full screen, moves
focus to Finder and back, and switches the Mac's own dark mode through
System Events, restoring it at the end. Run it on a test Mac only. Pass `ar`
as the language tag for the right-to-left layout. The terminal needs
Accessibility and Automation permission.

## macOS: moving the window by its strip (Kiri #337, Asagiri #156)

`tests/mac-native-drag.swift <ui pid>` posts real pointer events at the
window's title strip. It confirms that a fast click followed by pointer
motion leaves the window where it was, and that a press and drag moves the
window by the pointer's displacement. Options:

- `--reverse` drags up and to the left.
- `--top-border` presses one point below the window's top edge.
- `--foreign-press` puts another process's small window over the strip and
  confirms the press reaches that window and Asagiri does not move.

The `mac.rs` unit test covers only which press is kept for the drag. This
driver needs a logged-in desktop and Accessibility permission.

## macOS: Dock icon follows the window (Kiri #25, Asagiri #92)

`tests/mac-dock.swift <ui pid> <daemon pid>` confirms that the window
process has a Dock entry and the daemon does not, closes the last window with
its close button, confirms the Dock entry goes and the menu bar item stays,
then chooses Open Asagiri from that item and confirms the window and Dock
entry return. It needs Accessibility permission. Containers must keep
running throughout; check one with `docker exec` afterwards.

## macOS: editing settings fields (#340)

1. Focus a settings text field. Use temporary text and restore the original
   value before leaving the page. Confirm ⌘A, ⌘C, ⌘V, ⌘X and ⌘Z select,
   copy, paste, cut and undo in the focused field without beeping.
2. Repeat using the Edit menu. Confirm its actions follow the focused
   field and that pasting does not trigger another app command.
3. Change the app language and repeat; the rebuilt Edit menu must retain
   its shortcuts and show the selected language's labels.

Compilation and browser tests do not exercise native shortcut dispatch.

## Windows: resume incomplete setup (#92)

Use a disposable Windows account or VM; do not alter a real user's setup.

1. Interrupt setup after the distribution is registered but before the
   engine starts. Preserve the saved `done:false` state and restart Asagiri.
   Confirm it offers/retries the engine step rather than silently exiting.
2. Repeat with the daemon already running. Confirm it resumes tools setup.
3. Repeat with a previous setup error saved. Confirm retry is possible
   and a new failure displays its current cause.
4. Verify reboot-pending setup stays on the restart step until Windows
   actually reboots, then proceeds.
5. Remove the disposable distribution after completing setup. Restart
   Asagiri and confirm distribution selection is offered again.

The `incomplete_setup_resumes_from_persisted_state` unit test checks these
decisions without running WSL. Native WSL recovery remains a separate check.

## Windows: restore the daemon without undoing Stop (#61, #93, #111, #188)

Use a disposable Windows host and Asagiri distribution. These native checks
remain unverified by the pure state and concurrency tests.

1. Start a container with a restart policy, then terminate only the test
   distribution with `wsl --terminate <test-distribution>`. Confirm the
   Docker API comes back and record whether the container recovers.
2. Press Stop and confirm `/info` reports `AsagiriStopped: true`. Terminate
   the test distribution again. Confirm the daemon becomes reachable,
   `AsagiriStopped` stays true, and containers stay stopped until Start.
3. Repeat step 2 while reopening the window and while starting the app
   with `--background`. A failed initial `/info` must not turn into wake.
4. In the disposable host, use Settings to restart WSL while a working
   bridge disconnects. Confirm one copy/start sequence owns the startup;
   an overlapping caller checks the restored daemon before starting it.
5. Delay daemon startup and press Stop while recovery is pending. Record
   any unavailable-daemon error honestly. If Stop succeeds, recovery must
   not later clear its persisted stopped mark. The window must remain
   responsive while the background recovery attempt waits.
6. After an intentionally failed recovery, restore the test distribution
   and request Start. Confirm explicit Start wakes the engine and a
   later successful Stop remains effective.
7. In the disposable profile, remove its managed `asagiri-build` definition
   while the engine runs, then reopen the window or use `--background`.
   Confirm registration returns and the saved Docker/Asagiri build choice
   is preserved. Repeat while stopped: registration must wait for Start.
   Record any Buildx or daemon error instead of treating it as success.
8. On a Windows desktop, enable launch at sign-in and verify the Asagiri
   entry under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` includes
   `--background`. Press Stop, confirm `AsagiriStopped: true` in `/info`, and
   reboot and sign in. Before opening the dashboard, confirm the launcher ran
   and the Docker API answers with `AsagiriStopped: true`. Confirm a container
   cannot start, then open the dashboard and verify it still shows Stopped.
   Press Start in the dashboard and confirm the same container can now run.
9. Press Stop again and put the Windows host into sleep. After resuming,
   confirm the Docker API answers, `AsagiriStopped` remains true, and a
   container cannot start until Start. Record the Windows build, sleep mode,
   Asagiri source revision, and observed results for both native scenarios.
10. Standby and resume with the engine running (#111). Use a Windows 11 host
    that supports standby, and a release ZIP checked against its
    `SHA256SUMS`. Start Asagiri, close the window (`asagiri-win.exe` keeps
    running in the tray), and start a container with `--restart always`.
    Put the host into standby (S3 or Modern Standby) for at least 30
    minutes, resume it, and run `docker --context asagiri ps` as the first
    command. Expected: it succeeds without pressing Start; any engine start
    shows `engine in WSL: ...` lines in
    `%LOCALAPPDATA%\Asagiri\asagiri-win.log`; a command refused while the
    engine shuts down says "run the command again in a moment", never
    "press Start". Record the Windows build, the standby mode, the Asagiri
    revision, the first command's output and the log lines. Not run yet.

The `daemon_start` unit tests cover the process-availability/wake boundary,
overlapping startup calls, a Stop during recovery, failed attempts, and a
bounded pending retry. The builder fixture exercises the actual saved-choice
policy on temporary files for running, stopped and unknown engine states.
These tests do not run Buildx or boot WSL, or prove native sleep recovery.

## macOS: first launch and visible errors (#250)

Use a disposable Mac desktop account and record its shell configuration.
These checks have not been performed by the pure filesystem regression suite.

1. Install the app in the test account. Make `.zprofile` a dangling symlink
   whose target directory is absent, then launch the app from Finder.
   Confirm the symlink remains unchanged, the other shell profiles are
   updated, the engine LaunchAgent is created and the window opens.
2. Repeat with a `.zprofile` containing invalid UTF-8 bytes. Confirm those
   bytes remain unchanged and optional shell integration does not prevent
   the window or engine setup.
3. In that disposable account, make the app's command-link directory
   unwritable before first launch. Confirm a visible error identifies
   command-link installation and the log contains `command: app-launch`.
   Confirm Quit dismisses the error; repair the directory and open again.
4. Repeat launch from the Dock and `open -a`. Inspect the app process and
   log; the `open` command's successful dispatch alone is not a test pass.
5. Confirm an existing Docker or OrbStack socket/context remains selected
   unless the user explicitly chooses to switch it.

The reporter's exact launch failure still needs reproduction; the filesystem
tests establish two setup failure cases, not the cause on that machine.

## Windows terminal focus during status refresh (#286)

1. Open a running container's terminal in the Windows desktop app. Type
   `printf '%s\n' AC` without submitting it, then move the caret left once.
2. Leave the terminal focused through three observed container status refreshes.
   Use a second container started or stopped from a separate CLI to make status
   changes visible. Keep the desktop app in the foreground while observing.
3. Without clicking the terminal again, type `B` and press Enter. Confirm the
   command runs once and prints `ABC`. This checks retained focus, caret
   position, and pending input together.
4. Repeat while the terminal is receiving periodic output. Record the source
   commit, Windows and WebView2 versions, and each observed refresh and result.

## macOS Docker context recovery after configuration loss (#98)

1. In a disposable account or private test home, start the Mac daemon on a
   private socket. Use the app's bundled Docker CLI and a temporary
   `DOCKER_CONFIG`. Load an Alpine image into this engine for the final check.
2. Create and select the `asagiri` context pointing to the private socket.
   Confirm `docker ps` works. Move the temporary `DOCKER_CONFIG` directory
   aside. Confirm `docker --context asagiri ps` reports a missing context
   and `docker buildx version` fails in this environment.
3. With the same socket, home and Docker configuration environment, run the
   app bundle's `Contents/MacOS/asagiri ui --start`. Inspect the recreated
   context with `docker context inspect asagiri`. Confirm the endpoint is
   the private socket and run `docker --context asagiri run --rm --network
   none alpine:3.21 echo context-recovered`. Expect `context-recovered`.
4. Repeat with a second live engine selected in the temporary Docker config.
   Create a uniquely named volume on that engine and remove only the
   `asagiri` context before starting the UI. Confirm `docker context show`
   still names the second engine, plain `docker volume ls` includes its
   volume, and `docker --context asagiri volume ls` omits it.

## Windows 10: setup window after switching apps (Kiri #424, Asagiri #206)

On a disposable Windows 10 x64 desktop, install the Asagiri MSI and launch
it from Start with a fresh profile. Click Install in setup, switch to another
app with Alt+Tab, then switch back. Record the exact setup step and window
bounds before and after the switch. Confirm the full setup page is visible,
responds to input, and moves when dragged by its native title bar. If it
fails, retain the Windows build, WebView2 version, MSI SHA-256, source
revision, setup state, window bounds and screenshot, startup logs, and
WebView2 navigation or renderer diagnostics available at the failure.

The #206 comment records that [run 45241977232](https://github.com/AndreKurait/asagiri/actions/runs/45241977232)
used the published dev.212 MSI on hosted Windows Server x64 (SHA-256
`f3dc09608a49494288b9dc6dd787d460aa095d862eff0e6b5dbfac3ad494cbc0`).
Alt+Tab preserved the visible WebView and bounds `(51,38)–(972,729)`,
and dragging moved the intact window to `(105,72)–(1026,763)`.
The workflow run succeeded at `c19ceb508c260feb87f004b73cd4f76a0a937410`.
That workflow revision does not establish the published MSI's build source.
The recorded results cover Windows Server x64. Windows 10 remains open.
The automated check is `.github/workflows/windows-setup-focus-206.yml` on
branch `qualification/windows-setup-focus-206` at that commit; it is not on
`main` and is pinned to dev.212. Upstream Kiri has no fix: Kiri #424 is still
open at upstream `0d49886`, and no upstream change touches this window's
creation, restore or drag handling. If the stuck window reproduces on
Windows 10, also record `IsIconic` and `GetWindowPlacement` for the window,
and whether the stuck window belongs to `msiexec` or is Asagiri's own
`AsagiriWindow`.

## Windows 11: dashboard switch with Docker Desktop running (Kiri #369, Asagiri #175)

The fix is an adaptation of Kiri #828 in Asagiri PRs #428 (`e131cc2f`) and
#458 (`ef68510a`): the dashboard repairs and selects the `asagiri` context,
checks that the selected context points to Asagiri's pipe, and names a
`DOCKER_CONTEXT` or `DOCKER_HOST` override instead of switching. The issue
records hosted Windows Server 2025 runs with the dev.271 MSI; Windows 11 with
Docker Desktop running at the same time has not been checked.

On Windows 11 with Docker Desktop and Asagiri both running, give each engine
a distinct image. With `DOCKER_CONTEXT` and `DOCKER_HOST` cleared, switch from
Docker Desktop to Asagiri in the dashboard. In a fresh PowerShell session,
confirm `docker context show` prints `asagiri`, `docker image ls --no-trunc`
lists the Asagiri image with the same ID the dashboard shows, and the
Desktop-only image is absent. Repeat with each override set and confirm the
dashboard names the effective override and does not offer the switch. Record
the Asagiri and Docker Desktop versions.

## Windows: builds behind a corporate VPN (#123)

Kiri-209: a `docker build` step that needs the network hung on Windows when
the host's DNS came from a VPN. Asagiri's builder now gives BuildKit the
reachable bridge gateway as its resolver and keeps host network and DNS
options for a `--driver-opt network=host` builder (see
`crates/asagiri/src/daemon/builder.rs`). This has not been run on Windows
behind a VPN.

On Windows 11 with an active VPN that supplies split-DNS names (a name only
the VPN's resolver answers), with `DOCKER_CONTEXT=asagiri`:

1. Build with the default builder:
   `docker buildx build --no-cache --progress=plain -` with the Dockerfile
   `FROM alpine` / `RUN cat /etc/resolv.conf && getent hosts <vpn-only-name> && apk add --no-cache curl`.
   Expected: the step prints the VPN name's address and the build succeeds.
2. Create a second builder with
   `docker buildx create --name vpn-hostnet --driver docker-container --driver-opt network=host`
   and repeat the build with `--builder vpn-hostnet`. Expected: the same.
3. Record the Asagiri revision, the Windows build, the VPN client and its
   DNS mode, and the `resolv.conf` each step printed. Remove the
   `vpn-hostnet` builder afterwards.

## macOS 12.3 to 13 (Intel and Apple silicon) (#147)

The bundle's minimum is macOS 12.3 (`MACOS_MIN_VERSION` in
`xtask/src/main.rs`, the `LSMinimumSystemVersion` in the app's
`Info.plist`, and the `site/install.sh` gate). The code guards the newer
calls (Rosetta for Linux is looked up before use, the WebKit inspector
setter is checked with `respondsToSelector:`), but no Mac on 12.3 to 13 has
run the app. Run on Intel macOS 13, Intel or Apple silicon macOS 12.3 to
12.x, and Apple silicon macOS 13, with a release build checked against its
`SHA256SUMS`:

1. Open the app from Finder. Expected: it starts, with no "requires a newer
   macOS" refusal; `plutil -extract LSMinimumSystemVersion raw
   /Applications/Asagiri.app/Contents/Info.plist` prints `12.3`.
2. Start the engine and run `docker --context asagiri run --rm alpine:3.21 uname -a`.
   Expected: the guest boots and the container prints its kernel.
3. Bind a folder read-write:
   `docker --context asagiri run --rm -v "$PWD":/w alpine:3.21 sh -c 'echo ok > /w/probe && cat /w/probe'`,
   then check `probe` on the Mac. Expected: `ok` on both sides.
4. Publish a port: `docker --context asagiri run -d --rm -p 127.0.0.1:8080:80 nginx`,
   then `curl -s 127.0.0.1:8080`. Expected: the nginx page.
5. Open every view in the window. The page uses CSS `color-mix()` (Safari
   16.2 and later) and `:has()`; record any missing colors or layout on a
   Mac whose Safari is older.
6. On Apple silicon with macOS 12 (no Rosetta for Linux there):
   `docker --context asagiri run --rm --platform linux/amd64 alpine:3.21 uname -m`.
   Expected: a clear error, no crash of the app or the engine.
7. Record the macOS version, the Mac model, the Safari version, the Asagiri
   revision and each result. Not run yet.
