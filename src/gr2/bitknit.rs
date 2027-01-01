//! Entpacker für die Kompressionsarten 3 und 4 („BitKnit“).
//! LZ77 mit zwei verschränkten rANS-Zuständen und adaptiven Tabellen;
//! je 64 KiB beginnt ein neuer Block. Herleitung: MECHANICS.md.

const MAGIC: u32 = 0x75b1;
const RESET: u32 = 0x10000;
const SHORT: &str = "BitKnit-Daten enden zu früh";

struct Model {
    cdf: Vec<u16>,
    freq: Vec<u16>,
    left: u32,
    bonus: u16,
}

impl Model {
    fn new(cdf: Vec<u16>, bonus: u16) -> Self {
        let symbols = cdf.len() - 1;
        Self { cdf, freq: vec![1; symbols], left: 0x400, bonus }
    }

    fn literals() -> Self {
        let cdf = (0..=300u32)
            .map(|i| if i < 264 { (i * 0x7fdc / 0x108) as u16 } else { (i + 0x7ed4) as u16 })
            .collect();
        Self::new(cdf, 0x2d5)
    }

    fn even(symbols: u32, bonus: u16) -> Self {
        Self::new((0..=symbols).map(|i| (i * 0x8000 / symbols) as u16).collect(), bonus)
    }

    fn learn(&mut self, symbol: usize) {
        self.freq[symbol] = self.freq[symbol].wrapping_add(0x1f);
        self.left -= 1;
        if self.left > 0 {
            return;
        }
        self.left = 0x400;
        self.freq[symbol] = self.freq[symbol].wrapping_add(self.bonus);
        let mut sum = 0i32;
        for i in 0..self.freq.len() {
            sum += self.freq[i] as i32;
            self.freq[i] = 1;
            let old = self.cdf[i + 1] as i32;
            self.cdf[i + 1] = (old + ((sum - old) >> 1)) as u16;
        }
    }
}

struct Words<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Words<'_> {
    fn next(&mut self) -> Result<u32, String> {
        let b = self.data.get(self.pos..self.pos + 2).ok_or(SHORT)?;
        self.pos += 2;
        Ok(u16::from_le_bytes([b[0], b[1]]) as u32)
    }

    fn renorm(&mut self, x: u32) -> Result<u32, String> {
        Ok(if x < RESET { (x << 16) | self.next()? } else { x })
    }
}

/// Die beiden Zustände wechseln sich nach jeder Lesung ab.
struct Pair {
    now: u32,
    other: u32,
}

impl Pair {
    fn symbol(&mut self, model: &mut Model, src: &mut Words) -> Result<usize, String> {
        let slot = self.now & 0x7fff;
        let s = model.cdf.partition_point(|&c| c as u32 <= slot).max(1) - 1;
        if s >= model.freq.len() {
            return Err("ungültiges BitKnit-Symbol".into());
        }
        let (lo, hi) = (model.cdf[s] as u32, model.cdf[s + 1] as u32);
        let x = (hi - lo) * (self.now >> 15) + slot - lo;
        self.now = src.renorm(x)?;
        model.learn(s);
        std::mem::swap(&mut self.now, &mut self.other);
        Ok(s)
    }

    fn bits(&mut self, count: u32, src: &mut Words) -> Result<u32, String> {
        let mut x = self.now;
        self.now = src.renorm(x >> (count & 15))?;
        if count > 15 {
            x = (x << 16) | src.next()?;
        }
        std::mem::swap(&mut self.now, &mut self.other);
        Ok(x & ((1u32 << count) - 1))
    }
}

