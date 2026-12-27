"""Generate invented Mini Diary JSON, including one image and same-day entries."""
import argparse
import base64
from datetime import date, timedelta
import json
from pathlib import Path
import struct
import zlib


def picture_data_url():
    def chunk(name, data):
        body = name + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    width, height = 140, 70
    rows = bytearray()
    for y in range(height):
        rows.append(0)
        for x in range(width):
            if (x - 70) ** 2 + (y - 35) ** 2 <= 16 ** 2:
                rows.extend((251, 182, 67))
            elif 15 <= x <= 125 and 18 <= y <= 52:
                rows.extend((21, 104, 137))
            else:
                rows.extend((248, 234, 212))
    png = b"\x89PNG\r\n\x1a\n" + chunk(
        b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    ) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")
    return "data:image/png;base64," + base64.b64encode(png).decode()


def write_visual(path):
    today = date.today()
    entries = []
    for n in range(1, 10):
        day = today if n <= 3 else today - timedelta(days=n)
        text = "<p><strong>Grüße aus Österreich. ÄÖÜ äöü ß. 😀 🦉</strong></p>"
        if n == 1:
            text += f'<p><img src="{picture_data_url()}" alt="Synthetic colored shapes"></p>'
        for line in range(1, 12):
            text += f"<p>Entry {n} line {line} — A little fox rests on a green hill.</p>"
        entries.append({"id": n, "date": str(day), "title": f"Print sample {n:02}", "text": text})
    path.write_text(json.dumps({"entries": entries}, ensure_ascii=False), encoding="utf-8")


def write_large(path, entries):
    text = "<p>" + ("A fox rests by a green hill. " * 3448) + "</p>"
    with path.open("w", encoding="utf-8") as output:
        output.write('{"entries":[')
        for index in range(entries):
            if index:
                output.write(",")
            day = date(2000, 1, 1) + timedelta(days=index)
            output.write(json.dumps({
                "id": index, "date": str(day), "title": f"Invented entry {index + 1}", "text": text,
            }))
        output.write("]}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kind", choices=("visual", "large"))
    parser.add_argument("output", type=Path)
    parser.add_argument("--entries", type=int, default=1800)
    args = parser.parse_args()
    if args.entries < 1:
        parser.error("--entries must be positive")
    if args.kind == "visual":
        write_visual(args.output)
    else:
        write_large(args.output, args.entries)
    print(f"{args.output.stat().st_size} bytes")
