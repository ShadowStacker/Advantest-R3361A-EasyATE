"""A small 68000 assembler. Same spelling as dis68k.py prints, plus labels and constants:
     name = $1AC000        name:        DC.W, DC.L, DS.B        ; comment
   assemble(text, org) -> (bytes, labels, listing). Everything it makes is taken apart again with dis68k.py and compared."""
import re, sys
sys.path.insert(0, __import__('os').path.dirname(__import__('os').path.abspath(__file__)))
import dis68k
CC = 'T F HI LS CC CS NE EQ VC VS PL MI GE LT GT LE'.split()
SZ = {'B': 0, 'W': 1, 'L': 2}

class Asm:
    def __init__(s, text, org, defines=None):
        s.lines = text.split('\n'); s.org = org; s.sym = dict(defines or {}); s.final = False
    def num(s, t):
        t = t.strip()
        def one(x):
            x = x.strip()
            if x.startswith('$'): return int(x[1:], 16)
            if re.fullmatch(r'\d+', x): return int(x)
            if x == '*': return s.at
            if '*' in x: a, b = x.split('*'); return one(a) * one(b)
            if x in s.sym: return s.sym[x]
            if s.final: raise ValueError(f'unknown: {x}')
            return 0x7FFFFF if x[0].islower() else 0
        out = 0
        for sign, x in re.findall(r'([+-]?)\s*([^+\-\s]+)', t): out += -one(x) if sign == '-' else one(x)
        return out
    def ea(s, t, size, need=None):
        """-> (mode, reg, extension words)"""
        t = t.strip()
        if m := re.fullmatch(r'D([0-7])', t): return 0, int(m[1]), []
        if m := re.fullmatch(r'A([0-7])', t): return 1, int(m[1]), []
        if m := re.fullmatch(r'\(A([0-7])\)', t): return 2, int(m[1]), []
        if m := re.fullmatch(r'\(A([0-7])\)\+', t): return 3, int(m[1]), []
        if m := re.fullmatch(r'-\(A([0-7])\)', t): return 4, int(m[1]), []
        if m := re.fullmatch(r'(.+)\(A([0-7])\)', t):
            d = s.num(m[1]); assert not s.final or -32768 <= d < 32768, t
            return 5, int(m[2]), [d & 0xFFFF]
        if m := re.fullmatch(r'(.*)\(A([0-7]),([DA])([0-7])\.([WL])\)', t):
            d = s.num(m[1] or '0'); assert not s.final or -128 <= d < 128, t
            return 6, int(m[2]), [(m[3] == 'A') << 15 | int(m[4]) << 12 | (m[5] == 'L') << 11 | d & 0xFF]
        if m := re.fullmatch(r'(.+)\(PC\)', t):
            d = s.num(m[1]) - (s.at + 2); assert not s.final or -32768 <= d < 32768, t
            return 7, 2, [d & 0xFFFF]
        if t.startswith('#'):
            v = s.num(t[1:])
            return 7, 4, [v >> 16 & 0xFFFF, v & 0xFFFF] if size == 'L' else [v & (0xFF if size == 'B' else 0xFFFF)]
        if t.endswith('.W'): return 7, 0, [s.num(t[:-2]) & 0xFFFF]
        v = s.num(t); return 7, 1, [v >> 16 & 0xFFFF, v & 0xFFFF]
    def regs(s, t, down):
        n = [f'D{i}' for i in range(8)] + [f'A{i}' for i in range(8)]; m = 0
        for p in t.split('/'):
            a, _, b = p.partition('-'); a, b = n.index(a), n.index(b or a)
            for i in range(a, b + 1): m |= 1 << (15 - i if down else i)
        return m
    def one(s, op, args):
        name, _, z = op.partition('.')
        E = lambda t, size=z or 'W': s.ea(t, size)
        def field(e): return e[0] << 3 | e[1]
        if name == 'DC': return [w for a in args for w in ([s.num(a) & 0xFFFF] if z == 'W' else [s.num(a) >> 16 & 0xFFFF, s.num(a) & 0xFFFF])]
        if name in ('NOP', 'RTS', 'RTE', 'RTR'): return [{'NOP': 0x4E71, 'RTS': 0x4E75, 'RTE': 0x4E73, 'RTR': 0x4E77}[name]]
        if name == 'MOVEQ': v = s.num(args[0][1:]); return [0x7000 | int(args[1][1]) << 9 | v & 0xFF]
        if name == 'MOVEM':
            if re.match(r'[DA]\d', args[0]) : e = E(args[1]); return [0x4880 | (z == 'L') << 6 | field(e), s.regs(args[0], e[0] == 4)] + e[2]
            save = s.at; s.at += 2; e = E(args[0]); s.at = save
            return [0x4C80 | (z == 'L') << 6 | field(e), s.regs(args[1], False)] + e[2]
        if name in ('MOVE', 'MOVEA'):
            if args[1] == 'SR': e = E(args[0], 'W'); return [0x46C0 | field(e)] + e[2]
            if args[0] == 'SR': e = E(args[1], 'W'); return [0x40C0 | field(e)] + e[2]
            if args[1] == 'USP': return [0x4E60 | int(args[0][1])]
            if args[0] == 'USP': return [0x4E68 | int(args[1][1])]
            a, b = E(args[0]), E(args[1])
            return [{'B': 1, 'W': 3, 'L': 2}[z] << 12 | b[1] << 9 | b[0] << 6 | field(a)] + a[2] + b[2]
        if name == 'LEA': e = E(args[0], 'L'); return [0x41C0 | int(args[1][1]) << 9 | field(e)] + e[2]
        if name == 'PEA': e = E(args[0], 'L'); return [0x4840 | field(e)] + e[2]
        if name in ('JSR', 'JMP'): e = E(args[0], 'L'); return [(0x4E80 if name == 'JSR' else 0x4EC0) | field(e)] + e[2]
        if name in ('ADDQ', 'SUBQ'): e = E(args[1]); q = s.num(args[0][1:]); assert 1 <= q <= 8; return [0x5000 | (q & 7) << 9 | (name == 'SUBQ') << 8 | SZ[z] << 6 | field(e)] + e[2]
        if name in ('ORI', 'ANDI', 'SUBI', 'ADDI', 'EORI', 'CMPI'):
            k = {'ORI': 0, 'ANDI': 1, 'SUBI': 2, 'ADDI': 3, 'EORI': 5, 'CMPI': 6}[name]; i = E(args[0]); 
            if args[1] == 'SR': return [k << 9 | 0x7C] + i[2]
            e = E(args[1]); return [k << 9 | SZ[z] << 6 | field(e)] + i[2] + e[2]
        if name in ('BTST', 'BCHG', 'BCLR', 'BSET'):
            k = ['BTST', 'BCHG', 'BCLR', 'BSET'].index(name); e = E(args[1], 'B')
            if args[0][0] == '#': return [0x800 | k << 6 | field(e), s.num(args[0][1:])] + e[2]
            return [0x100 | int(args[0][1]) << 9 | k << 6 | field(e)] + e[2]
        if name in ('CLR', 'NEG', 'NOT', 'TST', 'NEGX'):
            e = E(args[0]); return [{'NEGX': 0x4000, 'CLR': 0x4200, 'NEG': 0x4400, 'NOT': 0x4600, 'TST': 0x4A00}[name] | SZ[z] << 6 | field(e)] + e[2]
        if name == 'SWAP': return [0x4840 | int(args[0][1])]
        if name == 'EXT': return [(0x48C0 if z == 'L' else 0x4880) | int(args[0][1])]
        if name == 'EXG':
            a, b = args
            if a[0] == b[0]: return [(0xC140 if a[0] == 'D' else 0xC148) | int(a[1]) << 9 | int(b[1])]
            if a[0] == 'A': a, b = b, a
            return [0xC188 | int(a[1]) << 9 | int(b[1])]
        if name == 'LINK': return [0x4E50 | int(args[0][1]), s.num(args[1][1:]) & 0xFFFF]
        if name == 'UNLK': return [0x4E58 | int(args[0][1])]
        if name == 'CMPM': return [0xB108 | int(args[1][2]) << 9 | SZ[z] << 6 | int(args[0][2])]
        if name in ('ADDA', 'SUBA', 'CMPA'):
            e = E(args[0]); return [{'ADDA': 0xD0C0, 'SUBA': 0x90C0, 'CMPA': 0xB0C0}[name] | int(args[1][1]) << 9 | (z == 'L') << 8 | field(e)] + e[2]
        if name in ('ADD', 'SUB', 'AND', 'OR', 'CMP', 'EOR'):
            base = {'ADD': 0xD000, 'SUB': 0x9000, 'AND': 0xC000, 'OR': 0x8000, 'CMP': 0xB000, 'EOR': 0xB000}[name]
            if name != 'EOR' and re.fullmatch(r'D\d', args[1]): e = E(args[0]); return [base | int(args[1][1]) << 9 | SZ[z] << 6 | field(e)] + e[2]
            e = E(args[1]); return [base | int(args[0][1]) << 9 | 0x100 | SZ[z] << 6 | field(e)] + e[2]
        if name in ('MULU', 'MULS', 'DIVU', 'DIVS'):
            e = E(args[0], 'W'); return [{'MULU': 0xC0C0, 'MULS': 0xC1C0, 'DIVU': 0x80C0, 'DIVS': 0x81C0}[name] | int(args[1][1]) << 9 | field(e)] + e[2]
        if m := re.fullmatch(r'(AS|LS|ROX|RO)([LR])', name):
            k = ['AS', 'LS', 'ROX', 'RO'].index(m[1]); left = m[2] == 'L'
            if len(args) == 1: e = E(args[0]); return [0xE0C0 | k << 9 | left << 8 | field(e)] + e[2]
            r = int(args[1][1])
            if args[0][0] == '#': n = s.num(args[0][1:]); assert 1 <= n <= 8; return [0xE000 | (n & 7) << 9 | left << 8 | SZ[z] << 6 | k << 3 | r]
            return [0xE020 | int(args[0][1]) << 9 | left << 8 | SZ[z] << 6 | k << 3 | r]
        if name[0] == 'S' and name[1:] in CC and len(args) == 1: e = E(args[0], 'B'); return [0x50C0 | CC.index(name[1:]) << 8 | field(e)] + e[2]
        if name[:2] == 'DB' and name[2:] in CC + ['RA']:
            c = 1 if name[2:] == 'RA' else CC.index(name[2:]); return [0x50C8 | c << 8 | int(args[0][1]), s.num(args[1]) - (s.at + 2) & 0xFFFF]
        if name in ('BRA', 'BSR') or name[0] == 'B' and name[1:] in CC:
            c = 0 if name == 'BRA' else 1 if name == 'BSR' else CC.index(name[1:]); d = s.num(args[0]) - (s.at + 2)
            if z == 'S': assert not s.final or -128 <= d < 128 and d, f'{args[0]} is too far for .S: {d}'; return [0x6000 | c << 8 | d & 0xFF]
            assert not s.final or -32768 <= d < 32768
            return [0x6000 | c << 8, d & 0xFFFF]
        raise ValueError(f'what is {op}?')
    def go(s):
        for s.final in (False, True):
            s.at = s.org; out = bytearray(); listing = []
            for n, raw in enumerate(s.lines, 1):
                l = raw.split(';')[0].rstrip()
                try:
                    if m := re.fullmatch(r'\s*(\w+)\s*=\s*(.+)', l): s.sym[m[1]] = s.num(m[2]); continue
                    if m := re.match(r'(\w+):', l): s.sym[m[1]] = s.at; l = l[m.end():]
                    l = l.strip()
                    if not l: continue
                    op, _, rest = l.partition(' ')
                    args = [a.strip() for a in re.split(r',(?![^()]*\))', rest)] if rest.strip() else []
                    if op == 'DS.B': b = bytes(s.num(args[0]))
                    else: b = b''.join((w & 0xFFFF).to_bytes(2, 'big') for w in s.one(op, args))
                except Exception as e: raise SystemExit(f'line {n}: {raw.strip()}\n   {type(e).__name__}: {e}')
                listing.append((s.at, b, l)); out += b; s.at += len(b)
        s.check(bytes(out), listing)
        return bytes(out), s.sym, listing
    def check(s, code, listing):
        """takes it apart with the disassembler: every instruction has to be as long and to say the same"""
        m = dis68k.M(code, s.org)
        def norm(t):
            t = t.upper().replace('BRA.S', 'BRA').replace(' ', '')
            t = re.sub(r'\.S(?=\$)', '', t)
            return re.sub(r'^(B..)\.W', r'\1', t)
        for at, b, l in listing:
            if l.startswith(('DC.', 'DS.')): continue
            t, n, kind, target = dis68k.dis(m, at)
            assert n == len(b) and kind != 'bad', f'{at:X}: {l}: {b.hex()} is {t}'
            # numbers in both, once as text with symbols replaced
            def values(x):
                x = re.sub(r'\$([0-9A-Fa-f]+)', lambda q: str(int(q[1], 16)), x)
                return x
            op, _, rest = l.partition(' ')
            sym = lambda q: str(s.sym[q[0]]) if q[0] in s.sym else q[0]
            mine = values(re.sub(r'\b[A-Za-z_]\w*\b', sym, re.sub(r'^\*', str(at), rest)))
            mine = re.sub(r'(?<![\w)])(-?\d+(?:[*+-]\d+)+)', lambda q: str(eval(q[1])), mine).replace(' ', '')
            theirs = values(t.partition(' ')[2]).replace(' ', '')
            o1, o2 = op.replace('.S', ''), t.partition(' ')[0]
            same = mine == theirs or s.close(mine, theirs)
            if o1.replace('MOVEA', 'MOVE').replace('.W', '') != o2.replace('MOVEA', 'MOVE').replace('.W', '') or not same: raise SystemExit(f'{at:X}: {l}\n  made {b.hex()}, that is {t}\n  {mine} / {theirs}')
    def close(s, a, b):
        """-2 and 65534 are the same in an immediate word; ',(A' forms with a missing 0"""
        f = lambda x: re.sub(r'#(-?\d+)', lambda q: '#' + str(int(q[1]) & 0xFFFF), re.sub(r'(?<![\w\d])\((A\d),', r'0(\1,', x))
        return f(a) == f(b)

if __name__ == '__main__':
    src, org, out = sys.argv[1], int(sys.argv[2], 16), sys.argv[3]
    d = dict(x.split('=') for x in sys.argv[4:] if '=' in x); d = {k: int(v, 0) for k, v in d.items()}
    code, sym, lst = Asm(open(src).read(), org, d).go()
    open(out, 'wb').write(code)
    open(out + '.sym', 'w').write(''.join(f'{k} {v:X}\n' for k, v in sym.items() if org <= v <= org + len(code)))
    print(f'{src}: {len(code)} bytes at {org:X}')
    if '-l' in sys.argv: 
        for a, b, l in lst: print(f'{a:06X} {b.hex():20} {l}')
