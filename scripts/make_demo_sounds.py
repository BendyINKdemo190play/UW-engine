"""Генерирует короткие демонстрационные звуки для демо-проекта.

Запуск из корня репозитория:  python3 scripts/make_demo_sounds.py
Пишет assets/demo/*.wav (16 бит, моно, 22050 Гц). Звуки синтетические:
тоны с огибающей, без чужих записей, поэтому их можно использовать свободно.
"""
import math
import struct
import wave
from pathlib import Path

RATE = 22050
OUT = Path(__file__).resolve().parent.parent / "assets" / "demo"


def tone(freq_from, freq_to, seconds, decay=6.0, volume=0.6):
    """Тон, у которого частота плавно меняется от freq_from к freq_to, с экспоненциальным затуханием."""
    n = int(RATE * seconds)
    out = []
    phase = 0.0
    for i in range(n):
        t = i / n
        freq = freq_from + (freq_to - freq_from) * t
        phase += 2 * math.pi * freq / RATE
        env = math.exp(-decay * t) * min(1.0, i / (RATE * 0.005))
        out.append(volume * env * math.sin(phase))
    return out


def sequence(parts):
    """Склеивает куски: каждый кусок — список сэмплов."""
    out = []
    for p in parts:
        out.extend(p)
    return out


def write(name, samples):
    OUT.mkdir(parents=True, exist_ok=True)
    path = OUT / name
    with wave.open(str(path), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(b"".join(struct.pack("<h", int(max(-1, min(1, s)) * 32767)) for s in samples))
    print("записан", path)


write("shot.wav", tone(1200, 300, 0.12, decay=8))
write("hit.wav", tone(180, 90, 0.08, decay=20, volume=0.8))
write("enemy_died.wav", tone(420, 80, 0.4, decay=4))
write("unit_placed.wav", tone(1500, 1500, 0.05, decay=30, volume=0.4))
write("coin.wav", sequence([tone(880, 880, 0.08, decay=10, volume=0.5), tone(1320, 1320, 0.2, decay=8, volume=0.5)]))
write("wave_started.wav", tone(300, 600, 0.5, decay=2))
write("victory.wav", sequence([tone(523, 523, 0.15, decay=4), tone(659, 659, 0.15, decay=4), tone(784, 784, 0.15, decay=4), tone(1047, 1047, 0.35, decay=3)]))
write("defeat.wav", tone(400, 150, 0.8, decay=2.5))
