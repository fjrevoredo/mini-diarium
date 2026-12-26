#!/usr/bin/env python3
"""make-files.py <folder> [--big] [--huge]: writes invented import files. --big: about 183 MB, --huge: about 913 MB (writes both)."""
import base64, json, os, struct, sys, zlib
if len(sys.argv) < 2: sys.exit(__doc__)
out = sys.argv[1]; os.makedirs(out, exist_ok=True); p = lambda n: os.path.join(out, n)
def entry(i, d, t, x, g=()): return dict(id=i, date=d, title=t, text=x, tags=list(g), word_count=3, date_created=d + 'T10:00:00Z', date_updated=d + 'T10:00:00Z')
def save(n, o): json.dump(o, open(p(n), 'w'), ensure_ascii=False)
def journal(n, es): save(n, {'metadata': {'version': '1'}, 'entries': [entry(i + 1, *e) for i, e in enumerate(es)]})
def chunk(t, d): return struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d))
raw = b''.join(b'\0' + bytes(v for x in range(64) for v in (x * 4, y * 4, 128)) for y in range(64))
png = b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 64, 64, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b'')
open(p('picture.png'), 'wb').write(png)
img = lambda b: '<img src="data:image/png;base64,' + base64.b64encode(b).decode() + '">'
P = lambda s: '<p>' + s + '</p>'
# one bad date between two good entries: nothing must be imported
journal('bad-date.json', [('2026-11-01', 'good before', P('x')), ('2026-13-45', 'bad', P('x')), ('2026-11-02', 'good after', P('x'))])
journal('damaged-picture.json', [('2026-10-01', 'good picture', P('a') + img(png)), ('2026-10-02', 'damaged picture', P('b') + img(b'\x89PNG\r\n\x1a\n' + b'broken' * 30))])
journal('hostile.json', [('2026-10-05', 'hostile', '<p onclick="alert(1)">Text <strong>bold</strong></p><script>alert("X")</script><img src="https://example.invalid/x.png" onerror="alert(2)"><iframe src="https://example.invalid"></iframe>')])
long = ''.join(P(f'Paragraph {i}: Größe, Straße, ÄÖÜ äöü ß. ' + 'One more invented sentence for the page break. ' * 5) for i in range(1, 41))
journal('print.json', [('2026-12-20', 'Short ÄÖÜ äöü ß', P('Emoji: 😀 🎉 👩‍👩‍👧 🇩🇪 ❤️ 👍🏽') + P('é è ñ ç „quote“ € 日本語') + '<ul><li>one</li><li>two</li></ul><blockquote><p>quote</p></blockquote>'), ('2026-12-21', 'Long entry', long + P('LAST LINE'))])
save('dayone.json', {'metadata': {'version': '1.0'}, 'entries': [{'uuid': 'A1', 'creationDate': '2026-12-03T10:00:00Z', 'timeZone': 'Europe/Berlin', 'text': '# Day One\n\n' + 'x' * 85 + 'äöüß😀é' * 20 + ' <name@example.com>', 'tags': ['dayone', 'Übung']}]})
save('jrnl.json', {'tags': {'@work': 1}, 'entries': [{'title': 'jrnl ü', 'body': 'Mail to <name@example.com>', 'date': '2026-10-10', 'time': '09:30', 'tags': ['@work'], 'starred': False}]})
def bulk(name, copies):
    body = P('lorem ipsum ' * 250); first = True
    with open(p(name), 'w') as f:
        f.write('{"entries":[')
        for _ in range(copies):
            for i in range(60000):
                f.write(('' if first else ',') + json.dumps(entry(i + 1, '20%02d-%02d-%02d' % (i % 20, i % 12 + 1, i % 28 + 1), 'Big %d' % i, body, ['bulk']))); first = False
        f.write(']}')
if '--big' in sys.argv or '--huge' in sys.argv: bulk('big.json', 1)
if '--huge' in sys.argv: bulk('huge.json', 5)
