# The original sound engine

The Python program Boomlet replaces, kept as the reference for the sound. Nothing here is installed.

| File | What it is |
|---|---|
| `speaker-bass` | The program: writes the filter chain and changes it while music plays. `tests/parity.rs` compares Boomlet with it byte by byte |
| `speaker-nendang.conf` | The filter chain that was approved by ear, with the Music settings |
| `alat-uji/keras.py` | Makes the test song and measures loudness. The sound tests use it for the approved baseline |
| `alat-uji/`, the rest | The tools the sound was tuned with: test tones, comparisons, and the measurement of Spotify's equalizer |

The comments are in Indonesian, as they were written.
