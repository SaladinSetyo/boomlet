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

`pw-record` listens to the speaker output's monitor, after the effect. Boomlet links it by hand: a normal recording of this output would be routed around the effect. The stream is passive, so the speaker still goes to sleep when nothing plays. Its class ends in `/Internal`, so the desktop does not show it as an app that records. Only the last third of a second is kept, in memory.

**Even motion.** Sound arrives in blocks, usually every 21 ms, and the screen draws at its own pace. Showing each block when it lands makes the wave stutter. So the last bit of sound is a tape, and a play head (`PlayHead` in `src/spectrum.rs`) moves over it at an even speed, one block behind the newest sound. Every frame asks what is under the head at the moment that frame will be seen, and computes 128 levels from it.

**Always connected.** The reader runs as long as the window exists, also while it is hidden, and costs about 0.2% of a core. Starting it when the window came back took long enough to notice. The drawing does stop: it follows the screen's frame clock, which rests with a hidden window, and a wave with nothing to show lets the clock go.

**No jumps.** A kick lifts the levels by half the graph from one frame to the next, and the eye takes that for a stutter at any frame rate. So each point hangs on a spring that never swings past its goal (`Motion`): it follows a hit within a tenth of a second and sinks back more slowly.

**Drawn by the graphics card.** The wave is a row of plain columns, and the fade over it is one still layer. The line and the grid are painted once and kept as pictures. Painting the wave on the processor took about three times as long.

**What it costs.** With music playing and the window in view, about 3% of one core at full clock speed, for up to 60 frames a second. In GNOME's power saver mode it draws half as many. Tools that show a share of the time, such as `top`, show 10% or more, because a processor with so little to do slows itself down; compare such numbers only at the same clock speed.

The wave is not shown when animations are turned off in the system settings.
