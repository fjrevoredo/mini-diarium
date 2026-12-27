#!/usr/bin/env python3
"""Prints the WebView settings (localStorage) of Fenmark, read-only. Save the output before and after a test, sort it, and compare."""
import glob, os, sqlite3
for f in glob.glob(os.path.expanduser('~/Library/WebKit/com.minidiarium/WebsiteData/Default/*/*/LocalStorage/localstorage.sqlite3')):
    c = sqlite3.connect('file:' + f + '?mode=ro', uri=True)
    for k, v in sorted(c.execute('select key,value from ItemTable')):
        print(k, '=', v.decode('utf-16le') if isinstance(v, bytes) else v)
