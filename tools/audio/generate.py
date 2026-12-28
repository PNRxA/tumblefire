#!/usr/bin/env python3
"""Tumblefire audio pipeline: manifest.json -> ElevenLabs -> ffmpeg -> godot/assets/audio.

Python stdlib + ffmpeg only. See README.md. Raw API output is cached in raw/;
an API call is made only when both the raw take and the final asset are missing,
or when --force is given.
"""
import argparse, array, json, math, os, re, subprocess, sys, time, urllib.error, urllib.request, wave
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
RAW = HERE / "raw"
OUT = HERE.parent.parent / "godot" / "assets" / "audio"
API = "https://api.elevenlabs.io"
RATE = 44100
SUBDIR = {"sfx": "sfx", "music": "music"}


# ---------------------------------------------------------------- API
def request(path, body=None):
    # In proxied environments the real key is injected on the wire.
    headers = {"xi-api-key": os.environ.get("ELEVENLABS_API_KEY", "proxy-injected"),
               "content-type": "application/json"}
    data = None if body is None else json.dumps(body).encode()
    for attempt in range(6):
        try:
            req = urllib.request.Request(API + path, data=data, headers=headers)
            with urllib.request.urlopen(req, timeout=400) as r:
                return r.read(), r.headers
        except urllib.error.HTTPError as e:
            detail = e.read().decode(errors="replace")[:600]
            if e.code in (429, 500, 502, 503) and attempt < 5:
                time.sleep(3 * 2 ** attempt)
                continue
            raise RuntimeError(f"HTTP {e.code} {path}: {detail}") from None


def credits_used():
    return json.loads(request("/v1/user/subscription")[0])["character_count"]


def fetch(man, snd, take):
    kind, model = snd["type"], man["models"][snd["type"]]
    if kind == "sfx":
        path = "/v1/sound-generation"
        body = {"text": snd["text"], "duration_seconds": snd["duration"], "model_id": model,
                "prompt_influence": snd["prompt_influence"], "loop": snd.get("loop", False)}
    else:
        path = "/v1/music"
        body = {"model_id": model}
        if "plan" in snd:
            body["composition_plan"] = {"chunks": snd["plan"]}
        else:
            body.update(prompt=snd["text"], music_length_ms=int(snd["duration"] * 1000), force_instrumental=True)
    pcm, headers = request(path + "?output_format=pcm_44100", body)
    RAW.mkdir(exist_ok=True)
    if "pcm" in headers.get("content-type", ""):
        write_wav(raw_path(snd, take), pcm, 2)
    else:
        raise RuntimeError(f"expected PCM, got {headers.get('content-type')}")
    print(f"  generated {snd['id']} take {take} (cost {headers.get('character-cost', '?')})", flush=True)


# ---------------------------------------------------------------- audio helpers
def raw_path(snd, take):
    return RAW / f"{snd.get('source', snd['id'])}_{take}.wav"    # "source": reuse another sound's take


def write_wav(path, pcm, channels):
    with wave.open(str(path), "wb") as w:
        w.setnchannels(channels); w.setsampwidth(2); w.setframerate(RATE); w.writeframes(pcm)


def ffmpeg(*args, stdin=None):
    p = subprocess.run(["ffmpeg", "-hide_banner", "-nostdin" if stdin is None else "-y", "-y", *map(str, args)],
                       input=stdin, capture_output=True)
    if p.returncode:
        raise RuntimeError(p.stderr.decode()[-800:])
    return p


def decode(path, channels, filters=None, times=1):
    """Any file, `times` in a row -> interleaved float32 samples at 44.1 kHz."""
    af = ["-af", filters] if filters else []
    p = ffmpeg("-stream_loop", times - 1, "-i", path, *af, "-f", "f32le", "-ac", channels, "-ar", RATE, "-")
    return array.array("f", p.stdout)


def encode(samples, channels, path, quality):
    path.parent.mkdir(parents=True, exist_ok=True)
    ffmpeg("-f", "f32le", "-ar", RATE, "-ac", channels, "-i", "-", "-map_metadata", "-1", "-fflags", "+bitexact",
           "-flags:a", "+bitexact", "-c:a", "libvorbis", "-q:a", quality, path, stdin=samples.tobytes())


def db(x):
    return 20 * math.log10(max(x, 1e-9))


def lin(d):
    return 10 ** (d / 20)


def peak(a):
    return max(max(a), -min(a)) if len(a) else 0.0


