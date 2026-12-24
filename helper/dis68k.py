"""A disassembler for the 68000. dis(m, a) -> (text, length, kind, target). kind: '' | 'call' | 'jump' | 'branch' | 'end' | 'bad'"""
CC = 'T F HI LS CC CS NE EQ VC VS PL MI GE LT GT LE'.split()
class M:
    def __init__(s, data, base=0): s.d, s.b = data, base
    def has(s, a, n=1): return s.b <= a and a + n <= s.b + len(s.d)
    def u8(s, a): return s.d[a - s.b]
    def u16(s, a): return int.from_bytes(s.d[a - s.b:a - s.b + 2], 'big')
    def u32(s, a): return int.from_bytes(s.d[a - s.b:a - s.b + 4], 'big')
    def s16(s, a): v = s.u16(a); return v - 65536 if v > 32767 else v
    def str(s, a, cap=80):
        e = a
        while s.has(e) and s.u8(e) and e - a < cap: e += 1
        return s.d[a - s.b:e - s.b].decode('latin1')
class Bad(Exception): pass
def ea(m, st, mode, reg, size, names=None):
    """st = [address of the next extension word]"""
    if mode == 0: return f'D{reg}'
    if mode == 1: return f'A{reg}'
    if mode == 2: return f'(A{reg})'
    if mode == 3: return f'(A{reg})+'
    if mode == 4: return f'-(A{reg})'
    if mode == 5: d = m.s16(st[0]); st[0] += 2; return f'{d}(A{reg})'
    def index():
        w = m.u16(st[0]); st[0] += 2; d = w & 0xFF; d -= 256 if d > 127 else 0
        if w & 0x0700: raise Bad
        return d, f"{'A' if w & 0x8000 else 'D'}{w >> 12 & 7}.{'L' if w & 0x800 else 'W'}"
    if mode == 6: d, x = index(); return f'{d}(A{reg},{x})'
    if reg == 0: d = m.s16(st[0]); st[0] += 2; return f'${d & 0xFFFFFF:X}.W'
    if reg == 1: d = m.u32(st[0]); st[0] += 4; return f'${d:X}'
    if reg == 2: b = st[0]; d = m.s16(b); st[0] += 2; return f'${b + d:X}(PC)'
    if reg == 3: b = st[0]; d, x = index(); return f'${b + d:X}(PC,{x})'
    if reg == 4:
        if size == 'L': d = m.u32(st[0]); st[0] += 4; return f'#${d:X}' if d > 9 else f'#{d}'
        d = m.u16(st[0]); st[0] += 2
        if size == 'B': d &= 0xFF
        return f'#${d:X}' if d > 9 else f'#{d}'
    raise Bad
def absolute(m, a, mode, reg):
    """the address that a JSR/JMP goes to, if it's fixed"""
    if mode == 7:
        if reg == 0: return m.s16(a) & 0xFFFFFF
        if reg == 1: return m.u32(a)
        if reg == 2: return a + m.s16(a)
def regs(mask, down):
    n = [f'D{i}' for i in range(8)] + [f'A{i}' for i in range(8)]
    on = [i for i in range(16) if mask >> (15 - i if down else i) & 1]; out = []
    for i in on:
        if out and out[-1][1] == i - 1 and i != 8: out[-1][1] = i
        else: out.append([i, i])
    return '/'.join(n[a] if a == b else f'{n[a]}-{n[b]}' for a, b in out)
def dis(m, a):
    try: return _dis(m, a)
    except (Bad, IndexError): pass
    return (f'DC.W ${m.u16(a):04X}' if m.has(a, 2) else 'DC.B ?'), 2, 'bad', None
