# Showing the suite: pictures and a video

A plan for the owner (2027-01-01: "prepare now"). Nothing is published by it. Real Windows tests come first.

## Main message

> A whole creative suite of native apps: make the sound, write the music, build the game. No Electron, no account, no
> subscription.

Say only what was tried. No numbers (memory, start time, speed) unless they were measured on a named computer with a
published build.

## Measured

Creative Hub `build-26` on 2027-01-01, on a Linux cloud computer (Xeon 2.3 GHz, 4 cores, 16 GB) without a graphics card
and without a connection to GitHub, 6 starts:

| What | Value |
|---|---|
| Setup for Windows | 5.9 MB |
| Package for Ubuntu / Fedora | 6.2 MB / 9.0 MB |
| From start to the first picture | about 0.3 s (the first start 0.4 s) |
| Memory with the window open | about 135 MB, with pictures drawn by the processor |
| Load when nothing happens | about 0.1 % of one core |

The sizes can be quoted. Start time and memory are only a first hint: a computer with a graphics card gives other numbers,
so measure them again on the owner's own one (named, published build) before they are shown to anybody. The other apps are
not measured yet.

## Before recording

- Use published builds, not builds from a work branch. Write down the build of every app.
- Make a new user account or an empty home folder: no real names, mails, notes, folders or keys in any picture.
  Creative Hub has `--demo` for that.
- Use only sounds, songs, models and pictures of your own or with a licence that allows it.
- Record the screen with OBS, never with a phone: 1920 × 1080, 60 frames per second, MP4. Record the program's sound, not
  the microphone. Screen scaling at 125 to 150 %, so that texts can be read on a phone.
- Desktop messages off, one app at a time, dark look in all apps.

## Video of about 60 seconds

| Time | App | What is seen |
|---|---|---|
| 0–8 s | Soundify | One key, a strong sound; the 3D wavetable moves |
| 8–20 s | Musiton | "Send to Musiton": the sound is placed on a track, the song plays |
| 20–36 s | Ungine | The game runs in the editor, with that music |
| 36–43 s | Knowlify | The notes for the game, one drawing |
| 43–49 s | SysMon | Load and disk space while all of it is open (Linux) |
| 49–57 s | Creative Hub | The apps, "Update", the collection with game, song and notes |
| 57–60 s | – | Name, "Windows and Linux", address of the repository |

One thought per picture, a short text instead of speech, no waiting times in the cut. Start with sound, not with a logo.

## Try each step first

"Send to Musiton" from an open Soundify and the music in Ungine were not yet tried by hand in published builds. If a step
does not work, leave it out instead of faking it.

## Pictures for the READMEs

`docs/images/` in each repository, window only, 2× scaling, example data. Creative Hub's were taken from `--demo`; the demo
got newer builds for them, so that the cards look as they do on a real computer.

## When it goes public

- Installing on a fresh Windows computer has worked, for every app that is shown.
- Only the project's GitHub name appears, no private data. Talk with somebody you trust before you open public accounts or
  answer offers.
