# The shell: `apps/wados-phone`

One GTK program that's also the Wayland compositor for the apps (with [Smithay](https://github.com/Smithay/smithay)). An app's window is a picture in the same scene as Home and the cards, so it moves and shrinks under the finger with them.

It runs full screen on labwc, which handles the panel (`os/usr/libexec/wados-phone/{session,shell}`, `os/usr/share/wados-phone/labwc`). If it ends, it's started again, locked. An ordinary wlroots or Smithay compositor with the shell as a separate program was the other choice.

**For:** cards, menus and windows move as one; it's the approved design as drawn; it runs in a window on any computer.

**Against:**
- If the shell crashes, the open apps close. The wadspaces are meant to go on running and wait for it (`wadspace/`), not tried
- A window goes through GTK and then labwc, which may cost a frame. Not measured on the phone
- GTK's renderer on the Adreno 610 has to keep up. The first try felt a little slow (2026-12-29); what was changed since is under [How smooth it is](#how-smooth-it-is)

If those turn out badly on the phone, `src/server` can move to a compositor of its own; the rest stays.

| File | What |
|---|---|
| `server/` | The apps' display: windows, drawing, touch and text fields |
| `phone.rs` | The spaces (Home and the open wadspaces) and the gestures |
| `switch.rs` | Cards, the bar on top and the whole menu |
| `desk.rs`, `drawer.rs`, `shade.rs` | Home; every wadspace and app of the phone in one grid, with search; quick settings |
| `lock.rs` | The lock screen: PIN or password, checked by PAM (`wados-lock`) |
| `playing.rs` | What plays in the wadspaces: its controls, on the lock screen and in quick settings |
| `sheets.rs` | What comes up from the bottom: a name, focus, wallpaper, access, power |
| `notes.rs` | Notifications (`org.freedesktop.Notifications`) |
| `system.rs` | Battery, brightness, flashlight, volume, the panel, restart and off |
| `keys.rs` | The keyboard |
| `bus.rs` | `io.wados.Shell`: the Builder and Settings ask it to open, edit or focus on a wadspace, and Settings sets its light, sound, wallpaper, quiet and battery saver |
| `frames.rs` | How smooth it is, in numbers (`WADOS_FRAMES=1`) |
| `store.rs`, `link.rs` | What wadd says, and asking it |

A window's wadspace is known by the socket it came through, made by wadd for that wadspace, not by what the app says.

The Builder (`apps/wados-builder`) and Settings (`apps/wados-phone-settings`) are programs of their own that talk to wadd. Both are made of `crates/wad-pages`: one page, a sheet over it, and the phone's back (Alt+Left). `apps/wados-settings` is the computer's and isn't opened on the phone.

## How it behaves

- **Lock:** it starts locked. After 5 wrong tries it waits 30 s, then 1, 5 and 15 min; a restart doesn't clear that. The locked screen goes off after 15 s
- **PIN:** there are always as many dots as it has digits, and it's checked by itself after the last. The shell keeps that number (not the digits): Settings says it for a new PIN, and `/var/lib/wados-phone/pin-digits` for the one the phone was set up with (`ram.sh`; the installer has to write it). After three wrong ones it takes a longer one too, with a tick. Four digits or more (`os/etc/pam.d/passwd`; `pam_pwquality` takes no less than six). A password is typed
- **Changing the PIN** (Settings) is one question at a time on the lock screen's keypad: the PIN now, checked at once; the new one; the new one again
- **Settings is in every wadspace.** It's one program, the phone's, not the image's: a gear on each wadspace's home and in quick settings opens it where you are, and it moves there if it was open elsewhere. In focus it opens in that wadspace
- **Gestures** measure the finger over the screen (`drag.rs`), never over the widget: that may be moving with it
  - *The cards:* up from the line and rest, for 110 ms within 10 points: a real finger always trembles. Or let go slowly well up the screen. The app glides from under the finger to its card, Home fades from behind it and comes back beside it, and the names and the bar come last (`Phone::show_ov`)
  - *Going away:* all wadspaces is pushed down and quick settings up, from anywhere. A list scrolls first, and at its end the sheet goes on with the finger
  - *Over the cards,* a pull down is quick settings, as everywhere. The arrow hides the bar and brings it back. Under the cards is only Clear all, for the apps of that space
  - *Closing wadspaces:* one held in the bar is chosen, a tap chooses more, and the rest goes dark. In Home's place, which can't be closed, is a red bin with their number. A tap on the dark, or taking the last one back, is the way out
  - *Holding a thing on Home* has a short list beside it; any finger outside closes it. A finger that holds and then moves picks the thing up instead: its list goes, and it comes along. One that moves before the hold (0.4 s) scrolls or pulls, so a pull down for quick settings isn't taken for it; nor does a hold begin on the top 40 points
