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

A new loop needs music around it: four bars before the loop start (`loop_from_bar: 4`), because the end is blended into
what precedes the start, and a last chunk of four bars after its end, because some takes stop early. Compare the takes'
seams, tempo and spectrograms before setting `pick`. Prompts name no artists, bands, songs or labels.

## Music

| id | when | style |
|---|---|---|
| `music_menu` | menus | synth funk, 112 bpm |
| `music_battle_1` ... `_4` | rounds | synth funk, 128, 144, 120 and 136 bpm |
| `music_battle_5`, `_6` | rounds | synth funk with machine beats and scrap metal, 126 and 116 bpm |
| `music_showdown` | rounds in which somebody can win the match, and from sudden death on | the same, but frantic, 160 bpm |
| `music_card_pick` | choosing cards | downtempo, 96 bpm |
| `music_victory` | after the match, once | jingle |

The battle loops come in random order, each once before any comes again. Every client chooses for itself: which kind of
music in `crates/client/src/cues.rs` (`music`), which battle loop in `audio.rs` (`Shuffle`). One more battle loop has to
be added to `BATTLES` there. All music is loaded at the start, still compressed: about 1.6 MB of memory and 4 ms per loop.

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