/// Entpackt genau `size` Bytes und liefert zusätzlich die verbrauchte Eingabelänge.
pub fn decompress(input: &[u8], size: usize) -> Result<(Vec<u8>, usize), String> {
    let mut src = Words { data: input, pos: 0 };
    let mut out: Vec<u8> = Vec::with_capacity(size);
    if size == 0 {
        return Ok((out, 0));
    }
    if src.next()? != MAGIC {
        return Err("BitKnit-Kennung fehlt".into());
    }
    let mut literals: Vec<Model> = (0..4).map(|_| Model::literals()).collect();
    let mut recents: Vec<Model> = (0..4).map(|_| Model::even(40, 0x3d9)).collect();
    let mut widths = Model::even(21, 0x3ec);
    let mut distances = [1usize; 8];
    let mut order = 0x00fa_c688u32;
    let mut last = 1usize;

    while out.len() < size {
        let block_end = ((out.len() | 0xffff) + 1).min(size);
        let head = src.next()?;
        if head == 0 {
            let count = block_end - out.len();
            let raw = src.data.get(src.pos..src.pos + count).ok_or(SHORT)?;
            out.extend_from_slice(raw);
            src.pos += count + (count & 1);
            continue;
        }
        let low = src.next()?;
        let split = (low & 15) + 16;
        let mut merged = src.renorm(((head << 16) | low) >> 4)?;
        let first = src.renorm(merged >> (split & 15))?;
        merged = (merged << 16) | src.next()?;
        let second = (merged & ((1u32 << split) - 1)) | (1u32 << split);
        let mut st = Pair { now: first, other: second };
        if out.is_empty() {
            out.push(st.now as u8);
            st.now = src.renorm(st.now >> 8)?;
            std::mem::swap(&mut st.now, &mut st.other);
        }
        while out.len() < block_end {
            let lane = out.len() & 3;
            let symbol = st.symbol(&mut literals[lane], &mut src)?;
            if symbol < 0x100 {
                let from = out.len().checked_sub(last).ok_or("BitKnit-Verweis vor den Anfang")?;
                out.push(out[from].wrapping_add(symbol as u8));
                continue;
            }
            let length = if symbol < 0x120 {
                symbol - 0xfe
            } else {
                let n = symbol as u32 - 0x11f;
                (1usize << n) + 0x20 + st.bits(n, &mut src)? as usize
            };
            let recent = st.symbol(&mut recents[lane], &mut src)?;
            let distance = if recent < 8 {
                let shift = recent as u32 * 3;
                let mask = (!7u32) << shift;
                let slot = (order >> shift) & 7;
                order = ((slot + (order << 3)) & !mask) | (order & mask);
                distances[slot as usize]
            } else {
                let n = st.symbol(&mut widths, &mut src)? as u32;
                let extra = st.bits(n, &mut src)? as usize;
                let d = (extra + (1usize << n)) * 32 + recent - 39;
                distances[(order >> 21 & 7) as usize] = distances[(order >> 18 & 7) as usize];
                distances[(order >> 18 & 7) as usize] = d;
                d
            };
            if distance > out.len() || out.len() + length > size {
                return Err("ungültiger BitKnit-Verweis".into());
            }
            last = distance;
            let from = out.len() - distance;
            for i in 0..length {
                out.push(out[from + i]);
            }
        }
        if st.now != RESET || st.other != RESET {
            return Err("BitKnit-Prüfzustand stimmt nicht".into());
        }
    }
    Ok((out, src.pos))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unkomprimierte Blöcke: Kennung, Null, Rohdaten, Füllbyte.
    #[test]
    fn raw_blocks() {
        let data: Vec<u8> = (0..70001u32).map(|i| (i * 7) as u8).collect();
        let mut packed = MAGIC.to_le_bytes()[..2].to_vec();
        for chunk in data.chunks(0x10000) {
            packed.extend([0, 0]);
            packed.extend(chunk);
            if chunk.len() & 1 == 1 {
                packed.push(0);
            }
        }
        let (out, used) = decompress(&packed, data.len()).unwrap();
        assert!(out == data);
        assert_eq!(used, packed.len());
    }

    #[test]
    fn broken_input_is_an_error() {
        assert!(decompress(&[1, 2, 3, 4], 10).is_err());
        assert!(decompress(&[0xb1, 0x75, 9, 9, 9, 9], 100).is_err());
    }
}
