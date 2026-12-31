#!/usr/bin/env python3
"""Puts everything together: base.toy, all programs, the menu. Makes cart.s, cart.bin, cart.bin.sym.   build.py [only these programs …]"""
import hashlib, os, re, sys
HERE = os.path.dirname(os.path.abspath(__file__)); os.chdir(HERE); sys.path[:0] = [HERE, HERE + '/../helper']
from toy import Toy; from asm import Asm; import fall, maze
BASE, DATA, END, SUM = 0x117000, 0x123000, 0x136000, 0xBA69
APPS = [l.split('|') for l in open('apps.txt').read().split('\n') if l.strip() and l[0] != '#']   # file | name | one line about it
NEEDS = {'fox': 'ray', 'shooter': 'ray'}      # ray.toy is a part of its own, which these two share
ASSEMBLER = {'fall': fall.SOURCE, 'maze': maze.SOURCE}; FRONT = 8       # these two aren't .toy. So many programs come before the core
def source(f):
    """A program for toy.py. The labels and constants of those in assembler get the program's name in front, because all others are in one file with them."""
    if f not in ASSEMBLER: return open(f + '.toy').read()
    t = '\n'.join(l.split(';')[0].rstrip() for l in ASSEMBLER[f].split('\n')); mine = set(re.findall(r'^(\w+)(?::|\s*=)', t, re.M))
    return f'asm {f}() {{\n' + re.sub(r'(?<![$\w\[])([a-z]\w*)\b', lambda m: f'{f}_{m[1]}' if m[1] in mine else m[1], t) + '\n}'
