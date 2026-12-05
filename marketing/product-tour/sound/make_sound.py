"""Synthesizes the product-tour soundtrack: an original music bed plus UI sounds,
timed to the composition in ../index.html. No samples, no third-party audio.

Run with any Python that has numpy, scipy and soundfile:
    python make_sound.py            # writes sound/soundtrack-raw.wav
    ffmpeg -i sound/soundtrack-raw.wav -af loudnorm=I=-16:TP=-1.5:LRA=9 -ar 44100 assets/soundtrack.wav
"""

from pathlib import Path

import numpy as np
import soundfile as sf
from scipy import signal

SR = 44100
LENGTH = 55.0
N = int(SR * LENGTH)
BPM = 100
BEAT = 60 / BPM  # 0.6 s
BAR = BEAT * 4  # 2.4 s
rng = np.random.default_rng(7)

# Scene times, kept in step with index.html.
GROOVE_IN = 4.8  # soft pulse once the window lands
DRUMS_IN = 12.0  # kick + clap from "Your voice"
HATS_IN = 19.2  # hats from "Style takes"
PLUCK_IN = 23.6  # sitar-ish plucks from "Dictation"
RISE_AT, DROP_AT = 34.2, 36.0  # build into "Generate"
FINAL_AT = 50.4  # end card chord
CLICKS = [8.6, 13.6, 14.8, 16.9, 18.3, 24.4, 30.6, 31.5, 32.4, 34.4, 35.9, 38.9, 42.5, 43.6]
TYPING = [(8.8, 0.9), (15.0, 0.3), (17.0, 0.8)]
WHOOSHES = [3.5, 12.3, 18.9, 23.3, 27.9, 34.8, 41.1, 45.3, 49.9]


def t_axis(seconds):
    return np.arange(int(seconds * SR)) / SR


def place(buffer, start, clip, gain=1.0):
    i = int(start * SR)
    if i >= len(buffer):
        return
    j = min(len(buffer), i + len(clip))
    buffer[i:j] += clip[: j - i] * gain


def hz(note):
    """MIDI note number to frequency."""
    return 440.0 * 2 ** ((note - 69) / 12)


def adsr(length, attack, release, sustain=1.0, decay=0.0):
    n = int(length * SR)
    env = np.full(n, sustain)
    a = max(1, int(attack * SR))
    env[:a] = np.linspace(0, 1, a)
    if decay:
        d = int(decay * SR)
        env[a : a + d] = np.linspace(1, sustain, len(env[a : a + d]))
    r = max(1, int(release * SR))
    env[-r:] *= np.linspace(1, 0, r)
    return env


def lowpass(x, cutoff, order=2):
    sos = signal.butter(order, cutoff, "lowpass", fs=SR, output="sos")
    return signal.sosfilt(sos, x)


def highpass(x, cutoff, order=2):
    sos = signal.butter(order, cutoff, "highpass", fs=SR, output="sos")
    return signal.sosfilt(sos, x)


def bandpass(x, low, high, order=2):
    sos = signal.butter(order, [low, high], "bandpass", fs=SR, output="sos")
    return signal.sosfilt(sos, x)


# ---------------------------------------------------------------- harmony
# D minor, i–VI–III–VII (Dm, Bb, F, C), two bars each.
CHORDS = [
    (50, [62, 65, 69, 74]),  # Dm
    (46, [62, 65, 70, 74]),  # Bb
    (41, [60, 65, 69, 72]),  # F
    (48, [60, 64, 67, 72]),  # C
]


