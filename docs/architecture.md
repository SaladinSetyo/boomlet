# Architecture

Boomlet does not process sound itself. PipeWire does, with filters it already has. Boomlet writes the file that describes those filters, changes their controls while sound plays, and shows what happens.

```mermaid
flowchart LR
    apps[Every app] --> effect
    subgraph pipewire [PipeWire]
        effect[Filter chain<br>speaker_nendang] --> speaker[Laptop speaker]
        other[Headphones, HDMI]
    end
    apps -.->|when another output is chosen| other
    window[Window] --> engine
    command[boomlet command] --> engine
    engine[Engine] -->|writes at rest, read at login| file[(speaker-nendang.conf)]
    engine -->|pw-cli, live controls| effect
    file --> effect
    speaker -.->|pw-record, levels only| window
```

## Parts

| File | Job |
|---|---|
| `src/settings.rs` | The settings, their limits, and the filter controls they become |
| `src/chain.rs` | Writes the filter-chain file |
| `src/pipewire.rs` | Reads PipeWire's state and changes controls, through `pw-dump`, `pw-cli` and `pw-metadata` |
| `src/store.rs` | Reads and writes files, whole or not at all |
| `src/preset.rs` | Built-in and saved presets |
| `src/response.rs` | The equalizer line |
| `src/spectrum.rs` | The live wave |
| `src/cli.rs` | The terminal command |
| `src/ui/` | The window. `worker.rs` keeps everything slow off the window's thread |

## Decisions

**One source of truth.** The current settings are a comment line in the filter-chain file itself. PipeWire loads that file at login, so what is saved and what is heard cannot differ. The window and the command both go through `store` and `pipewire`; the window watches the file and follows what the command changes. Saved presets are a separate list and never decide what plays.

**PipeWire's command line tools instead of its library.** Every system that can run the effect already has them, a change takes about 10 ms, and the package needs no C bindings. The cost is a few short-lived processes while a slider moves.

**A smart filter instead of a virtual output.** WirePlumber places the effect in front of the speaker and nowhere else. The person never has to choose a special output, and headphones are left alone without any code in Boomlet.

**Two equalizer paths.** See [sound-engine.md](sound-engine.md#changing-without-a-click).

**Off is not saved.** Turning the effect off is for comparing. PipeWire forgets it at logout, so the effect is on again at the next login.

**The old names stay.** The file is called `speaker-nendang.conf` and the nodes `speaker_nendang` because the effect is older than the project. Renaming them would load the effect twice for anyone who has the old file.

## The live wave

`pw-record` listens to the speaker output's monitor, after the effect. Boomlet links it by hand: a normal recording of this output would be routed around the effect. The links are passive, so the wave never keeps the speaker awake. The stream's class ends in `/Internal`, so the desktop does not show it as an app that records. The levels of 128 points are computed 20 times a second and nothing is stored. The wave stops when the window is hidden, and is not shown when animations are turned off in the system settings.