def _dis(m, a):
    w = m.u16(a); st = [a + 2]; top = w >> 12; mode, reg = w >> 3 & 7, w & 7; r9 = w >> 9 & 7; op = w >> 6 & 7
    S = ['B', 'W', 'L', None]; size = S[w >> 6 & 3]
    E = lambda sz=None: ea(m, st, mode, reg, sz or size)
    def done(t, kind='', target=None): return t, st[0] - a, kind, target
    alterable = lambda: mode < 7 or reg < 2
    if top == 0:
        if w & 0x100:
            if mode == 1:
                d = m.s16(st[0]); st[0] += 2; sz = 'L' if w & 0x40 else 'W'
                return done(f'MOVEP.{sz} D{r9},{d}(A{reg})' if w & 0x80 else f'MOVEP.{sz} {d}(A{reg}),D{r9}')
            return done(f"{['BTST', 'BCHG', 'BCLR', 'BSET'][w >> 6 & 3]} D{r9},{E('B')}")
        k = r9
        if k == 4:
            n = m.u16(st[0]); st[0] += 2
            if mode == 1: raise Bad
            return done(f"{['BTST', 'BCHG', 'BCLR', 'BSET'][w >> 6 & 3]} #{n & 31},{E('B')}")
        name = {0: 'ORI', 1: 'ANDI', 2: 'SUBI', 3: 'ADDI', 5: 'EORI', 6: 'CMPI'}.get(k)
        if not name or not size: raise Bad
        i = ea(m, st, 7, 4, size)
        if mode == 7 and reg == 4:
            if k not in (0, 1, 5) or size == 'L': raise Bad
            return done(f"{name} {i},{'CCR' if size == 'B' else 'SR'}")
        if mode == 1 or not alterable(): raise Bad
        return done(f'{name}.{size} {i},{E()}')
    if top in (1, 2, 3):
        sz = {1: 'B', 2: 'L', 3: 'W'}[top]
        if mode == 1 and sz == 'B': raise Bad
        s = E(sz); dm, dr = w >> 6 & 7, r9
        if dm == 7 and dr > 1: raise Bad
        if dm == 1:
            if sz == 'B': raise Bad
            return done(f'MOVEA.{sz} {s},A{dr}')
        return done(f'MOVE.{sz} {s},{ea(m, st, dm, dr, sz)}')
    if top == 4:
        if w == 0x4AFC: return done('ILLEGAL', 'end')
        if w >> 4 == 0x4E4: return done(f'TRAP #{w & 15}')
        if w >> 3 == 0x4E50 >> 3: d = m.s16(st[0]); st[0] += 2; return done(f'LINK A{reg},#{d}')
        if w >> 3 == 0x4E58 >> 3: return done(f'UNLK A{reg}')
        if w >> 3 == 0x4E60 >> 3: return done(f'MOVE A{reg},USP')
        if w >> 3 == 0x4E68 >> 3: return done(f'MOVE USP,A{reg}')
        if 0x4E70 <= w <= 0x4E77:
            n = ['RESET', 'NOP', 'STOP', 'RTE', None, 'RTS', 'TRAPV', 'RTR'][w & 7]
            if not n: raise Bad
            if n == 'STOP': d = m.u16(st[0]); st[0] += 2; return done(f'STOP #${d:X}')
            return done(n, 'end' if n in ('RTE', 'RTS', 'RTR') else '')
        if w & 0xFF80 == 0x4E80:
            if mode in (0, 1, 3, 4) or mode == 7 and reg > 3: raise Bad
            t = absolute(m, a + 2, mode, reg); j = w & 0x40
            return done(('JMP ' if j else 'JSR ') + E('L'), 'jump' if j else 'call', t)
        if w & 0x1C0 == 0x1C0:
            if mode in (0, 1, 3, 4) or mode == 7 and reg > 3: raise Bad
            return done(f"LEA {E('L')},A{r9}")
        if w & 0x1C0 == 0x180: return done(f"CHK {E('W')},D{r9}")
        k = w >> 8 & 15
        if k in (0, 2, 4, 6) and size:
            if mode == 1 or not alterable(): raise Bad
            return done(f"{ {0: 'NEGX', 2: 'CLR', 4: 'NEG', 6: 'NOT'}[k]}.{size} {E()}")
        if k == 0: return done(f"MOVE SR,{E('W')}")
        if k == 4: return done(f"MOVE {E('W')},CCR")
        if k == 6: return done(f"MOVE {E('W')},SR")
        if k == 8:
            if w & 0x80:
                sz = 'L' if w & 0x40 else 'W'
                if mode == 0: return done(f'EXT.{sz} D{reg}')
                if mode in (1, 3) or not alterable(): raise Bad
                mask = m.u16(st[0]); st[0] += 2; return done(f'MOVEM.{sz} {regs(mask, mode == 4)},{E(sz)}')
            if w & 0x40:
                if mode == 0: return done(f'SWAP D{reg}')
                if mode in (1, 3, 4) or mode == 7 and reg > 3: raise Bad
                return done(f"PEA {E('L')}")
            return done(f"NBCD {E('B')}")
        if k == 10:
            if size:
                if mode == 1 or not alterable(): raise Bad
                return done(f'TST.{size} {E()}')
            return done(f"TAS {E('B')}")
        if k == 12 and w & 0x80:
            sz = 'L' if w & 0x40 else 'W'
            if mode in (0, 1, 4) or mode == 7 and reg > 3: raise Bad
            mask = m.u16(st[0]); st[0] += 2; return done(f'MOVEM.{sz} {E(sz)},{regs(mask, False)}')
        raise Bad
    if top == 5:
        if not size:
            c = CC[w >> 8 & 15]
            if mode == 1:
                t = st[0] + m.s16(st[0]); st[0] += 2; return done(f"DB{'RA' if c == 'F' else c} D{reg},${t:X}", 'branch', t)
            if not alterable(): raise Bad
            return done(f"S{c} {E('B')}")
        if not alterable(): raise Bad
        return done(f"{'SUBQ' if w & 0x100 else 'ADDQ'}.{size} #{r9 or 8},{E()}")
    if top == 6:
        d = w & 0xFF; c = w >> 8 & 15
        if d == 0: t = st[0] + m.s16(st[0]); st[0] += 2
        else: t = a + 2 + (d - 256 if d > 127 else d)
        if t & 1: raise Bad
        if c == 1: return done(f'BSR ${t:X}', 'call', t)
        if c == 0: return done(f'BRA ${t:X}', 'jump', t)
        return done(f'B{CC[c]} ${t:X}', 'branch', t)
    if top == 7:
        if w & 0x100: raise Bad
        d = w & 0xFF; return done(f'MOVEQ #{d - 256 if d > 127 else d},D{r9}')
    if top in (8, 9, 11, 12, 13):
        n = {8: 'OR', 9: 'SUB', 11: 'CMP', 12: 'AND', 13: 'ADD'}[top]
        if op in (3, 7):
            if top == 8: return done(f"{'DIVU' if op == 3 else 'DIVS'} {E('W')},D{r9}")
            if top == 12: return done(f"{'MULU' if op == 3 else 'MULS'} {E('W')},D{r9}")
            sz = 'W' if op == 3 else 'L'; return done(f'{n}A.{sz} {E(sz)},A{r9}')
        if op < 3:
            if mode == 1 and size == 'B': raise Bad
            return done(f'{n}.{size} {E()},D{r9}')
        if top == 11:
            if mode == 1: return done(f'CMPM.{size} (A{reg})+,(A{r9})+')
            return done(f'EOR.{size} D{r9},{E()}')
        if mode < 2:
            x = f'D{reg},D{r9}' if mode == 0 else f'-(A{reg}),-(A{r9})'
            if top in (9, 13): return done(f'{n}X.{size} {x}')
            if op == 4: return done(f"{'SBCD' if top == 8 else 'ABCD'} {x}")
            if top == 12:
                if op == 5: return done(f'EXG D{r9},D{reg}' if mode == 0 else f'EXG A{r9},A{reg}')
                if op == 6 and mode == 1: return done(f'EXG D{r9},A{reg}')
            raise Bad
        if not alterable(): raise Bad
        return done(f'{n}.{size} D{r9},{E()}')
    if top == 14:
        names = ['AS', 'LS', 'ROX', 'RO']; lr = 'L' if w & 0x100 else 'R'
        if not size:
            if w & 0x800 or mode < 2 or not alterable(): raise Bad
            return done(f"{names[r9 & 3]}{lr}.W {E('W')}")
        c = f'D{r9}' if w & 0x20 else f'#{r9 or 8}'
        return done(f"{names[w >> 3 & 3]}{lr}.{size} {c},D{reg}")
    raise Bad
