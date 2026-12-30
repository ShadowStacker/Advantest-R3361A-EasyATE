"""A small C-like language for the R3361A's 68000 processor. Translates it into assembler for ../helper/asm.py.
     const N = 5;              a number that never changes
     int x, y;  long t;        16 and 32 bits with sign.   byte/int/long a[N];  lists (byte: 0 to 255). Lists are at fixed addresses
     table int t = 1, 2, 3;    a list that's part of the program.   "text" is the address of a text
     func f(a, b) { ... }      parameters are 32 bits. No recursion: every variable has its fixed place
     asm f(a, b) { ... }       assembler. {a} is the lower half of a parameter, {a.l} all of it. Everything but A4, A5, A7 may be changed; result in D0
   Everything is calculated with 32 bits; * takes the lower 16 bits of both sides, / and % take 32 by 16 bits. m[addr], mw[addr], ml[addr]: memory."""
import re, sys
TOKEN = re.compile(r'\s*(?://[^\n]*|/\*.*?\*/|(0x[0-9A-Fa-f]+|\$[0-9A-Fa-f]+|\d+)|([A-Za-z_]\w*)|"((?:[^"\\]|\\.)*)"|\'(.)\'|(<<=|>>=|<<|>>|<=|>=|==|!=|&&|\|\||\+=|-=|\*=|/=|&=|\|=|\^=|\+\+|--|[-+*/%&|^~!<>=(){}\[\],;?:]))', re.S)
PRI = {'||': 1, '&&': 2, '|': 3, '^': 4, '&': 5, '==': 6, '!=': 6, '<': 7, '<=': 7, '>': 7, '>=': 7, '<<': 8, '>>': 8, '+': 9, '-': 9, '*': 10, '/': 10, '%': 10}
CMP = {'==': 'EQ', '!=': 'NE', '<': 'LT', '<=': 'LE', '>': 'GT', '>=': 'GE'}
NOT = {'EQ': 'NE', 'NE': 'EQ', 'LT': 'GE', 'GE': 'LT', 'LE': 'GT', 'GT': 'LE'}
SWAP = {'EQ': 'EQ', 'NE': 'NE', 'LT': 'GT', 'GT': 'LT', 'LE': 'GE', 'GE': 'LE'}
MEM = {'m': 'byte', 'mw': 'int', 'ml': 'long'}
SIZE = {'byte': 1, 'int': 2, 'long': 4}
class Bad(Exception): pass

