//! What the analyzer's own screen shows, as a picture. It sends that the way it would go to a printer of its time, as dots (PCL,
//! for an HP 2225), or to a pen plotter, as lines (HP-GL). The names of the softkeys at the right edge aren't in it.
use crate::prologix::Res;
use crate::r3361::plain;
use std::fmt::Write;

/// Dots on the screen, without the softkeys. A dot is about one and a half times as high as wide.
const WIDTH: usize = 880;
const LINES: usize = 480;
const HEIGHT: f64 = 720.0;
/// So much is added at the right, and half of it above and below, where the screen has less room around everything.
const EDGE: f64 = 20.0;
/// The plotter's paper goes on behind the right edge, where the softkeys would be.
const PAPER: f64 = 1024.0;
/// From one letter to the next.
const LETTER: f64 = 16.0;
/// On the screen, letters are this much higher than the plotter would write them.
const RAISED: f64 = 7.0;
/// The printer leaves this many bytes of every row empty, for a margin.
const MARGIN: usize = 10;
const ESC: u8 = 0x1b;
/// Only a trace has more points than this.
const MARKS: usize = 100;

/// How it can look: the background, letters and frames, the grid, and the traces.
const AS_ON_SCREEN: [&str; 4] = ["#16161c", "#ffae1f", "#7d4c1f", "#ffd23a"];
const BLACK_ON_WHITE: [&str; 4] = ["#ffffff", "#000000", "#b0b0b0", "#000000"];

type Point = (f64, f64);

/// The picture, or the part of it that has come so far.
#[derive(Default)]
pub struct Picture {
    /// Dots next to each other: where they begin, and how many there are.
    dots: Vec<(usize, usize, usize)>,
    /// What the pen has drawn without lifting it.
    strokes: Vec<Vec<Point>>,
    /// The same for the few letters that the plotter doesn't have.
    signs: Vec<Vec<Point>>,
    /// Where a word begins, and the word.
    words: Vec<(Point, String)>,
    /// That was all of it.
    whole: bool,
}

/// How many bytes to expect. With two traces, a drawing has more.
pub fn size(lines: bool) -> f64 {
    if lines { 16_400.0 } else { 66_906.0 }
}

impl Picture {
    /// `lines`: it's for a plotter, and not for a printer.
    pub fn read(lines: bool, sent: &[u8]) -> Self {
        if lines { Self::plotted(sent) } else { Self::printed(sent) }
    }

    /// Every row of dots comes as `ESC * b 70 W` and 70 bytes. In the normal size, the screen lies on its side: a row is one of its
    /// columns, from the bottom to the top. In half size, which can be chosen in the analyzer's PRINTER menu, a row is a line.
    fn printed(sent: &[u8]) -> Self {
        let (mut rows, mut whole, mut rest) = (vec![], false, sent);
        while let Some(at) = rest.iter().position(|b| *b == ESC) {
            rest = &rest[at + 1..];
            whole |= rest.starts_with(b"*rB") && !rows.is_empty();
            let Some(code) = rest.strip_prefix(b"*b") else { continue };
            let digits = code.iter().take_while(|b| b.is_ascii_digit()).count();
            let n: usize = String::from_utf8_lossy(&code[..digits]).parse().unwrap_or(0);
            if code.get(digits) != Some(&b'W') {
                continue;
            }
            let Some(row) = code.get(digits + 1..digits + 1 + n) else { break };
            rows.push(row.get(MARGIN..).unwrap_or_default());
            rest = &code[digits + 1 + n..];
        }
        let on_its_side = rows.first().is_some_and(|r| r.len() * 8 == LINES);
        let dot = |x: usize, y: usize| {
            let (row, i) = if on_its_side { (x, LINES - 1 - y) } else { (y, x) };
            rows.get(row).and_then(|r| r.get(i / 8)).is_some_and(|b| b & (0x80 >> (i % 8)) != 0)
        };
        let mut dots = vec![];
        for y in 0..LINES {
            let mut x = 0;
            while x < WIDTH {
                let n = (x..WIDTH).take_while(|x| dot(*x, y)).count();
                if n > 0 {
                    dots.push((x, y, n));
                }
                x += n + 1;
            }
        }
        Self { dots, whole, ..Self::default() }
    }

    fn plotted(sent: &[u8]) -> Self {
        let mut p = Plotter::default();
        let mut rest = sent;
        while let Some(at) = rest.iter().position(u8::is_ascii_uppercase) {
            let Some((code, more)) = rest[at..].split_at_checked(2) else { break };
            // a text ends with this letter, and everything else with a semicolon
            let end = if code == b"LB" { 3 } else { b';' };
            let Some(n) = more.iter().position(|b| *b == end) else { break };
            p.follow(code, &more[..n]);
            rest = &more[n + 1..];
        }
        p.picture
    }