def loudest_rms(a, ch, ms=100):
    """Highest RMS over any ~100 ms window; short sounds are padded with silence."""
    win = int(RATE * ms / 1000) * ch
    hop = max(win // 4, 1)
    best = 0.0
    for i in range(0, max(len(a) - win, 0) + 1, hop):
        best = max(best, sum(x * x for x in a[i:i + win]) / win)
    return math.sqrt(best)


def lufs(samples, ch):
    p = ffmpeg("-f", "f32le", "-ar", RATE, "-ac", ch, "-i", "-", "-af", "ebur128", "-f", "null", "-",
               stdin=samples.tobytes())
    return float(re.findall(r"I:\s+(-?[\d.]+|-inf) LUFS", p.stderr.decode())[-1])


def trim(a, ch, onset_db, tail_db, max_s=None):
    p = peak(a)
    on, off = p * lin(onset_db), p * lin(tail_db)
    first = next(i for i, x in enumerate(a) if abs(x) >= on) // ch
    last = (len(a) - 1 - next(i for i, x in enumerate(reversed(a)) if abs(x) >= off)) // ch
    first = max(0, first - int(0.002 * RATE))      # 2 ms pre-roll keeps the attack intact
    last = min(len(a) // ch, last + int(0.01 * RATE))
    if max_s:
        last = min(last, first + int(max_s * RATE))
    return a[first * ch:last * ch]


def fade(a, ch, in_ms, out_ms):
    n = len(a) // ch
    for i in range(min(int(in_ms * RATE / 1000), n)):
        g = i / (in_ms * RATE / 1000)
        for c in range(ch):
            a[i * ch + c] *= g
    m = min(int(out_ms * RATE / 1000), n)
    for i in range(m):
        g = 0.5 - 0.5 * math.cos(math.pi * i / m)
        for c in range(ch):
            a[(n - 1 - i) * ch + c] *= g
    return a


def cut_loop(a, ch, start, length, xfade_ms=30):
    """Take [start, start+length); blend its tail into the audio that precedes start, so wrap-around is continuous."""
    s, n, x = int(start * RATE), int(round(length * RATE)), int(xfade_ms * RATE / 1000)
    if s < x or (s + n) * ch > len(a):
        raise ValueError("loop points outside of audio")
    out = a[s * ch:(s + n) * ch]
    for i in range(x):
        t = i / x
        for c in range(ch):
            j = (n - x + i) * ch + c
            out[j] = out[j] * (1 - t) + a[(s - x + i) * ch + c] * t
    return out


def seam(a, ch):
    """How far a loop jumps where it wraps around, compared with the largest steps it makes anyway."""
    steps = sorted(abs(a[i] - a[i - ch]) for i in range(ch, len(a), 7))
    jump = max(abs(a[c] - a[len(a) - ch + c]) for c in range(ch))
    return jump / max(steps[int(len(steps) * 0.999)], 1e-6)


def process(snd, take, dest, post):
    stereo = snd["type"] == "music" or snd.get("stereo", False)
    ch = 2 if stereo else 1
    if snd.get("loop") and "filters" in post:
        # Filters need a moment to settle, which would be heard at the seam: keep the second round.
        a = decode(raw_path(snd, take), ch, post["filters"], 2)
        a = a[len(a) // ch // 2 * ch:]
    else:
        a = decode(raw_path(snd, take), ch, post.get("filters"))
    if snd.get("loop"):
        if "loop_from_bar" in snd:      # generated music sits exactly on the bpm grid; SFX loops come seamless from the API
            bar = 240 / snd["bpm"]
            a = cut_loop(a, ch, snd["loop_from_bar"] * bar - 0.004, snd["loop_bars"] * bar)
    else:
        a = trim(a, ch, post.get("onset_db", -34), post.get("tail_db", -50), post.get("max_s"))
        a = fade(a, ch, 1, post["fade_ms"])
    if "lufs" in post:
        gain = min(post["lufs"] - lufs(a, ch), post["peak_db"] - db(peak(a)) + post.get("limit_db", 3))
    else:
        gain = min(post["peak_db"] - db(peak(a)), post["loud_db"] - db(loudest_rms(a, ch)))
    g, ceil = lin(gain), lin(post["peak_db"])
    knee = ceil * 0.8
    for i, x in enumerate(a):                    # gain + soft clip above the knee
        x *= g
        m = abs(x)
        if m > knee:
            m = knee + (ceil - knee) * math.tanh((m - knee) / (ceil - knee))
            x = math.copysign(m, x)
        a[i] = x
    encode(a, ch, dest, post.get("quality", 5))


# ---------------------------------------------------------------- driver
def outputs(snd):
    d = OUT / SUBDIR[snd["type"]]
    n = snd["variants"]
    return [d / (f"{snd['id']}.ogg" if n == 1 else f"{snd['id']}_{i + 1}.ogg") for i in range(n)]


def picks(snd):
    p = snd.get("pick", list(range(1, snd["variants"] + 1)))
    assert len(p) == snd["variants"], f"{snd['id']}: pick must list {snd['variants']} takes"
    return p


def post_for(man, snd):
    key = "ambience" if snd["type"] == "sfx" and snd.get("loop") else snd["type"]
    return {**man["defaults"][key], **snd.get("post", {})}


def measure(path, ch):
    a = decode(path, ch)
    p = peak(a)
    lead = next((i for i, x in enumerate(a) if abs(x) > p * 0.05), 0) / ch / RATE
    return len(a) / ch / RATE, db(p), db(loudest_rms(a, ch)), lead * 1000, seam(a, ch)


def write_runtime(man):
    sounds = {}
    for snd in man["sounds"]:
        files = [f for f in outputs(snd) if f.exists()]
        if len(files) != snd["variants"]:
            print("!! missing:", snd["id"]); continue
        r = snd["runtime"]
        e = {"files": ["res://assets/audio/" + f.relative_to(OUT).as_posix() for f in files],
             "bus": snd["bus"], "volume_db": r["volume_db"], "pitch": r["pitch"],
             "loop": bool(snd.get("loop")), "max_polyphony": r["max_polyphony"]}
        if "bpm" in snd:
            e["bpm"] = snd["bpm"]
        sounds[snd["id"]] = e
    text = '{\n  "version": 1,\n  "sounds": {\n' + ",\n".join(
        f"    {json.dumps(k)}: {json.dumps(v)}" for k, v in sounds.items()) + "\n  }\n}\n"
    (OUT / "audio_manifest.json").write_text(text)
    return sounds


def check(man, only):
    bad = 0
    print(f"{'file':32}{'dur s':>8}{'peak':>8}{'loud':>8}{'lead ms':>9}  flags")
    for snd in man["sounds"]:
        if only and snd["id"] not in only:
            continue
        for f in outputs(snd):
            if not f.exists():
                print(f"{f.name:32} MISSING"); bad += 1; continue
            d, p, l, lead, jump = measure(f, 2 if snd['type'] == 'music' or snd.get('stereo') else 1)
            flags = []
            want = snd.get("duration", 0)
            if d < 0.04: flags.append("very-short")
            if want and d > want * 1.15: flags.append("too-long")
            if p < -14 or l < -34: flags.append("quiet")
            if p > -0.3: flags.append("hot")
            if not snd.get("loop") and lead > 25: flags.append("slow-onset")
            if snd.get("loop") and jump > 1.5: flags.append("click-at-seam")
            bad += bool(flags)
            print(f"{f.name:32}{d:8.2f}{p:8.1f}{l:8.1f}{lead:9.1f}  {' '.join(flags)}")
    print(f"{bad} flagged")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--only", action="append", default=[], metavar="ID", help="limit to this id (repeatable)")
    ap.add_argument("--force", action="store_true", help="call the API again even if output exists (spends credits)")
    ap.add_argument("--raw-only", action="store_true", help="fetch takes, skip post-processing")
    ap.add_argument("--no-api", action="store_true", help="never call the API; re-process cached raw takes")
    ap.add_argument("--check", action="store_true", help="only print the sanity table")
    args = ap.parse_args()
    man = json.loads((HERE / "manifest.json").read_text())
    known = {s["id"] for s in man["sounds"]}
    if set(args.only) - known:
        ap.error(f"unknown id: {sorted(set(args.only) - known)}")
    sel = [s for s in man["sounds"] if not args.only or s["id"] in args.only]

    if not args.check:
        jobs = []
        for snd in sel:
            if "source" in snd:
                continue
            done = all(f.exists() for f in outputs(snd))
            for t in range(1, max(snd["takes"], *picks(snd)) + 1):
                if args.force or not (raw_path(snd, t).exists() or done):
                    jobs.append((snd, t))
        failed = set()
        if jobs and not args.no_api:
            before = credits_used()
            print(f"{len(jobs)} API calls; credits used so far: {before}")

            def run(job):
                try:
                    fetch(man, *job)
                except Exception as e:
                    failed.add(job[0]["id"]); print(f"!! {job[0]['id']}: {e}", flush=True)
            with ThreadPoolExecutor(3) as ex:
                list(ex.map(run, jobs))
            print(f"credits used now: {credits_used()} (counter lags by about a minute)")
        if not args.raw_only:
            def build(snd):
                try:
                    for take, dest in zip(picks(snd), outputs(snd)):
                        if raw_path(snd, take).exists():
                            process(snd, take, dest, post_for(man, snd))
                except Exception as e:
                    failed.add(snd["id"]); print(f"!! {snd['id']}: {e}")
            for snd in sel:
                build(snd)
            write_runtime(man)
        if failed:
            sys.exit(f"failed: {sorted(failed)}")
    if not args.raw_only:
        check(man, set(args.only))


if __name__ == "__main__":
    main()