class Toy:
    def __init__(s, text, data):
        s.data = data; s.out = []; s.n = 0; s.const = {}; s.var = {}; s.arr = {}; s.tab = {}; s.func = {}; s.str = {}; s.loops = []; s.fn = None; s.calls = {}
        s.tok = []; at = 0; line = 1
        while True:
            m = TOKEN.match(text, at)
            if not m:
                if text[at:].strip(): raise SystemExit(f'line {text.count(chr(10), 0, at) + 1}: what is {text[at:at + 30].strip()!r}?')
                break
            if m[1]: s.tok.append(('n', int(m[1].replace('$', '0x'), 0), m.start(1)))
            elif m[2] is not None: s.tok.append(('i', m[2], m.start(2)))
            elif m[3] is not None: s.tok.append(('s', m[3], m.start(0)))
            elif m[4]: s.tok.append(('n', ord(m[4]), m.start(4)))
            elif m[5]: s.tok.append(('o', m[5], m.start(5)))
            at = m.end()
            if m[2] == 'asm':       # the rest is taken as it is
                h = re.compile(r'\s*(\w+)\s*\(([^)]*)\)\s*\{\n?').match(text, at)
                e = re.compile(r'^\}', re.M).search(text, h.end()); s.tok[-1] = ('asm', (h[1], [p.strip() for p in h[2].split(',') if p.strip()], text[h.end():e.start()]), at); at = e.end()
        s.text = text; s.p = 0
    # ---- reading
    def err(s, t): p = s.tok[min(s.p, len(s.tok) - 1)][2]; raise SystemExit(f'line {s.text.count(chr(10), 0, p) + 1}: {t}\n   {s.text.split(chr(10))[s.text.count(chr(10), 0, p)].strip()}')
    def peek(s, *v): return s.p < len(s.tok) and s.tok[s.p][0] in 'oi' and s.tok[s.p][1] in v
    def take(s, *v):
        if s.peek(*v): s.p += 1; return s.tok[s.p - 1][1]
    def need(s, v):
        if not s.take(v): s.err(f'{v} expected')
    def name(s):
        k, v, _ = s.tok[s.p]
        if k != 'i': s.err('a name expected')
        s.p += 1; return v
    def number(s):
        e = s.expr(1)
        if e[0] != 'n': s.err('a fixed number expected')
        return e[1]
    # ---- expressions: tuples
    def expr(s, low=0):
        if low == 0:
            c = s.expr(1)
            if s.take('?'): a = s.expr(0); s.need(':'); return ('?', c, a, s.expr(0))
            return c
        a = s.unary()
        while s.p < len(s.tok) and s.tok[s.p][0] == 'o' and PRI.get(s.tok[s.p][1], 0) >= low:
            op = s.tok[s.p][1]; s.p += 1; b = s.expr(PRI[op] + 1); a = s.fold(op, a, b)
        return a
    def fold(s, op, a, b):
        if a[0] == b[0] == 'n':
            x, y = a[1], b[1]
            if op == '/': return ('n', int(x / y))
            if op == '%': return ('n', x - y * int(x / y))
            if op in ('&&', '||'): return ('n', int(bool(x and y) if op == '&&' else bool(x or y)))
            return ('n', int(eval(f'{x}{op}{y}')) if x >= 0 and y >= 0 else int(eval(f'({x}){op}({y})')))
        if op in '+-' and b[0] == 'n' and a[0] == 'b' and a[1] in '+-' and a[3][0] == 'n':
            v = (a[3][1] if a[1] == '+' else -a[3][1]) + (b[1] if op == '+' else -b[1]); return ('b', '+', a[2], ('n', v))
        if op in ('+', '*', '&', '|', '^', '==', '!=') and a[0] == 'n': a, b = b, a
        if op == '*' and b[0] == 'n' and b[1] > 0 and b[1] & b[1] - 1 == 0: return ('b', '<<', a, ('n', b[1].bit_length() - 1))
        return ('b', op, a, b)
    def unary(s):
        if s.take('-'):
            e = s.unary(); return ('n', -e[1]) if e[0] == 'n' else ('u', '-', e)
        if s.take('~'): return ('u', '~', s.unary())
        if s.take('!'): return ('u', '!', s.unary())
        if s.take('('): e = s.expr(); s.need(')'); return e
        k, v, _ = s.tok[s.p]; s.p += 1
        if k == 'n': return ('n', v)
        if k == 's':
            v = v.replace('\\n', '\n'); s.str.setdefault(v, f'str{len(s.str)}'); return ('a', s.str[v])
        if k != 'i': s.p -= 1; s.err('something to calculate with expected')
        if s.peek('('): return s.call(v)
        if s.take('['):
            i = s.expr(); s.need(']')
            if v in MEM: return ('[', MEM[v], None, i)
            if v in s.arr: return ('[', s.arr[v][0], 'arr_' + v, i)
            if v in s.tab: return ('[', s.tab[v][0], 'tab_' + v, i)
            s.err(f'{v} is no list')
        if v in s.const: return ('n', s.const[v])
        if v in s.arr: return ('a', 'arr_' + v)
        if v in s.tab: return ('a', 'tab_' + v)
        return s.varname(v)
    def varname(s, v):
        for n in (f'{s.fn}_{v}', v):
            if n in s.var: return ('v', n)
        s.p -= 1; s.err(f'{v} is unknown')
    def call(s, f):
        s.need('('); a = []
        while not s.take(')'):
            a.append(s.expr())
            if not s.take(','): s.need(')'); break
        s.calls.setdefault(s.fn, set()).add(f); return ('c', f, a, s.p)
    # ---- code
    def o(s, t): s.out.append('        ' + t)
    def label(s): s.n += 1; return f'l{s.n}'
    def at(s, l): s.out.append(f'{l}:')
    def vtype(s, n): return s.var[n]
    def simple(s, e): return e[0] in 'nav'
    def load(s, e, r='D0'):
        """a simple one into a register"""
        if e[0] == 'n': s.o(f'MOVEQ #{e[1]},{r}' if -128 <= e[1] < 128 else f'MOVE.L #{e[1] & 0xFFFFFFFF},{r}')
        elif e[0] == 'a': s.o(f'MOVE.L #{e[1]},{r}')
        else:
            if s.vtype(e[1]) == 'long': s.o(f'MOVE.L v_{e[1]}(A4),{r}')
            else: s.o(f'MOVE.W v_{e[1]}(A4),{r}'); s.o(f'EXT.L {r}')
    def place(s, e):
        """the address of a list's element: into A0, or a fixed one. Returns how to write it"""
        _, t, base, i = e
        if i[0] == 'n' and base: return f'{base}+{i[1] * SIZE[t]}'
        off = 0
        if i[0] == 'b' and i[1] == '+' and i[3][0] == 'n' and abs(i[3][1]) < 4000: off = i[3][1] * (SIZE[t] if base else 1); i = i[2]
        s.gen(i)
        if base:
            if t != 'byte': s.o(f'LSL.L #{1 if t == "int" else 2},D0')
            s.o(f'LEA {base},A0'); s.o('ADDA.L D0,A0')
        else: s.o('MOVEA.L D0,A0')
        return f'{off}(A0)' if off else '(A0)'
    def fetch(s, t, a):
        if t == 'byte': s.o('MOVEQ #0,D0'); s.o(f'MOVE.B {a},D0')
        elif t == 'int': s.o(f'MOVE.W {a},D0'); s.o('EXT.L D0')
        else: s.o(f'MOVE.L {a},D0')
    def gen(s, e):
        """the value into D0"""
        k = e[0]
        if s.simple(e): return s.load(e)
        if k == '[':
            a = s.place(e)
            if e[1] == 'byte' and '(A0)' not in a: s.o('MOVEQ #0,D0'); s.o(f'MOVE.B {a},D0'); return
            return s.fetch(e[1], a)
        if k == 'u':
            if e[1] == '!': return s.truth(e)
            s.gen(e[2]); s.o('NEG.L D0' if e[1] == '-' else 'NOT.L D0'); return
        if k == '?':
            x, y = s.label(), s.label(); s.cond(e[1], False, x); s.gen(e[2]); s.o(f'BRA {y}'); s.at(x); s.gen(e[3]); s.at(y); return
        if k == 'c': return s.gencall(e)
        _, op, a, b = e
        if op in CMP or op in ('&&', '||'): return s.truth(e)
        if op in ('<<', '>>') and b[0] == 'n':
            s.gen(a); n = b[1]
            if n >= 16 and op == '<<': s.o('SWAP D0'); s.o('CLR.W D0'); n -= 16
            elif n >= 16: s.o('SWAP D0'); s.o('EXT.L D0'); n -= 16
            while n > 0: s.o(f'{"LSL" if op == "<<" else "ASR"}.L #{min(n, 8)},D0'); n -= 8
            return
        if op in '+-' and b[0] == 'n' and 0 < abs(b[1]) <= 8: s.gen(a); s.o(f'{"ADDQ" if (op == "+") == (b[1] > 0) else "SUBQ"}.L #{abs(b[1])},D0'); return
        if s.simple(b):
            s.gen(a)
            if op in ('+', '-', '&', '|') and b[0] == 'v' and s.vtype(b[1]) == 'long': s.o({'+': 'ADD', '-': 'SUB', '&': 'AND', '|': 'OR'}[op] + f'.L v_{b[1]}(A4),D0'); return
            if op == '*' and b[0] == 'v' and s.vtype(b[1]) == 'int': s.o(f'MULS v_{b[1]}(A4),D0'); return
            if op == '*' and b[0] == 'n': s.o(f'MULS #{b[1] & 0xFFFF},D0'); return
            s.load(b, 'D1')
        else: s.gen(a); s.o('MOVE.L D0,-(A7)'); s.gen(b); s.o('MOVE.L D0,D1'); s.o('MOVE.L (A7)+,D0')
        if op in '/%': s.o('BSR f_divide' if op == '/' else 'BSR f_divide\n        MOVE.L D1,D0'); return
        s.o({'+': 'ADD.L D1,D0', '-': 'SUB.L D1,D0', '*': 'MULS D1,D0', '&': 'AND.L D1,D0', '|': 'OR.L D1,D0', '^': 'EOR.L D1,D0', '<<': 'LSL.L D1,D0', '>>': 'ASR.L D1,D0'}[op])
    def truth(s, e): x = s.label(); y = s.label(); s.cond(e, False, x); s.o('MOVEQ #1,D0'); s.o(f'BRA {y}'); s.at(x); s.o('MOVEQ #0,D0'); s.at(y)
    def cond(s, e, want, to):
        """goes to `to` if e is true (want) or false (not want)"""
        if e[0] == 'n':
            if bool(e[1]) == want: s.o(f'BRA {to}')
            return
        if e[0] == 'u' and e[1] == '!': return s.cond(e[2], not want, to)
        if e[0] == 'b' and e[1] in ('&&', '||'):
            both = e[1] == '&&'
            if both != want: s.cond(e[2], want, to); s.cond(e[3], want, to)
            else: x = s.label(); s.cond(e[2], not want, x); s.cond(e[3], want, to); s.at(x)
            return
        if e[0] == 'b' and e[1] in CMP:
            c, a, b = CMP[e[1]], e[2], e[3]
            word = lambda v: v[0] == 'v' and s.vtype(v[1]) == 'int'
            if a[0] == 'n' and b[0] != 'n': a, b, c = b, a, SWAP[c]
            if word(a) and b[0] == 'n' and -32768 <= b[1] < 32768: s.o(f'TST.W v_{a[1]}(A4)' if b[1] == 0 else f'CMPI.W #{b[1] & 0xFFFF},v_{a[1]}(A4)')
            elif word(a) and word(b): s.o(f'MOVE.W v_{a[1]}(A4),D0'); s.o(f'CMP.W v_{b[1]}(A4),D0')
            elif b[0] == 'n': s.gen(a); s.o('TST.L D0' if b[1] == 0 else f'CMPI.L #{b[1] & 0xFFFFFFFF},D0')
            elif s.simple(b): s.gen(a); s.load(b, 'D1'); s.o('CMP.L D1,D0')
            else: s.gen(a); s.o('MOVE.L D0,-(A7)'); s.gen(b); s.o('MOVE.L D0,D1'); s.o('MOVE.L (A7)+,D0'); s.o('CMP.L D1,D0')
            s.o(f'B{c if want else NOT[c]} {to}'); return
        if e[0] == 'v': s.o(f'TST.{"L" if s.vtype(e[1]) == "long" else "W"} v_{e[1]}(A4)')
        else: s.gen(e); s.o('TST.L D0')
        s.o(f'B{"NE" if want else "EQ"} {to}')
    def gencall(s, e):
        _, f, a, p = e
        if f not in s.func: s.p = p; s.err(f'{f} is unknown (a function has to come before its use)')
        ps = s.func[f]
        if len(ps) != len(a): s.p = p; s.err(f'{f} needs {len(ps)} things')
        easy = [s.simple(x) for x in a]; late = [i for i in range(len(a)) if not easy[i]]
        for i in late:
            s.gen(a[i])
            if i != late[-1]: s.o('MOVE.L D0,-(A7)')
            else: s.o(f'MOVE.L D0,v_{f}_{ps[i]}(A4)')
        for i in reversed(late[:-1]): s.o(f'MOVE.L (A7)+,v_{f}_{ps[i]}(A4)')
        for i, x in enumerate(a):
            if not easy[i]: continue
            if x[0] == 'n': s.o(f'CLR.L v_{f}_{ps[i]}(A4)' if x[1] == 0 else f'MOVEQ #{x[1]},D0\n        MOVE.L D0,v_{f}_{ps[i]}(A4)' if -128 <= x[1] < 128 else f'MOVE.L #{x[1] & 0xFFFFFFFF},v_{f}_{ps[i]}(A4)')
            elif x[0] == 'a': s.o(f'MOVE.L #{x[1]},v_{f}_{ps[i]}(A4)')
            else: s.load(x); s.o(f'MOVE.L D0,v_{f}_{ps[i]}(A4)')
        s.o(f'BSR f_{f}')
    def store(s, t, a, r='D0'): s.o(f'MOVE.{ {"byte": "B", "int": "W", "long": "L"}[t]} {r},{a}')
    def assign(s, end):
        """a = b, a += b, a++, or a call"""
        e = s.unary()
        if s.take(end): s.gen(e) if e[0] == 'c' else s.err('this does nothing'); return
        op = s.name() if s.tok[s.p][0] == 'i' else s.tok[s.p][1]; s.p += 1
        if op in ('++', '--'): b = ('n', 1); op = op[0]
        elif op == '=': b = s.expr(); op = None
        elif op.endswith('=') and len(op) > 1: b = s.expr(); op = op[:-1]
        else: s.p -= 1; s.err('= expected')
        s.need(end)
        if e[0] == 'v':
            t = s.vtype(e[1]); a = f'v_{e[1]}(A4)'; z = 'L' if t == 'long' else 'W'
            if op in ('+', '-') :
                if b[0] == 'n': s.o(f'{"ADDI" if op == "+" else "SUBI"}.{z} #{b[1] & (0xFFFF if z == "W" else 0xFFFFFFFF)},{a}' if not 0 < b[1] <= 8 else f'{"ADDQ" if op == "+" else "SUBQ"}.{z} #{b[1]},{a}')
                else: s.gen(b); s.o(f'{"ADD" if op == "+" else "SUB"}.{z} D0,{a}')
                return
            if op: b = s.fold(op, e, b)
            if b == ('n', 0): s.o(f'CLR.{z} {a}'); return
            if b[0] == 'n': s.o(f'MOVE.{z} #{b[1] & (0xFFFF if z == "W" else 0xFFFFFFFF)},{a}'); return
            s.gen(b); s.store(t, a); return
        if e[0] != '[': s.err('nothing can be put there')
        if op: b = s.fold(op, e, b)     # (the index is worked out twice: it must not have side effects)
        if s.simple(b): w = s.place(e); s.load(b, 'D1'); s.store(e[1], w, 'D1'); return
        if e[3][0] == 'n' and e[2]: s.gen(b); s.store(e[1], s.place(e)); return
        s.gen(b); s.o('MOVE.L D0,-(A7)'); w = s.place(e); s.o('MOVE.L (A7)+,D1'); s.store(e[1], w, 'D1')
    def declare(s, t):
        while True:
            n = s.name(); full = f'{s.fn}_{n}' if s.fn else n
            if s.take('['):
                if s.fn: s.err('lists belong outside of functions')
                s.arr[n] = (t, s.number()); s.need(']')
            else:
                if t == 'byte': s.err('only lists can be bytes')
                if s.var.get(full, t) != t: s.err(f'{n} is there already with another size')
                s.var[full] = t
                if s.fn and s.peek('='): s.p -= 1; s.assign_only()
            if not s.take(','): s.need(';'); return
    def assign_only(s):
        n = ('v', f'{s.fn}_{s.name()}'); s.need('='); b = s.expr(); t = s.vtype(n[1]); s.gen(b); s.store(t, f'v_{n[1]}(A4)')
    def block(s):
        if s.take('{'):
            while not s.take('}'): s.state()
        else: s.state()
    def state(s):
        if s.peek('{'): return s.block()
        if s.take(';'): return
        if t := s.take('int', 'long'): return s.declare(t)
        if s.take('if'):
            s.need('('); c = s.expr(); s.need(')'); x = s.label(); s.cond(c, False, x); s.block()
            if s.take('else'): y = s.label(); s.o(f'BRA {y}'); s.at(x); s.block(); s.at(y)
            else: s.at(x)
            return
        if s.take('while'):
            s.need('('); c = s.expr(); s.need(')'); x, y = s.label(), s.label(); s.at(x); s.cond(c, False, y); s.loops.append((x, y)); s.block(); s.loops.pop(); s.o(f'BRA {x}'); s.at(y); return
        if s.take('for'):
            s.need('(')
            if not s.take(';'): s.assign(';')
            x, y, z = s.label(), s.label(), s.label(); s.at(x)
            if not s.take(';'): s.cond(s.expr(), False, y); s.need(';')
            keep, s.out = s.out, []
            if not s.take(')'): s.assign(')')
            step, s.out = s.out, keep; s.loops.append((z, y)); s.block(); s.loops.pop(); s.at(z); s.out += step; s.o(f'BRA {x}'); s.at(y); return
        if s.take('break'): s.o(f'BRA {s.loops[-1][1]}'); return s.need(';')
        if s.take('continue'): s.o(f'BRA {s.loops[-1][0]}'); return s.need(';')
        if s.take('return'):
            if not s.take(';'): s.gen(s.expr()); s.need(';')
            s.o('RTS'); return
        s.assign(';')
    def go(s):
        s.head = []; names = []
        while s.p < len(s.tok):
            k, v, _ = s.tok[s.p]
            if k == 'asm':
                s.p += 1; f, ps, body = v; s.func[f] = ps
                for p in ps: s.var[f'{f}_{p}'] = 'long'
                body = re.sub(r'\{(\w+)\.l\}', lambda m: f'v_{f}_{m[1]}(A4)', body); body = re.sub(r'\{(\w+)\}', lambda m: f'v_{f}_{m[1]}+2(A4)', body)
                body = re.sub(r'\[(\w+)\]', lambda m: f'v_{m[1]}(A4)' if m[1] in s.var else f'arr_{m[1]}', body); s.at(f'f_{f}'); s.out.append(body.rstrip()); continue
            if s.take('const'): n = s.name(); s.need('='); s.const[n] = s.number(); s.need(';'); continue
            if t := s.take('int', 'long', 'byte'): s.declare(t); continue
            if s.take('table'):
                t = s.take('int', 'long', 'byte'); n = s.name(); s.need('='); v = [s.number()]
                while s.take(','): v.append(s.number())
                s.need(';'); s.tab[n] = (t, v); continue
            if s.take('func'):
                f = s.name(); s.need('('); ps = []
                while not s.take(')'):
                    ps.append(s.name()); s.take(',')
                s.func[f] = ps; s.fn = f; names.append(f)
                for p in ps: s.var[f'{f}_{p}'] = 'long'
                s.at(f'f_{f}'); s.need('{'); s.p -= 1; s.block(); s.o('RTS'); s.fn = None; continue
            s.err('const, int, long, byte, table, func or asm expected')
        def deep(f, seen):
            if f in seen: raise SystemExit(f'{f} calls itself: {seen}')
            for g in s.calls.get(f, ()): deep(g, seen + (f,))
        for f in names: deep(f, ())
        # where everything is: single variables first, the lists behind them
        at = 0; eq = []
        for n, t in s.var.items(): eq.append(f'v_{n} = {at}'); at += SIZE[t]
        if at > 32000: raise SystemExit('too many variables')
        eq.append(f'vars = ${s.data:X}'); at += s.data; at += -at % 4; s.lists = at
        for n, (t, k) in s.arr.items(): eq.append(f'arr_{n} = ${at:X}'); at += SIZE[t] * k; at += -at % 4
        s.end = at
        tail = []
        def words(b): b += b'\0' * (-len(b) % 2); tail.extend('        DC.W ' + ','.join(f'${b[i] << 8 | b[i + 1]:04X}' for i in range(k, min(k + 32, len(b)), 2)) for k in range(0, len(b), 32))
        for n, (t, v) in s.tab.items(): tail.append(f'tab_{n}:'); words(b''.join((x & (1 << 8 * SIZE[t]) - 1).to_bytes(SIZE[t], 'big') for x in v))
        for v, l in s.str.items(): tail.append(f'{l}:'); words(v.encode('latin1') + b'\0')
        return '\n'.join(eq + s.out + tail) + '\n'
