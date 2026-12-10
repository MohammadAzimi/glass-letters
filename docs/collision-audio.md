# Collision audio

The six WAVs in `art/` are synthesized from damped tones and seeded noise. The berry bank uses a low, soft impact. The glass bank adds a short, higher-frequency tick.

Run `python3 tools/generate_collision_audio.py` from the repository root to regenerate the WAVs. The generator uses Python's standard library. The committed mono 44.1 kHz PCM16 WAVs are ready for Exact to bake into `.sound` assets. The game plays the results offline.