def function(m, a, limit=4000):
    """the instructions of the function at a, following its branches: {address: (text, length, kind, target)}"""
    seen, todo = {}, [a]
    while todo:
        p = todo.pop()
        while m.has(p, 2) and p not in seen and len(seen) < limit:
            t, n, kind, target = dis(m, p); seen[p] = (t, n, kind, target)
            if kind == 'bad': break
            if kind in ('jump', 'branch') and target is not None and abs(target - a) < 0x8000: todo.append(target)
            if kind in ('jump', 'end'): break
            p += n
    return seen
def show(m, a, names={}, limit=4000):
    f = function(m, a, limit); last = None; targets = {t for _, _, k, t in f.values() if k in ('jump', 'branch') and t is not None}
    for p in sorted(f):
        t, n, kind, target = f[p]
        if last is not None and p != last: print('      ...')
        note = names.get(target, '') if target is not None else ''
        print(f"{p:06X}{':' if p in targets else ' '} {m.d[p - m.b:p - m.b + n].hex():20.20} {t}{'   ; ' + note if note else ''}"); last = p + n
if __name__ == '__main__':
    import sys
    m = M(open(sys.argv[1], 'rb').read(), int(sys.argv[3], 16) if len(sys.argv) > 3 else 0); show(m, int(sys.argv[2], 16))
