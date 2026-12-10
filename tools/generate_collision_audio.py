#!/usr/bin/env python3
"""Synthesize the game's collision WAVs using only the Python standard library."""

import math
import random
import struct
import wave
from pathlib import Path
from typing import NamedTuple


SAMPLE_RATE = 44_100
RMS_WINDOW = 882  # 20 ms
RMS_HOP = 220  # approximately 5 ms
TARGET_RMS = 10 ** (-17 / 20)
PEAK_LIMIT = 10 ** (-4 / 20)


class Collision(NamedTuple):
    filename: str
    frames: int
    seed: int
    body_hz: float
    body_decay: float
    noise_gain: float
    glass_hz: float = 0.0


COLLISIONS = (
    Collision("berry-1.wav", 7938, 201, 111.0, 0.029, 0.34),
    Collision("berry-2.wav", 9922, 202, 97.0, 0.035, 0.37),
    Collision("berry-3.wav", 6173, 203, 127.0, 0.023, 0.30),
    Collision("glass-1.wav", 8378, 301, 146.0, 0.026, 0.37, 2660.0),
    Collision("glass-2.wav", 4411, 302, 162.0, 0.019, 0.41, 3120.0),
    Collision("glass-3.wav", 3968, 303, 136.0, 0.021, 0.35, 2230.0),
)


def synthesize(collision: Collision) -> list[float]:
    rng = random.Random(collision.seed)
    samples = []
    noise_low = noise_high = 0.0
    low_filter = 1 - math.exp(-math.tau * 190 / SAMPLE_RATE)
    high_filter = 1 - math.exp(-math.tau * 1650 / SAMPLE_RATE)

    for frame in range(collision.frames):
        time = frame / SAMPLE_RATE
        # A quick downward pitch bend gives the impact body a soft plop.
        pitch_bend = 0.46 * -math.expm1(-time / 0.006)
        phase = collision.body_hz * time + pitch_bend
        body = math.sin(math.tau * phase) * math.exp(-time / collision.body_decay)
        body += 0.22 * math.sin(math.tau * 2.45 * phase) * math.exp(-time / 0.009)

        # Damped, band-limited noise adds contact texture.
        noise = 2 * rng.random() - 1
        noise_low += low_filter * (noise - noise_low)
        noise_high += high_filter * (noise - noise_high)
        texture = collision.noise_gain * (noise_high - noise_low)
        texture *= math.exp(-time / 0.018)

        # The glass bank adds a short, inharmonic tick.
        glass_phase = math.tau * collision.glass_hz * time
        tick = 0.21 * math.sin(glass_phase) * math.exp(-time / 0.007)
        tick += 0.10 * math.sin(1.59 * glass_phase) * math.exp(-time / 0.004)

        attack = -math.expm1(-time / 0.0015)
        tail_position = min(1.0, (collision.frames - 1 - frame) / (0.012 * SAMPLE_RATE))
        tail = math.sin(math.pi / 2 * tail_position) ** 2
        samples.append(attack * tail * (body + texture + tick))

    return samples


def write_wave(path: Path, samples: list[float]) -> None:
    rms = max(
        math.sqrt(sum(sample**2 for sample in samples[start : start + RMS_WINDOW]) / RMS_WINDOW)
        for start in range(0, len(samples) - RMS_WINDOW + 1, RMS_HOP)
    )
    gain = min(TARGET_RMS / rms, PEAK_LIMIT / max(map(abs, samples)))
    pcm = [round(sample * gain * 32767) for sample in samples]

    with wave.open(str(path), "wb") as output:
        output.setnchannels(1)
        output.setsampwidth(2)
        output.setframerate(SAMPLE_RATE)
        output.writeframes(struct.pack(f"<{len(pcm)}h", *pcm))


if __name__ == "__main__":
    art = Path(__file__).resolve().parents[1] / "art"
    for collision in COLLISIONS:
        write_wave(art / collision.filename, synthesize(collision))
