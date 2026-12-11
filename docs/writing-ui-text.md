# Writing the words people see

Every word Deep Field shows a person (labels, help text, scene blurbs, menus, notes, alerts and
errors in `crates/core/locales/en/*.ftl`) follows ASD-STE100 Simplified Technical English. Many
people who use Deep Field do not read English as a first language, and short, literal sentences
read the same way to everyone and translate cleanly.

Out of scope: log lines, diagnostics, the command line's output and dev flags, the README, docs
and the changelog. App Intents literals in `Sources/DeepField/App/FocusFilter.swift` follow the
rules too where they are user-visible, but keep their form.

## Rules

1. Use one word for one thing, and give each word one meaning. Use the terms in the word list
   below, and do not use a synonym for them.
2. Write at most 20 words in an instruction and 25 words in a description. Write one topic in
   each sentence.
3. Start an instruction with a verb: "Select a scene", not "A scene can be selected".
4. Put a condition first: "If you turn this off, your own picture comes back."
5. Use the active voice and the present tense. Write "Deep Field makes the still image when the
   GPU is available", not "the still is made once it's back".
6. Do not use contractions, idioms, phrasal verbs or figurative words ("strobe", "lags",
   "kick off", "peel off"). Write "do not", "cannot", "turn", "decrease".
7. Do not use semicolons. Write two sentences.
8. Do not write a noun cluster of more than three words.
9. Write an error as "Cannot <verb> <object>: {$error}", not "Couldn't ..." or "... couldn't be
   ...".
10. Replace a vague "it" or "they" with the noun.
11. Keep labels, titles and menu items as short noun or verb phrases. STE does not make
    "Stream brightness" longer. Menu items use title case, labels sentence case.
12. Keep scene names, preset names, color look names and event names as they are. They are
    proper names.
13. Keep the physics correct. Simpler words must not change the meaning. Technical nouns that are
    not in the STE dictionary (accretion disk, photon ring, kilonova, ringdown, chirp, totality,
    corona, dither, bloom) are allowed. Use each one the same way everywhere.

`cargo test -p deepfield-core english_follows_simplified_technical_english` checks the rules a
program can check (no contractions or semicolons, no sentence over 25 words). The others need a
reader.

## Word list

| Use | Meaning | Do not use |
|---|---|---|
| scene | One of the space scenes (Black Hole, Galaxy) | world, view (for a scene) |
| look | How a scene shows: the scene with its settings and colors | style, appearance |
| preset | A saved look with a name | saved look, favorite |
| color look | A named set of colors for a scene (in the Colors swatches) | color preset (in text a person reads) |
| wallpaper | Deep Field on the desktop | background (for the wallpaper) |
| desktop picture | The person's own desktop image, from the system | wallpaper (for theirs), background |
| lock screen picture | The person's own lock screen image | |
| still image | One image of a scene, as for the lock screen or a phone | snapshot, render |
| schedule | The setting that changes the wallpaper by time or interval | rotation (except as the Rotate mode) |
| switch | One change from a look to the next in the schedule | change, swap |
| event | A short occurrence in a scene, such as a flare or supernova | effect, moment |
| display | A monitor or screen | monitor, screen (except "lock screen", "full-screen") |
| GPU | The graphics processor | graphics card |
| Customize | The settings window | settings window, preferences |
| tray menu, menu bar menu | The Windows and Linux tray icon's menu, and the Mac's | |
| select | Choose an item in a list or menu | pick, choose |
| start, stop | Begin or end a program or process | launch, open (for the app), kick off, end |
| turn on, turn off | Change a switch | enable, disable, toggle |
| make | Create a still image, a loop or a file | render, generate (in text a person reads) |
| show | Make visible | display (as a verb), draw (except in tooltips about drawing in software) |
| cannot | Is not able to | can't, couldn't, unable to |
| manually | By the person, not the schedule | by hand |
| approximately | Not exact | about, roughly, around |

## The same setting everywhere

A setting has one name on every platform. Menus use the title case form, Customize the sentence
case form:

- Show Scene on Lock Screen (menus), Show this scene on the lock screen (Customize, the welcome
  guide)
- Detailed Logs (Troubleshooting)
- Draw When Windows Cover the Desktop (Troubleshooting)
