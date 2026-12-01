#!/usr/bin/env python3
"""Regenerate the two short notification chimes embedded in the app.

The WAVs are tiny, quiet and deliberately boring: a soft two-note bell for the
eye break and a three-note triad for the walk. They are generated once and
committed so normal builds need no Python and no runtime asset lookup.

    python3 scripts/generate_chimes.py
"""

import math
import struct
import wave
from pathlib import Path

SAMPLE_RATE = 22_050
OUT_DIR = Path(__file__).resolve().parent.parent / "crates" / "app" / "assets"

# (frequency in Hz, start in seconds, length in seconds) per note.
CHIMES = {
    "eye_break.wav": [(880.0, 0.00, 0.40), (659.25, 0.18, 0.45)],
    "move.wav": [
        (523.25, 0.00, 0.32),
        (659.25, 0.14, 0.32),
        (783.99, 0.28, 0.55),
    ],
}

# A bell-like timbre: the fundamental plus a couple of fading overtones.
PARTIALS = ((1.0, 1.00), (2.0, 0.28), (3.0, 0.10))
PEAK = 0.16


def render(notes):
    duration = max(start + length for _, start, length in notes)
    total = int(duration * SAMPLE_RATE)
    samples = [0.0] * total

    for frequency, start, length in notes:
        first = int(start * SAMPLE_RATE)
        count = int(length * SAMPLE_RATE)
        for offset in range(count):
            t = offset / SAMPLE_RATE
            # Fast attack, exponential tail, and a short fade-out so there is
            # no click at the end of the note.
            attack = min(1.0, t / 0.008)
            decay = math.exp(-5.0 * t / length)
            fade = min(1.0, (length - t) / 0.02)
            envelope = attack * decay * max(0.0, fade)
            value = 0.0
            for multiplier, weight in PARTIALS:
                value += weight * math.sin(2 * math.pi * frequency * multiplier * t)
            index = first + offset
            if index < total:
                samples[index] += PEAK * envelope * value / sum(w for _, w in PARTIALS)

    return samples


def write_wav(path, samples):
    with wave.open(str(path), "w") as wav:
        wav.setnchannels(1)
        wav.setsampwidth(2)
        wav.setframerate(SAMPLE_RATE)
        wav.writeframes(b"".join(struct.pack("<h", int(max(-1.0, min(1.0, s)) * 32767)) for s in samples))


def main():
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    for name, notes in CHIMES.items():
        path = OUT_DIR / name
        write_wav(path, render(notes))
        print(f"wrote {path} ({path.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
