//! The Rust chain and the Python program it replaces must write the same bytes.

use boomlet::chain::{build, read_settings, Layout, SPEAKER};
use boomlet::settings::Settings;
use std::path::PathBuf;
use std::process::Command;

fn legacy(name: &str) -> PathBuf {
    // Asked when the test runs, not when it is built: a cached test may be run from another copy of the source.
    PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("legacy").join(name)
}

#[test]
fn music_is_the_file_that_was_approved_by_ear() {
    let approved = std::fs::read_to_string(legacy("speaker-nendang.conf")).unwrap();
    assert!(build(&Settings::default(), Layout::Original, SPEAKER, "") == approved, "the Music chain changed");
    assert_eq!(read_settings(&approved), Some(Settings::default()));
}

#[test]
fn every_level_matches_the_python_program() {
    // One Python process compares all 2,662 combinations; it reads ours from files and prints the first difference.
    let dir = tempfile::tempdir().unwrap();
    for kick in 0..=10u8 {
        for treble in 0..=10u8 {
            for bass in 0..=10u8 {
                for eq in [true, false] {
                    let s = Settings { kick, treble, bass, eq, ..Settings::default() };
                    std::fs::write(
                        dir.path().join(format!("{kick}-{treble}-{bass}-{eq}")),
                        build(&s, Layout::Original, "sink", "_t"),
                    )
                    .unwrap();
                }
            }
        }
    }
    let check = r#"
import importlib.machinery, importlib.util, json, os, sys
loader = importlib.machinery.SourceFileLoader('legacy', sys.argv[1])
legacy = importlib.util.module_from_spec(importlib.util.spec_from_loader('legacy', loader)); loader.exec_module(legacy)
names = os.listdir(sys.argv[2])
for name in names:
    k, t, b, eq = name.split('-')
    want = legacy.build({'kick': int(k), 'treble': int(t), 'bass': int(b), 'eq': eq == 'true'}, 'sink', '_t')
    if want != open(os.path.join(sys.argv[2], name)).read(): sys.exit('different at ' + name)
print(len(names))
"#;
    let out = Command::new("python3")
        .args(["-I", "-B", "-c", check])
        .arg(legacy("speaker-bass"))
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "2662");
}

/// The layout in use is the original plus a second equalizer: every original filter and link is still there.
#[test]
fn the_twin_layout_only_adds() {
    let s = Settings { kick: 3, gains: [1.0, -2.0, 3.0, 0.0, 0.5, 6.0], ..Settings::default() };
    let (original, twin) = (build(&s, Layout::Original, SPEAKER, ""), build(&s, Layout::Twin, SPEAKER, ""));
    let have: Vec<&str> = twin.lines().collect();
    let missing: Vec<&str> = original.lines().filter(|line| !have.contains(line)).collect();
    // The two links that now pass through the crossfade instead of going straight on.
    assert_eq!(
        missing,
        [
            r#"                    { output = "eq6L:Out" input = "inL:In" }"#,
            r#"                    { output = "eq6R:Out" input = "inR:In" }"#
        ]
    );
}