    /// Whether that's all of it. If not, what went wrong.
    pub fn check(&self) -> Res<()> {
        if self.whole {
            Ok(())
        } else if self.dots.is_empty() && self.strokes.is_empty() && self.words.is_empty() {
            Err("the analyzer didn't send its screen. Maybe its firmware doesn't know the command for that, which isn't in the manual".into())
        } else {
            Err("the analyzer stopped before the picture was complete. Try again".into())
        }
    }

    pub fn svg(&self, black_on_white: bool) -> String {
        let [back, ink, grid, trace] = if black_on_white { BLACK_ON_WHITE } else { AS_ON_SCREEN };
        let (w, h, top) = (WIDTH as f64 + EDGE, HEIGHT + EDGE, -EDGE / 2.0);
        let mut out = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 {top} {w} {h}\"><path fill=\"{back}\" d=\"M0 {top}h{w}v{h}H0z\"/>");
        if !self.dots.is_empty() {
            let rows: String = self.dots.iter().map(|(x, y, n)| format!("M{x} {y}.5h{n}")).collect();
            let _ = write!(out, "<path stroke=\"{ink}\" transform=\"scale(1 {})\" d=\"{rows}\"/>", HEIGHT / LINES as f64);
        }
        // the grid's lines go straight across, and come before the first trace
        let first = self.strokes.iter().position(|s| s.len() > MARKS).unwrap_or(self.strokes.len());
        let of_grid = |i: usize, s: &[Point]| i < first && s.len() == 2 && (s[0].0 == s[1].0 || s[0].1 == s[1].1);
        let mut parts = [(grid, 1.0, String::new()), (trace, 1.3, String::new()), (ink, 1.0, String::new())];
        for (i, s) in self.strokes.iter().enumerate() {
            parts[if of_grid(i, s) { 0 } else if s.len() > MARKS { 1 } else { 2 }].2 += &path(s);
        }
        parts[2].2.extend(self.signs.iter().map(|s| path(s)));
        for (color, width, d) in parts.iter().filter(|p| !p.2.is_empty()) {
            let _ = write!(out, "<path fill=\"none\" stroke=\"{color}\" stroke-width=\"{width}\" stroke-linecap=\"round\" stroke-linejoin=\"round\" d=\"{d}\"/>");
        }
        if !self.words.is_empty() {
            let _ = write!(out, "<g fill=\"{ink}\" font-family=\"DejaVu Sans Mono,Menlo,Consolas,monospace\" font-size=\"24\">");
            for ((x, y), word) in &self.words {
                let long = LETTER * word.chars().count() as f64 - 1.5;
                let word = word.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
                let _ = write!(out, "<text x=\"{}\" y=\"{}\" textLength=\"{long}\">{word}</text>", plain(*x, 1), plain(*y, 1));
            }
            out += "</g>";
        }
        out + "</svg>"
    }
}

fn path(points: &[Point]) -> String {
    points.iter().enumerate().map(|(i, (x, y))| format!("{}{} {}", if i == 0 { 'M' } else { 'L' }, plain(*x, 1), plain(*y, 1))).collect()
}

/// A pen plotter that knows what the analyzer uses of HP-GL.
struct Plotter {
    picture: Picture,
    /// Where the pen is on the picture, and whether it touches the paper.
    at: Point,
    down: bool,
    /// The last stroke isn't at its end yet.
    draws: bool,
    /// Numbers are steps, and not places.
    steps: bool,
    /// The drawing's edges on the paper: left, right, bottom, top.
    frame: [f64; 4],
    /// The numbers that stand for these edges, if not the paper's own.
    scale: Option<[f64; 4]>,
}

impl Default for Plotter {
    fn default() -> Self {
        Self { picture: Picture::default(), at: (0.0, 0.0), down: false, draws: false, steps: false, frame: [0.0, 1.0, 0.0, 1.0], scale: None }
    }
}