def chord_at(time):
    index = int(time // (BAR * 2)) % len(CHORDS)
    return CHORDS[index]


# ---------------------------------------------------------------- layers
left = np.zeros(N)
right = np.zeros(N)
# Synths and pads go on a bus that ducks under the kick (sidechain pump).
duck_left = np.zeros(N)
duck_right = np.zeros(N)
KICKS = []


def add(start, clip, gain=1.0, pan=0.0, duck=False):
    """pan -1 (left) .. 1 (right), constant-power."""
    angle = (pan + 1) * np.pi / 4
    place(duck_left if duck else left, start, clip, gain * np.cos(angle))
    place(duck_right if duck else right, start, clip, gain * np.sin(angle))


def sidechain(depth=0.6, attack=0.006, release=0.22):
    """Gain curve that dips on every kick and swells back."""
    gain = np.ones(N)
    shape_len = int((attack + release) * SR)
    t = np.arange(shape_len) / SR
    curve = np.where(t < attack, 1 - depth * t / attack, 1 - depth * np.exp(-(t - attack) / (release / 3.2)))
    for at in KICKS:
        i = int(at * SR)
        j = min(N, i + shape_len)
        gain[i:j] = np.minimum(gain[i:j], curve[: j - i])
    return gain


# ---------------------------------------------------------------- synth groove
def saw_stack(freq, t, voices=5, spread=0.012):
    """Detuned supersaw."""
    out = np.zeros_like(t)
    for v in range(voices):
        detune = 1 + spread * (v - (voices - 1) / 2) / (voices - 1)
        out += signal.sawtooth(2 * np.pi * freq * detune * t + v * 1.7)
    return out / voices


def filtered(raw, dark_hz, env):
    """Cheap filter envelope: crossfade a dark copy into the raw tone."""
    dark = lowpass(raw, dark_hz, order=4)
    mid = lowpass(raw, dark_hz * 4, order=2)
    return dark + env * (mid - dark)


def synth_bass(freq, length, brightness):
    t = t_axis(length)
    raw = 0.6 * signal.sawtooth(2 * np.pi * freq * t) + 0.5 * signal.square(2 * np.pi * freq * 0.5 * t, 0.5) * 0.6
    env = np.exp(-t * 18) * brightness
    tone = filtered(raw, 180 + 500 * brightness, env)
    tone += 0.5 * np.sin(2 * np.pi * freq * 0.5 * t)  # sub
    return np.tanh(tone * 1.8) * adsr(length, 0.003, 0.03, sustain=0.85, decay=0.05)


def stab(notes, length, brightness):
    t = t_axis(length)
    raw = sum(saw_stack(hz(n), t) for n in notes) / len(notes)
    env = np.exp(-t * 9)
    return filtered(raw, 500 + 2200 * brightness, env) * adsr(length, 0.004, 0.08, sustain=0.5, decay=0.12)


def arp_note(freq, length):
    t = t_axis(length)
    raw = 0.55 * signal.square(2 * np.pi * freq * t, 0.3) + 0.45 * signal.sawtooth(2 * np.pi * freq * 1.003 * t)
    return filtered(raw, 1400, np.exp(-t * 14)) * adsr(length, 0.002, 0.05, sustain=0.4, decay=0.06)


def tanpura_drone():
    t = t_axis(LENGTH)
    out = np.zeros_like(t)
    for root, level in ((38, 1.0), (45, 0.7), (50, 0.45)):  # D2, A2, D3
        f = hz(root)
        for k in range(1, 9):
            shimmer = 1 + 0.35 * np.sin(2 * np.pi * (0.13 * k) * t + k)
            out += level * shimmer * np.sin(2 * np.pi * f * k * t * (1 + 0.0007 * k)) / k**1.3
    out = lowpass(out, 1800)
    env = np.clip(t / 3.0, 0, 1) * np.clip((LENGTH - t) / 4.0, 0, 1)
    return out * env


def pad_note(freq, length):
    t = t_axis(length)
    tone = sum(np.sin(2 * np.pi * freq * d * t + p) for d, p in ((1, 0), (1.004, 1.3), (0.996, 2.1), (2.0, 0.4)))
    tone += 0.3 * signal.sawtooth(2 * np.pi * freq * t)
    return lowpass(tone, 2400) * adsr(length, 0.9, 1.2)


def pluck(freq, length=1.4, brightness=0.6):
    """Karplus–Strong with a little sympathetic buzz, sitar-ish."""
    n = int(length * SR)
    period = int(SR / freq)
    buf = rng.uniform(-1, 1, period)
    out = np.empty(n)
    decay = 0.996
    for i in range(n):
        value = buf[i % period]
        out[i] = value
        nxt = buf[(i + 1) % period]
        buf[i % period] = decay * (brightness * value + (1 - brightness) * nxt)
    buzz = np.tanh(out * 3.0) * 0.25
    return (out + buzz) * adsr(length, 0.002, 0.3)


def kick():
    t = t_axis(0.45)
    sweep = 48 + 90 * np.exp(-t * 28)
    phase = 2 * np.pi * np.cumsum(sweep) / SR
    return np.sin(phase) * np.exp(-t * 7.5)


def clap():
    t = t_axis(0.25)
    noise = bandpass(rng.standard_normal(len(t)), 900, 5200)
    env = np.exp(-t * 22) * (1 + 0.6 * (t < 0.012))
    return noise * env * 0.6


def hat(open_=False):
    t = t_axis(0.2 if open_ else 0.06)
    noise = highpass(rng.standard_normal(len(t)), 7000)
    return noise * np.exp(-t * (18 if open_ else 70)) * 0.35


def bass_note(freq, length):
    t = t_axis(length)
    tone = np.sin(2 * np.pi * freq * t) + 0.25 * np.sin(2 * np.pi * freq * 2 * t)
    return np.tanh(tone * 1.4) * adsr(length, 0.005, 0.08, sustain=0.7, decay=0.12)


def riser(length):
    t = t_axis(length)
    noise = rng.standard_normal(len(t))
    swept = np.zeros_like(t)
    chunks = 24
    size = len(t) // chunks
    for c in range(chunks):
        a, b = c * size, len(t) if c == chunks - 1 else (c + 1) * size
        centre = 400 * (16 ** (c / chunks))
        swept[a:b] = bandpass(noise[a:b], centre * 0.7, min(centre * 1.6, 18000))
    tone = np.sin(2 * np.pi * np.cumsum(180 + 700 * (t / length) ** 2) / SR) * 0.25
    return (swept + tone) * (t / length) ** 2


def impact():
    t = t_axis(2.2)
    boom = np.sin(2 * np.pi * np.cumsum(70 * np.exp(-t * 3) + 32) / SR) * np.exp(-t * 2.4)
    crash = highpass(rng.standard_normal(len(t)), 3000) * np.exp(-t * 3.2) * 0.25
    return boom + crash


def whoosh():
    t = t_axis(0.7)
    noise = rng.standard_normal(len(t))
    shaped = bandpass(noise, 500, 6000)
    env = np.sin(np.pi * t / 0.7) ** 2
    return shaped * env * 0.22


def ui_click():
    t = t_axis(0.05)
    blip = np.sin(2 * np.pi * 2300 * t) * np.exp(-t * 160)
    tick = highpass(rng.standard_normal(len(t)), 3000) * np.exp(-t * 260) * 0.5
    return (blip + tick) * 0.5


def key_tick():
    t = t_axis(0.025)
    return highpass(rng.standard_normal(len(t)), 2500) * np.exp(-t * 300) * 0.25


# ---------------------------------------------------------------- arrange
drone = tanpura_drone()
add(0, drone, 0.06, -0.15, duck=True)
add(0, drone, 0.06, 0.15, duck=True)

# Pads: every two bars, from the start to the end card.
time = 0.0
while time < FINAL_AT:
    _, notes = chord_at(time)
    length = BAR * 2 + 0.6
    swell = 0.55 if time < GROOVE_IN else 0.75
    for i, note in enumerate(notes):
        add(time, pad_note(hz(note), length), 0.03 * swell, (-0.5, 0.5, -0.25, 0.25)[i], duck=True)
    time += BAR * 2

# Synth bass: a syncopated 16th groove (offsets in semitones, None = rest).
SIXTEENTH = BEAT / 4
BASS_PATTERN = [0, None, 0, 12, None, 0, None, 10, 0, None, 7, None, 0, 12, None, 3]
BASS_LENGTHS = [1, 0, 1, 1, 0, 2, 0, 1, 1, 0, 2, 0, 1, 1, 0, 1]
step = 0
time = GROOVE_IN
while time < 50.0:
    root, _ = chord_at(time)
    offset = BASS_PATTERN[step % 16]
    in_build = RISE_AT + 0.6 <= time < DROP_AT
    if offset is not None and not in_build:
        # The filter opens as the film goes on; full after the drop.
        brightness = 0.25 if time < DRUMS_IN else 0.45 if time < 28 else 0.7 if time < DROP_AT else 1.0
        level = 0.10 if time < DRUMS_IN else 0.15
        length = SIXTEENTH * BASS_LENGTHS[step % 16] - 0.01
        add(time, synth_bass(hz(root - 12 + offset), length, brightness), level, 0.0, duck=True)
    time += SIXTEENTH
    step += 1

# Chord stabs: off-beat supersaw hits with a push into each second beat.
STAB_STEPS = {2, 6, 7, 10, 14}
step = 0
time = DRUMS_IN
while time < 50.0:
    _, notes = chord_at(time)
    if step % 16 in STAB_STEPS and not (RISE_AT <= time < DROP_AT):
        brightness = min(1.0, 0.25 + (time - DRUMS_IN) / 30)
        voicing = [n - 12 for n in notes[1:]] + [notes[0]]
        level = 0.11 if time < DROP_AT else 0.13
        add(time, stab(voicing, SIXTEENTH * 1.6, brightness), level, (-0.35, 0.35)[step % 2], duck=True)
    time += SIXTEENTH
    step += 1

# Arpeggio: 16ths up and down the chord after the drop.
ARP_ORDER = [0, 1, 2, 3, 4, 3, 2, 1]
step = 0
time = DROP_AT
while time < 50.0:
    _, notes = chord_at(time)
    tones = notes + [notes[0] + 12]
    note = tones[ARP_ORDER[step % 8]] + 12
    add(time, arp_note(hz(note), SIXTEENTH * 0.9), 0.07, np.sin(step * 0.7) * 0.6, duck=True)
    time += SIXTEENTH
    step += 1

# Drums.
time = DRUMS_IN
while time < 50.0:
    beat = round((time - DRUMS_IN) / BEAT) % 4
    if not (RISE_AT <= time < DROP_AT):
        if beat in (0, 2) or (time >= DROP_AT and beat in (1, 3)):
            KICKS.append(time)
            add(time, kick(), 0.75 if time > 45 else 0.62)
        if beat in (1, 3):
            add(time, clap(), 0.26, 0.1)
    time += BEAT
time = HATS_IN
while time < 50.0:
    if not (RISE_AT <= time < DROP_AT):
        offbeat = round((time - HATS_IN) / (BEAT / 2)) % 2 == 1
        add(time, hat(open_=offbeat and time > 45), 0.18 if offbeat else 0.10, 0.35)
    time += BEAT / 2

# Plucks: a Kafi-flavoured figure over each chord.
FIGURE = [0, 2, 3, 2, 4, 3, 2, 1]
time = PLUCK_IN
while time < 50.0:
    _, notes = chord_at(time)
    pool = sorted(set(notes + [notes[0] + 12, notes[1] + 12]))
    step = round((time - PLUCK_IN) / (BEAT / 2))
    if step % 8 in (0, 2, 3, 5, 6) and not (RISE_AT <= time < DROP_AT):
        note = pool[FIGURE[step % 8] % len(pool)] + 12
        add(time, pluck(hz(note), 1.1), 0.18, (-0.45, 0.45)[step % 2])
    time += BEAT / 2

# Intro: shimmer riser into the window landing, soft impact.
add(1.2, riser(2.5), 0.10)
add(3.75, impact(), 0.30)

# Build into "Generate" and the drop.
add(RISE_AT, riser(DROP_AT - RISE_AT), 0.40)
add(DROP_AT, impact(), 0.42)

# End card: one long D-minor-add9 chord and a last pluck.
for i, note in enumerate([50, 57, 62, 64, 65, 69]):
    add(FINAL_AT, pad_note(hz(note), 4.4), 0.06, (-0.6, 0.6, -0.3, 0.3, -0.1, 0.1)[i])
add(FINAL_AT, impact(), 0.30)
add(FINAL_AT + 0.4, pluck(hz(74), 3.0, 0.7), 0.22)

# UI sounds.
for t in CLICKS:
    add(t, ui_click(), 0.55, 0.1)
for start, length in TYPING:
    count = max(3, int(length * 14))
    for k in range(count):
        add(start + k * length / count + rng.uniform(0, 0.015), key_tick(), 0.6, 0.1)
for t in WHOOSHES:
    add(t, whoosh(), 1.0)

# ---------------------------------------------------------------- master
pump = sidechain()
left += duck_left * pump
right += duck_right * pump
stereo = np.stack([left, right], axis=1)
fade = int(3.0 * SR)
stereo[-fade:] *= np.linspace(1, 0, fade)[:, None]
stereo[: int(0.05 * SR)] *= np.linspace(0, 1, int(0.05 * SR))[:, None]
stereo /= np.max(np.abs(stereo))
stereo = np.tanh(stereo * 1.15) / np.tanh(1.15)  # light glue; loudness is set by ffmpeg after
stereo *= 0.89 / np.max(np.abs(stereo))  # peak about -1 dBFS

out = Path(__file__).resolve().parent / "soundtrack-raw.wav"
sf.write(out, stereo.astype(np.float32), SR, subtype="PCM_16")
print("wrote", out)
