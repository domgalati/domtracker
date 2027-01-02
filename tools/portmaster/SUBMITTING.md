# Submitting to PortMaster

The rules are in PortMaster's [CONTRIBUTING.md](https://github.com/PortsMaster/PortMaster-New/blob/main/CONTRIBUTING.md). A submission without a testing thread is closed, so the order matters.

1. Release the version you're submitting, so its source is public under a tag.
2. Make the folder from that release's aarch64 program: `tools/package.sh portmaster path/to/domtracker`. It goes in `dist/portmaster/domtracker`.
3. Fork [PortMaster-New](https://github.com/PortsMaster/PortMaster-New) and turn off GitHub Actions in the fork. Check out just this port with their `tools/pmsetup.sh`, and copy the folder to `ports/domtracker`.
4. Make the testing zip there: `python3 tools/build_release.py --quick-build domtracker`.
5. Install that zip on your own device, and check the list below.
6. Post the thread below, with the zip, in the testing channel of the [PortMaster Discord](https://discord.gg/eqjK6yNQS4).
7. When every system they require has been reported working, open the pull request. Answer reviewers in your own words.

## Check on your own device
- It installs from PortMaster's `autoinstall` folder and shows up with its picture.
- Sound plays, and each button does one thing per press.
- A song can be saved, and is still there after a restart.
- L1 + R1 + Start quits, and so does Select + Start.

## The testing thread
> **DomTracker**
>
> A music tracker for handhelds: write songs, chop up breaks and perform them live, using only the buttons. I made it, and it's free and open source (GPL 3 or later): https://github.com/domgalati/domtracker
>
> **To install:** put the zip in PortMaster's autoinstall folder and start PortMaster. Nothing else is needed.
>
> **To test:**
> 1. Start it. The demo song opens. Press Start: you should hear it, without crackling.
> 2. Move with the D-pad. Each press should move once.
> 3. Hold Select and press the D-pad to change screens. Go to PROJECT.
> 4. Choose SAVE AS and save the song. Quit with L1 + R1 + Start, then start it again: your song should open.
> 5. Quit with Select + Start.
>
> Please tell me your device, system and screen size, whether A and B are the right way around, and anything odd. If it doesn't start, please attach `ports/domtracker/log.txt`.
>
> **Systems:** AmberELEC, dArkOS, muOS, ROCKNIX (Libmali, Panfrost), Knulli
> **Screens:** 640x480 is the one that's required. 480x320, 720x720 and larger help too.
>
> **Tested so far:** Knulli on the TrimUI Brick, 1024x768

## The pull request
Fill in their template. Tick only what people reported in the thread. These parts stay the same:

- **New port for:** DomTracker
- **URL:** https://github.com/domgalati/domtracker
- **Source:** an open-source game or engine. I'm its author.
- **Authorship:** Claude, an AI assistant, drafted the launch script, `port.json`, `gameinfo.xml` and README, and helps write DomTracker itself. I reviewed them.

## The launch script, line by line
It's PortMaster's standard script. These are the lines particular to DomTracker, for when a reviewer asks:

| Line | Why |
| --- | --- |
| `XDG_CONFIG_HOME` | Keeps the settings in `conf`, inside the port's folder |
| `DOMTRACKER_WIDTH`, `DOMTRACKER_HEIGHT` | The window size. DomTracker draws at 320x240 and scales that to fit any screen |
| `$GPTOKEYB2 "$BINARY" &` | Only for the Select + Start exit. DomTracker reads the gamepad itself through SDL2, so there's no `.ini`. With `-x`, every press arrived twice |
