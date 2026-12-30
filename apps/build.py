#!/usr/bin/env python3
"""Puts everything together: base.toy, all programs, the menu. Makes cart.s, cart.bin, cart.bin.sym.   build.py [only these programs …]"""
import os, re, sys
HERE = os.path.dirname(os.path.abspath(__file__)); os.chdir(HERE); sys.path[:0] = [HERE, HERE + '/../helper']
from toy import Toy; from asm import Asm
BASE, DATA, END, SUM = 0x117000, 0x122000, 0x136000, 0xBA69
APPS = [l.split('|') for l in open('apps.txt').read().split('\n') if l.strip() and l[0] != '#']   # file | name | one line about it
def build():
    text = open('base.toy').read()
    for n, (f, *_) in enumerate(APPS):
        if n in (0, 7): text += f'\nasm mark{n}() {{\n}}\n'
        if f == 'fox': text += open('ray.toy').read()
        text += f'\n// ---- {f}\n' + open(f + '.toy').read()
    q = lambda s: '"' + s + '"'
    text += 'asm mark99() {\n}\n'
    text += 'func appname(i) {' + ''.join(f'if (i == {i}) {{ return {q(a[1])}; }}' for i, a in enumerate(APPS)) + ' return ""; }\n'
    text += 'func appline(i) {' + ''.join(f'if (i == {i}) {{ return {q(a[2])}; }}' for i, a in enumerate(APPS)) + ' return ""; }\n'
    text += 'func runapp(i) {' + ''.join(f'if (i == {i}) {{ {a[0]}(); return; }}' for i, a in enumerate(APPS)) + '}\n'
    text += f'const APPS = {len(APPS)};\n' + open('menu.toy').read()
    t = Toy(text, DATA); body = t.go()
    a, b, c, e, f = (body.index(x) for x in ('\nf_mark0:', '\nf_mark7:', '\nf_divide:', '\nf_mark99:', '\ntab_')); body = body[:c] + body[a:b] + body[c:a] + body[e:f] + body[b:e] + body[f:]     # what all of them share goes into the middle: BSR reaches 32 KB
    head = f'''entry:  JMP f_begin
        DC.L $544F5953              ; "TOYS"
        DC.W 1                      ; version
        DC.W {len(APPS)}
'''
    src = head + body + 'apps2:  DC.W $4170,$7073,0\napps1:  DC.W $2000\ncheck:  DC.W 0\n'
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
    code, sym, _ = Asm(src, BASE).go(); open('cart.s', 'w').write(src); code = bytearray(code)
    if len(code) % 4: code += b'\0\0'
    total = sum(code[i] << 8 | code[i + 1] for i in range(0, len(code), 2)); fix = (SUM - total) & 0xFFFF; at = sym['check'] - BASE; code[at:at + 2] = fix.to_bytes(2, 'big')
    if BASE + len(code) > DATA: raise SystemExit(f'too long: {len(code)} bytes')
    if t.end > END: raise SystemExit(f'too much data: up to {t.end:X}')
    open('cart.bin', 'wb').write(code); open('cart.bin.sym', 'w').write(''.join(f'{k} {v & 0xFFFFFFFF:X}\n' for k, v in sym.items()))
    funcs = sorted((v, k) for k, v in sym.items() if k.startswith('f_')); start = {}
    print(f'{len(code)} bytes at {BASE:X} to {BASE + len(code) - 1:X}, data {DATA:X} to {t.end - 1:X}')
if __name__ == '__main__': build()
