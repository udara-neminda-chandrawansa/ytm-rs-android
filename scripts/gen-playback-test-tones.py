#!/usr/bin/env python3
"""Generate the synthesized test tones used by the playback proof of concept.

The two WAV files are original, procedurally generated sine tones (no third-party
audio), released with this repository under GPL-3.0-only. They exist only so the
Media3/MediaSession proof of concept can play legally usable local audio before
the ytm-rs stream adapter is connected.

Usage:
    python3 scripts/gen-playback-test-tones.py
"""

from __future__ import annotations

import math
import pathlib
import struct
import wave

SAMPLE_RATE = 22_050
DURATION_SECONDS = 12.0
AMPLITUDE = 0.16
OUT_DIR = pathlib.Path("app/android/app/src/main/assets")

TRACKS = {
    "test_tone_a.wav": (261.63, 329.63, 392.00),  # C4 / E4 / G4 arpeggio
    "test_tone_b.wav": (293.66, 369.99, 440.00),  # D4 / F#4 / A4 arpeggio
}


def sample_value(t: float, notes: tuple[float, float, float], duration: float) -> float:
    # Alternate the three notes every 0.5 s; fade the whole track in/out.
    index = int(t / 0.5) % len(notes)
    freq = notes[index]
    # Soft attack/release per note to avoid clicks at note boundaries.
    within = t % 0.5
    envelope = min(within / 0.02, 1.0, (0.5 - within) / 0.02)
    envelope = max(envelope, 0.0)
    fade = min(t / 0.25, 1.0, (duration - t) / 0.25)
    fade = max(fade, 0.0)
    return AMPLITUDE * envelope * fade * math.sin(2.0 * math.pi * freq * t)


def write_tone(path: pathlib.Path, notes: tuple[float, float, float]) -> None:
    frames = int(SAMPLE_RATE * DURATION_SECONDS)
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as wav:
        wav.setnchannels(1)
        wav.setsampwidth(2)
        wav.setframerate(SAMPLE_RATE)
        data = bytearray()
        for i in range(frames):
            t = i / SAMPLE_RATE
            value = int(sample_value(t, notes, DURATION_SECONDS) * 32767)
            data.extend(struct.pack("<h", value))
        wav.writeframes(bytes(data))


def main() -> None:
    for name, notes in TRACKS.items():
        write_tone(OUT_DIR / name, notes)
        print(f"wrote {OUT_DIR / name}")


if __name__ == "__main__":
    main()