impl Plotter {
    fn follow(&mut self, code: &[u8], text: &[u8]) {
        let numbers: Vec<f64> = String::from_utf8_lossy(text).split(',').filter_map(|n| n.trim().parse().ok()).collect();
        let edges = |[a, b, c, d]: [f64; 4]| (a != b && c != d).then_some([a, b, c, d]);
        match code {
            b"PU" | b"PD" | b"PA" | b"PR" => {
                (self.down, self.steps) = match code[1] {
                    b'U' => (false, self.steps),
                    b'D' => (true, self.steps),
                    c => (self.down, c == b'R'),
                };
                if code == b"PD" && numbers.is_empty() {
                    self.go(self.at); // a point
                }
                for [x, y] in numbers.as_chunks().0 {
                    self.go(self.place(*x, *y));
                }
            }
            b"IP" => self.frame = <[f64; 4]>::try_from(numbers).ok().and_then(|[x1, y1, x2, y2]| edges([x1, x2, y1, y2])).unwrap_or(self.frame),
            b"SC" => self.scale = <[f64; 4]>::try_from(numbers).ok().and_then(edges),
            b"CP" => self.at.0 += LETTER * numbers.first().unwrap_or(&0.0),
            b"LB" => self.write(&text.iter().map(|b| if b.is_ascii_control() { ' ' } else { *b as char }).collect::<String>()),
            b"UC" => self.sign(&numbers),
            // the pen goes back into its stall
            b"SP" => self.picture.whole = numbers == [0.0],
            _ => {}
        }
    }

    fn place(&self, x: f64, y: f64) -> Point {
        let [left, right, bottom, top] = self.scale.unwrap_or(self.frame);
        let (w, h) = (PAPER / (right - left), HEIGHT / (top - bottom));
        if self.steps { (self.at.0 + x * w, self.at.1 - y * h) } else { ((x - left) * w, HEIGHT - (y - bottom) * h) }
    }

    fn go(&mut self, to: Point) {
        if self.down {
            if !self.draws {
                self.picture.strokes.push(vec![self.at]);
            }
            self.picture.strokes.last_mut().expect("just made").push(to);
        }
        (self.draws, self.at) = (self.down, to);
    }

    /// It sends every letter by itself.
    fn write(&mut self, text: &str) {
        let long = |t: &str| LETTER * t.chars().count() as f64;
        let at = (self.at.0, self.at.1 - RAISED);
        match self.picture.words.last_mut() {
            Some(((x, y), word)) if *y == at.1 && (*x + long(word) - at.0).abs() < 0.1 => *word += text,
            _ => self.picture.words.push((at, text.into())),
        }
        self.at.0 += long(text);
    }

