"""Writes server/src/icons.txt from Phosphor's npm package: python3 server/icons.py PACKAGE_FOLDER
One line for each icon: its name, the words Phosphor has for it, and what stands inside its picture."""
import re
import sys
from pathlib import Path

package = Path(sys.argv[1])
found = re.findall(r'readonly name: "([\w-]+)";.*?readonly tags: readonly \[(.*?)\]', (package/'dist/icons.d.ts').read_text(), re.S)
with open(Path(__file__).parent/'src/icons.txt', 'w') as out:
    print('# Phosphor Icons, https://phosphoricons.com. MIT License, Copyright (c) 2023 Phosphor Icons', file=out)
    for name, tags in sorted(found):
        picture = (package/f'assets/duotone/{name}-duotone.svg').read_text()
        words = ','.join(t for t in re.findall(r'"([^"]+)"', tags) if not t.startswith('*'))
        print(name, words.lower(), re.search(r'<svg[^>]*>(.*)</svg>', picture, re.S)[1].strip(), sep='|', file=out)
