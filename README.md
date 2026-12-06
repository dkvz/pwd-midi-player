# pwd-midi-player

PWD stands for *print working directory* (I think?) so this is a stupid project name but I don't care.

Mostly vibe coded GUI program to play midi files by invoking the CLI fluidsynth program on my Linux machine.

Will only work on Linux and, for now, tries to load the default soundfont from the location used by the Debian family.

# TODO
- [ ] Try to compile for windows - Will need adapting the sf2 loader or hide it on windows and not provide the option to fluidsynth
- [ ] Why is there Vec flattening happening everywhere? Is that really needed?