def build():
    """The parts, one behind the other: eight programs, what all of them share ("core", with the menu), the other programs, and ray. Any choice
    of them may be in the memory. Each begins with the number of this version, and its words add up to BA69, so the menu lists what's there."""
    text = open('base.toy').read() + 'int scratch[702];     // for the maze and the waterfall\n'; names = [a[0] for a in APPS]; parts = names[:FRONT] + ['ray'] + names[FRONT:]
    for f in parts: text += f'\nasm part_{f}() {{\n        DC.L 0\n}}\n' + source(f) + f'\nasm end_{f}() {{\n        DC.W 0\n}}\n'
    q = lambda s: '"' + s + '"'
    text += 'asm rest() {\n}\n'
    text += 'func appname(i) {' + ''.join(f'if (i == {i}) {{ return {q(a[1])}; }}' for i, a in enumerate(APPS)) + ' return ""; }\n'
    text += 'func appline(i) {' + ''.join(f'if (i == {i}) {{ return {q(a[2])}; }}' for i, a in enumerate(APPS)) + ' return ""; }\n'
    text += 'func runapp(i) {' + ''.join(f'if (i == {i}) {{ {a[0]}(); return; }}' for i, a in enumerate(APPS)) + '}\n'
    text += 'asm places() {\n' + ''.join(f'        DC.L f_part_{f}\n        DC.L f_end_{f}\n' for f in names + ['ray']) + '}\n'
    text += f'const APPS = {len(APPS)}; const RAY = {len(APPS)};\nfunc needs(i) {{ return ' + ' || '.join(f'i == {names.index(n)}' for n in NEEDS) + '; }\n' + open('menu.toy').read()
    t = Toy(text, DATA); body = t.go()
    one, two, shared, rest, tail = (body.index(x) for x in (f'\nf_part_{names[0]}:', '\nf_part_ray:', '\nf_divide:', '\nf_rest:', '\ntab_'))      # the core goes into the middle: BSR reaches 32 KB
    core = '''
core:   JMP f_begin
number: DC.L 0                      ; the version, the same in all parts
        DC.W ''' + str(len(APPS)) + '''''' + body[shared:one] + body[rest:].rstrip() + '\napps2:  DC.W $4170,$7073,0\napps1:  DC.W $2000\nf_end_core: DC.W 0\n'
    src = body[:shared] + '\nentry:' + body[one:two] + core.rstrip() + body[two:rest] + '\nend:\n'
    open('cart.s', 'w').write(src)
    for _ in range(4):          # short branches wherever they reach
        a = Asm(src, BASE); code, sym, lst = a.go(); lines = src.split('\n'); n = 0; it = iter(lst); 
        for i, raw in enumerate(lines):
            l = raw.split(';')[0].rstrip()
            if re.fullmatch(r'\s*(\w+)\s*=\s*(.+)', l): continue
            if m := re.match(r'(\w+):', l): l = l[m.end():]
            if not l.strip(): continue
            at, _, _ = next(it)
            if (m := re.fullmatch(r'(\s*)(B(?:RA|SR|HI|LS|CC|CS|NE|EQ|VC|VS|PL|MI|GE|LT|GT|LE)) (\w+)', l)) and m[3] in sym and -118 < sym[m[3]] - at < 118 and sym[m[3]] - at not in (2, 4): lines[i] = raw.replace(m[2] + ' ', m[2] + '.S ', 1); n += 1
        src = '\n'.join(lines)
        if not n: break
    order = names[:FRONT] + ['core', 'ray'] + names[FRONT:]; first = lambda f: 'core' if f == 'core' else 'f_part_' + f
    for f in order:             # all parts have whole long words
        _, sym, _ = Asm(src, BASE).go()
        if (sym['f_end_' + f] + 2 - BASE) % 4: src = src.replace(f'\nf_end_{f}:', f'\n        DC.W 0\nf_end_{f}:')
    code, sym, _ = Asm(src, BASE).go(); open('cart.s', 'w').write(src); code = bytearray(code); place = {f: (sym[first(f)] - BASE, sym['f_end_' + f] + 2 - BASE) for f in order}
    if [a for a, _ in place.values()] != [0] + [b for _, b in place.values()][:-1] or max(b for _, b in place.values()) != len(code): raise SystemExit(f'the parts have gaps: {place}')
    alone(src, order)
    number = hashlib.sha256(code).digest()[:4]
    for f, (a, b) in place.items():
        at = sym['number'] - BASE if f == 'core' else a; code[at:at + 4] = number
        total = sum(code[i] << 8 | code[i + 1] for i in range(a, b, 2)); code[b - 2:b] = ((SUM - total) & 0xFFFF).to_bytes(2, 'big')
    if BASE + len(code) > DATA: raise SystemExit(f'too long: {len(code)} bytes')
    if t.end > END: raise SystemExit(f'too much data: up to {t.end:X}')
    open('cart.bin', 'wb').write(code); open('cart.bin.sym', 'w').write(''.join(f'{k} {v & 0xFFFFFFFF:X}\n' for k, v in sym.items()))
    open('parts.txt', 'w').write(''.join(f'{f} {BASE + place[f][0]:X} {BASE + place[f][1]:X} {NEEDS.get(f, "")}'.rstrip() + '\n' for f in names + ['ray', 'core']))
    print(f'{len(code)} bytes at {BASE:X} to {BASE + len(code) - 1:X}, data {DATA:X} to {t.end - 1:X}. ' + ', '.join(f'{f} {b - a}' for f, (a, b) in place.items()))
def alone(src, order):
    """No part may use anything of another one, except for the core and what it needs."""
    part = None; own = {}; uses = []
    for l in src.split('\n'):
        l = l.split(';')[0]; m = re.match(r'(\w+):', l)
        if m and (m[1] == 'core' or m[1].startswith('f_part_')): part = m[1].removeprefix('f_part_')
        if m and part: own[m[1]] = part; l = l[m.end():]
        if part: uses += [(part, w) for w in re.findall(r'\b[A-Za-z]\w*', l)]
    for p, w in uses:
        o = own.get(w)
        if o and o not in (p, 'core', NEEDS.get(p)) and p != 'core': raise SystemExit(f'{p} uses {w} of {o}')
        if o and p == 'core' and o != 'core' and w not in [x + o for x in ('f_', 'f_part_', 'f_end_')]: raise SystemExit(f'the core uses {w} of {o}')
if __name__ == '__main__': build()