    /// A letter that's drawn: steps on a field of 6 x 16, and 99 and −99 for the pen down and up.
    fn sign(&mut self, numbers: &[f64]) {
        let (mut x, mut y, mut down, mut numbers) = (self.at.0, self.at.1 - RAISED, false, numbers.iter());
        while let Some(n) = numbers.next() {
            if n.abs() >= 99.0 {
                down = *n > 0.0;
                if down {
                    self.picture.signs.push(vec![(x, y)]);
                }
                continue;
            }
            (x, y) = (x + n * LETTER / 6.0, y - numbers.next().unwrap_or(&0.0) * 2.2);
            if down {
                self.picture.signs.last_mut().expect("just made").push((x, y));
            }
        }
        self.at.0 += LETTER;
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// What a printer would get for these dots of a screen. In half size, it has the screen's lines, and else its columns.
    pub fn print(half: bool, dot: impl Fn(usize, usize) -> bool) -> Vec<u8> {
        let mut out = b"\x1b*rA\x1b*r640S\x1b(s1B".to_vec();
        let (rows, long) = if half { (492, 864) } else { (WIDTH, LINES) };
        for r in 0..rows {
            let on = |i: usize| if half { dot(i, r) } else { dot(r, LINES - 1 - i) };
            out.extend(format!("\x1b*b{}W", MARGIN + long / 8).bytes());
            out.extend([0; MARGIN]);
            out.extend((0..long / 8).map(|b| (0..8).fold(0u8, |byte, i| byte << 1 | u8::from(on(8 * b + i)))));
        }
        out.extend(b"\x0c\x1b(s0B\x1b*rB");
        out
    }

    #[test]
    fn dots_are_where_they_were() {
        // 0x1b is in it as well: it's no command there
        let screen = |x: usize, y: usize| y == 100 && (20..30).contains(&x) || x == 500 && y > 470 || (x, y) == (0, 0) || x == 600 && [380, 379, 377, 376].contains(&y);
        for half in [false, true] {
            let sent = print(half, screen);
            let p = Picture::read(false, &sent);
            let mut want: Vec<_> = (471..480).map(|y| (500, y, 1)).chain([(0, 0, 1), (20, 100, 10), (600, 376, 1), (600, 377, 1), (600, 379, 1), (600, 380, 1)]).collect();
            want.sort_by_key(|d| (d.1, d.0));
            assert_eq!(p.dots, want, "half: {half}");
            assert!(p.check().is_ok());
            let svg = p.svg(false);
            assert!(svg.contains("scale(1 1.5)\" d=\"M0 0.5h1M20 100.5h10M600 376.5h1") && svg.contains(AS_ON_SCREEN[1]) && !svg.contains("<text"), "{svg}");
        }
        // while it comes, there's what has come
        let sent = print(false, |x, _| x % 2 == 0);
        let p = Picture::read(false, &sent[..sent.len() / 2]);
        assert_eq!(p.dots.iter().map(|d| d.0).max(), Some(438));
        assert!(p.check().unwrap_err().contains("complete"));
        for other in [&b""[..], b"0000001.3E+9\n", b"\x1b", b"\x1b*b", b"\x1b*b70", b"\x1b*b99999999999999999999W1", b"\x1b*rB"] {
            assert!(Picture::read(false, other).check().unwrap_err().contains("didn't send"), "{other:?}");
        }
    }

    const FRAME: &str = "IN;IP;IW;\r\nIP     0,     0,     0,     0;\r\nSC     0,     0,     0,     0;\r\nIP  1200,   400,  9920,  6519;\r\nSC     0,  1024,     0,   480;\r\nLT;SP    1;\r\n\
        PU  160,   30;\r\nPD  160,  430;\r\nPD  860,  430;\r\nPD  860,   30;\r\nPD  160,   30;\r\nPU;\r\nPU     160.000000000,      80.000000000;\r\nPD     860.000000000,      80.000000000;\r\nPU;\r\n";
    const END: &str = "PU;\r\nIN;SP0;PU0,0;\r\n0\n";

    #[test]
    fn lines_and_words() {
        let trace: String = (0..701).map(|i| format!("P{} {:4}, {:4};\r\n", if i == 0 { 'U' } else { 'D' }, 160 + i, 100 + i % 3)).collect();
        // a display line, and a marker in the plotter's own units
        let more = "PU;\r\nPU     860.000000000,     200.200000000;PD     160.000000000,     200.200000000;PU;LT;PA;PU  510,  230;SC;PR;PD     -85.156250000,       0.000000000;PR    0,    0;PU;\
            SC     0,  1024,     0,   480;PA;PU;";
        let text = "SS;SR       1.041666667,       3.104166667;DI 1,0;PA;PU   32,  444;CS0;LBR\x03\r\nCS0;LB<\x03CP    2,    0;CS0;LB1;\x03UC2,1,99,-1,-1,-99;CS0;LBs\x03";
        let p = Picture::read(true, [FRAME, &trace, more, text, END].concat().as_bytes());
        assert!(p.check().is_ok());
        assert_eq!(p.strokes.iter().map(Vec::len).collect::<Vec<_>>(), [5, 2, 701, 2, 3]);
        assert_eq!(p.strokes[0][..2], [(160.0, 675.0), (160.0, 75.0)]);
        let ends: Vec<_> = p.strokes[4].iter().map(|(x, y)| (x.round(), y.round())).collect();
        assert_eq!(ends, [(510.0, 375.0), (500.0, 375.0), (500.0, 375.0)]);
        assert_eq!(p.words, [((32.0, 47.0), "R<".into()), ((96.0, 47.0), "1;".into()), ((144.0, 47.0), "s".into())]);
        assert_eq!(p.signs.len(), 1);
        let svg = p.svg(true);
        assert_eq!(svg.matches("stroke=\"#b0b0b0\" stroke-width=\"1\" stroke-linecap=\"round\" stroke-linejoin=\"round\" d=\"M160 600L860 600\"").count(), 1, "the display line isn't one of the grid: {svg}");
        assert!(svg.contains(">R&lt;</text>") && svg.ends_with("</g></svg>") && !svg.contains("scale"));
    }

    #[test]
    fn a_part_of_a_drawing() {
        let all = [FRAME, END].concat();
        for n in 0..all.len() {
            let p = Picture::read(true, &all.as_bytes()[..n]);
            assert_eq!(p.check().is_ok(), n >= all.find("SP0;").unwrap() + 4, "{n}");
            p.svg(false);
        }
        assert_eq!(Picture::read(true, &all.as_bytes()[..FRAME.len()]).strokes.len(), 2);
        assert!(Picture::read(true, b"00000001.3E+9\n").check().unwrap_err().contains("didn't send"));
    }
}
