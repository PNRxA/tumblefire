# Tumblefire audio

`manifest.json` lists every sound. `generate.py` calls ElevenLabs, post-processes with ffmpeg (libvorbis) and writes
`godot/assets/audio/{sfx,music}/*.ogg` plus the runtime contract `godot/assets/audio/audio_manifest.json`.
It needs Python 3 (stdlib only) and ffmpeg.

```sh
python3 tools/audio/generate.py                        # generate what is missing, reprocess, print sanity table
python3 tools/audio/generate.py --only gun_pea --force # call the API again for one sound (spends credits)
python3 tools/audio/generate.py --no-api               # reprocess cached raw takes only (after editing pick/post)
python3 tools/audio/generate.py --check                # sanity table only
```

Auth: set `ELEVENLABS_API_KEY`, or run behind a proxy that injects `xi-api-key`.
Raw takes are cached in `raw/` (gitignored). In a fresh clone, sounds whose final files exist are not regenerated;
changing `pick` or `post` there needs `--force`, because the raw takes are gone, and new takes will sound different.
Rough cost: SFX 10 credits/s, music 30 credits/s.

## Authoring manifest (`tools/audio/manifest.json`)

Per sound: `id`, `type` (sfx/music), `text` or `plan` (music composition chunks), `duration`, `variants` (files
shipped), `takes` (raw candidates), `pick` (which takes ship, default the first ones), `loop`, `stereo`, `post`
(overrides `defaults`: `filters` = ffmpeg chain, `onset_db`/`tail_db` = trim thresholds, `max_s` = length at most,
`fade_ms`, `peak_db`, `loud_db`, `lufs`, `quality` = that of Vorbis, 5 unless given),
`source` (reuse another sound's takes), `runtime` (copied to the runtime manifest).
Music loops are cut on the bpm grid: `loop_from_bar`, `loop_bars`. Other loops come seamless from the API and are not
cut; `filters` run over them twice, and the second round is kept, so that the filters have settled at the seam. The
sanity table says `click-at-seam` if a loop jumps where it wraps around.

`amb_*` is what each theme of the maps sounds like, about 15 dB below the music: 16 to 18 s without melodies,
understandable voices, or anything like a cue. `amb_lava` comes on top where there is lava.

## Runtime manifest (`res://assets/audio/audio_manifest.json`)

```json
{"version": 1, "sounds": {
  "gun_pea": {"files": ["res://assets/audio/sfx/gun_pea_1.ogg", "..."], "bus": "sfx", "volume_db": -5,
              "pitch": [0.93, 1.07], "loop": false, "max_polyphony": 10}}}
```

| field | meaning |
|---|---|
| `files` | one or more variants; play a random one, avoiding an immediate repeat |
| `bus` | `sfx`, `ui` or `music` |
| `volume_db` | mix level for the player's `volume_db` (files are already normalized) |
| `pitch` | `[min, max]` random `pitch_scale` per play |
| `loop` | whole file loops seamlessly from 0. **Set `AudioStreamOggVorbis.loop = true` in code**; Godot imports with loop off |
| `max_polyphony` | suggested cap on simultaneous voices for this id |
| `bpm` | music only, optional; loops start on a downbeat at 0 s and are whole bars, so beat-synced transitions work |

Gameplay SFX are mono, for positional playback. Music, ambience and the big stings are stereo.