- **What plays** in a wadspace (a page's video, a music program) has controls on the lock screen and in quick settings: back, pause, next, stop. The one before it is a row under it. Headphones' keys go to it, too. On the lock screen it's right under the time, with what has come in under it: the thumb that unlocks is at the bottom
  - *YouTube's page for phones* has no working next and previous of its own, so WadBrowser presses the page's buttons (`wadbrowser-webkit/src/next.js`)
  - *How it's known:* a program says so on its wadspace's own session bus (MPRIS; WebKit does for a page with sound). `wadd` joins each bus as its user, only listens, and has `/v1/media` and the `media` event for any shell; the computer's doesn't use it yet. Sandboxes are let alone
  - *One thing plays at a time:* the last that began has the others pause. Between wadspaces the shell does it (`wad_proto::media::over`); between WadBrowser's tabs WadBrowser does (`sound.js`), as WebKit announces only the last of a page and the popups it opened. Only on a phone. What's muted, or 5 s or shorter, doesn't count
  - *WebKit's answers can be another page's:* asked, it said "Paused" for a popup that played. So wadd goes by what each player says by itself
  - With notifications hidden on the lock screen (Settings), it names only the wadspace
- **A wadspace opens on its home screen,** unless its design says what it starts with: a computer's with one app opens that, and here it came up over and over. WadBrowser's icon shows the window there is (`one_window` in `crates/wadbrowser-core/src/modes.rs`); its menu makes more
- **Home:** a wadspace on a page is always its cover, two across and three down under the clock; at the bottom and in all wadspaces it's an icon
  - *A group* with a wadspace in it is as large as one, and in its sheet they're covers too. One held there comes along with the finger, and over the sheet's edge it's on Home; let go inside, it goes back
- **Clock:** on one line ("1:15 pm"), 12-hour unless Settings says otherwise. Settings also has the time zone, by region and city, set through timedated (`os/usr/share/polkit-1/rules.d`)
- **WadBrowser** has one bar, at the bottom: back (when there's somewhere to go back to), the address with the shield in it, the tabs and the menu, which also has forward, reload and find. It slides away as a page is read and comes back when it's scrolled up, at the top, or for another page. `bar.js` watches the scrolling in a world of its own, so a page can't see or call it; the page is laid out again once each time, not at every step
  - On the phone the processor paints its pages and the GPU only puts them together (`apps/wadbrowser/src/main.rs`). With several threads painting, Mesa 26.3.2's freedreno looped for ever in `fd_batch_from_fb` and the page stood still: 3 of 5 tries without this, 0 of 6 with it, at the same frames a second (2026-12-30)
  - A video that went on in a wadspace that wasn't shown left the page standing still: another endless loop of freedreno's, read from the frozen page (2026-12-31). A program's contexts share 32 places for unfinished drawing, and one that asks only makes room among its own. `mobile/wadspace/jam.py` does it on purpose: stuck 2 of 2 times without `FD_MESA_DEBUG=inorder`, 0 of 2 with it, which phones' wadspaces now have
- **The screen stays on** while a wadspace you opened is being built or started, for up to 15 min
- **Battery saver:** nothing glides, and the screen goes off after 30 s
- **Power button:** pressed, the screen goes off and locks, or comes on; held, a menu
- **Focus:** wadd keeps the time. Until it's over, only that wadspace opens, and the phone's own apps don't

## What it doesn't do yet

- **Access only shows** what a wadspace can use. wadd has no switches for one wadspace's internet, microphone or camera
- Notifications from programs inside a wadspace don't reach the phone
- "Starts with" isn't in the Builder
- **Streaming** a wadspace to another screen
- Phone, Messages and Camera, so no camera button or emergency call on the lock screen; turning with the phone
- Settings has no accounts to sign in to: that needs a browser outside a wadspace
- A Bluetooth device that asks to pair is answered only while Settings is open

## How smooth it is

`WADOS_FRAMES=1` writes a line for each stretch of moving: how many frames, how many late, the longest. A start from RAM has it on, and `ram.sh log` fetches it.

What was slow, measured on the computer with an optimised build (2026-12-29): each page was built anew as it opened, blurred shadows were drawn again for every frame, and wallpapers were cut from the whole picture. Pages are now kept and changed in place, no shadow is blurred, and cut pictures are kept in `~/.cache/wados/pictures`.

With GTK's `gl` renderer, in software, the third time each opened:

| | Longest frame before | After |
|---|---|---|
| All wadspaces | 83 ms | 33 ms |
| Quick settings | 125 ms | 33 ms |
| After unlocking (the first time) | 435 ms | 260 ms |

The first time is mostly the driver making its shaders.

**On the phone** (2026-12-29, pulling up the cards; frames a second):

| | As it chooses | Middle processor speed at least |
|---|---|---|
| 60 Hz | 48 | 56 |
| 90 Hz | 67 | 74 |

The processor speeds up too late for a short movement, and the cards were made anew each time they opened. Since then a touch raises the lowest processor speed for 0.9 s (`system.rs`), the panel runs at 90 Hz, and the cards are made ready ahead and drawn again only when they change.

That still wasn't enough inside an app: more than half the processor's time went into GTK drawing every letter on Home again for each size it passes through. Home is now one picture while it's smaller (`Stage::as_picture`), made while nothing moves. A touch changes Home a little just as a move begins, so the picture there is stays until the move is over.

On the phone at 90 Hz (2026-12-30, Settings as the app):

| | Before, frames a second | After | Longest frame before | After |
|---|---|---|---|---|
| Up from an app, and Home | 45–48 | 89–91 | | 13 ms |
| Opening an app | 39 | 83 | 45–59 ms | 19 ms |
| Home to the cards | 39 | 83 | | 19 ms |

All wadspaces runs at 66–77 and quick settings at 78–90. A stretch is written when the next one begins, so the last one is always missing.

## Trying it on a computer

`mobile/scripts/try.sh` sets these; the phone sets only `WADOS_PHONE`.

| Variable | What |
|---|---|
| `WADOS_PHONE=1` | The phone's sizes and defaults, in every WadOS program |
| `WADOS_SYS` | Another `/sys/class`: a pretend battery, light and lamp |
| `WADOS_LOGIND_DRY_RUN=1` | Restart and Turn off only say so |
| `WADOS_FRAMES=1` | Says how smooth it is; with `TRY_FAST=1`, which builds it as for the phone |
| `WADOS_NO_LOCK=1` | Starts unlocked |
| `WADOS_TEST_PIN` | A PIN instead of PAM's (debug builds only) |
