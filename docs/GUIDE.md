# Guide

What Creative Hub can do, in detail. The program has the same as a small book with a page for every app: "Guide" at the
top, in a narrow window under "Settings" > "General".

## The cards

There is one card per app, the installed apps first. An app that is up to date shows its build once; otherwise the card
shows the installed build and the newest one on GitHub. A card with an update says what is new, also in builds you missed.

"•••" opens a menu with the rest:

- "Open folder" and "Locate…" (for an app installed somewhere else). Before the hub first replaces files in a Windows
  folder chosen that way, it asks.
- "Older builds…": go back if a new build causes trouble. "All versions" shows them on GitHub.
- "Update automatically": installs new builds of that app without a click while the hub is open (Linux still asks for
  your password).
- "Report a problem…": puts together app, build, system and the last error output, ready to paste into a chat. The hub
  sends nothing itself.
- "Remove…": removes the app after a question. Your own files stay; portable copies are deleted by hand.
- "Open terrain" (Ungine, from its build 77 on): starts the editor with the terrain window in front, after you chose a
  project.

"Search apps" above the cards (Ctrl+F) shows only the apps whose name or description contains what you type, also those
hidden under "Available"; Escape shows all again.

"Install several…" installs all the apps you tick, one after the other. SysMon is for Linux only (`.deb`).

## Updates

While the window is open, the hub looks for new builds every 6 hours (see "Settings") and reports them on the desktop if
you are working in another window.

"Update all" updates the hub first if it is outdated (it closes, starts again and goes on by itself), then one app after the other; if one fails, the others go on. It leaves out apps whose installed build is
unknown and folders the hub has to ask about first. If an app is still open, its update waits and starts when you close
it, as long as the hub stays open. When a newer hub is out, a line at the top offers "Update the hub".

Every download is checked against its SHA-256 before it is used, and an app that is running is never replaced.

## Projects

"Projects" lists what you opened last in Ungine, Musiton and Knowlify and opens it in the right app.

- A collection keeps a game, its songs and its notes together: "Open all" opens everything in it. It only remembers where
  the projects are.
- "As .zip…" packs one project into a single file in a folder you choose, to keep or to give away. It holds the project's
  own folder; of a song the song file and the folders `audio` and `plugins` beside it. Sounds and pictures that lie
  elsewhere are not in it. The project stays as it is. The folder must not lie inside the project.

## Overview

"Settings" > "Overview" says whether everything is fine: whether the apps are up to date, when everything was backed up
last (after 30 days it suggests a new backup), how much space the apps take together, and whether Timesaver can measure.
"Show" leads to more.

## Backups

"Settings" > "Backup" saves the settings of all apps, the projects that Ungine, Musiton and Knowlify opened last, those in
collections, and folders you add yourself into one `.zip` file. "Show…" brings single things or everything back, without
overwriting anything.

Sounds and presets of Ambiton and Soundify are only in it if you add their folder. Not in it: Ungine's keys for signing
games, and sounds that a song only links to.

Moving to another computer: make a backup, install the hub there, choose the folder with the backup under "Settings" >
"Backup", then "Show…": "Install" gets the missing apps, "Bring all back" the projects and settings.

## Without a window

Under "Settings" > "General", "Go on without a window" keeps the hub beside the clock when you close it, and "Start with
the computer" starts it there. It looks for new builds and tells you about them; its menu has "Open Creative Hub", "Look
for new builds" and "Quit". Both are off at first.

## Measuring with Timesaver

If Timesaver is installed, it measures in the background, without a window, how smoothly the open apps of the suite run,
from the moment you open the window of Creative Hub (not when the hub starts with the computer, beside the clock). "Copy
measurements" and "Open measurements" in the "•••" menu of Timesaver give you a short summary for a chat and all files.

If Creative Hub itself crashes, Timesaver shows the last seconds before it, also what was being downloaded, installed or
removed. Switch both off under "Settings" > "Advanced".

## Look and window

"Settings" holds the language (English or German), the look (dark, light, like the system), six colours, the text size,
list or tiles, how often to look for builds, desktop messages, and how much space the apps take. "System title bar"
changes between the hub's own window buttons and the system's.

Drag the top row to move the window, double-click it for full size.
