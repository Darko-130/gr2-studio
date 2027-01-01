//! Entpacker für die Kompressionsart 2 („Oodle1“) in GR2-Abschnitten.
//! Ablauf: LZ77 mit adaptiven Häufigkeitstabellen über einem Bereichskodierer.
//! Herleitung: siehe MECHANICS.md, Abschnitt „Kompression“.

/// Bereichsdekodierer mit 7 Bit Versatz: das niederwertigste Bit jedes Bytes
/// wandert in den nächsten Schritt.
struct RangeDecoder<'a> {
    data: &'a [u8],
    pos: usize,
    low: u32,
    range: u32,
    carry: u32,
}

impl<'a> RangeDecoder<'a> {
    fn new(data: &'a [u8]) -> Self {
        let first = data.first().copied().unwrap_or(0) as u32;
        Self { data, pos: 1, low: first >> 1, range: 0x80, carry: first & 1 }
    }

    fn refill(&mut self) {
        while self.range <= 0x80_0000 {
            let byte = self.data.get(self.pos).copied().unwrap_or(0) as u32;
            self.pos += 1;
            self.low = (self.low << 8) | (self.carry << 7) | (byte >> 1);
            self.carry = byte & 1;
            self.range = (self.range << 8).max(1);
        }
    }

    /// Schaut auf den nächsten Wert in `0..1 << bits`, ohne ihn zu verbrauchen.
    fn peek(&mut self, bits: u32) -> (u32, u32) {
        self.refill();
        let step = self.range >> bits;
        ((self.low / step).min((1 << bits) - 1), step)
    }

    fn consume(&mut self, start: u32, width: u32, total: u32, step: u32) {
        let skipped = start.wrapping_mul(step);
        self.low = self.low.wrapping_sub(skipped);
        if start + width < total {
            self.range = step.wrapping_mul(width);
        } else {
            self.range = self.range.wrapping_sub(skipped);
        }
    }

    fn bit(&mut self) -> u32 {
        let (value, step) = self.peek(1);
        self.consume(value, 1, 2, step);
        value
    }

    fn uniform(&mut self, count: u32) -> u32 {
        self.refill();
        let count = count.max(1);
        let step = self.range / count;
        let value = (self.low / step).min(count - 1);
        self.consume(value, 1, count, step);
        value
    }
}

/// Adaptive Häufigkeitstabelle. Platz 0 ist das Fluchtsymbol für neue Werte.
struct Model {
    weights: Vec<u16>,
    values: Vec<u16>,
    ranges: Vec<u16>,
    total: u16,
    rebuild_at: u16,
    step: u16,
    step_cap: u16,
    halve_at: u16,
    used: usize,
    built: usize,
    capacity: usize,
}

impl Model {
    fn new(max_value: u32, capacity: u32) -> Self {
        let capacity = capacity as usize;
        let halve_at = max_value.wrapping_mul(32).clamp(0x100, 0x3b38);
        let wanted = max_value.wrapping_mul(2);
        let step_cap = if wanted < 0x80 { 0x80 } else { wanted.min((halve_at >> 1) - 0x20) };
        let mut weights = vec![0u16; capacity + 3];
        weights[0] = 4;
        let mut ranges = vec![0xc000u16; capacity + 4];
        ranges[0] = 0x8000;
        Self {
            weights,
            values: vec![0; capacity + 3],
            ranges,
            total: 4,
            rebuild_at: 8,
            step: 4,
            step_cap: step_cap as u16,
            halve_at: halve_at as u16,
            used: 0,
            built: 0,
            capacity,
        }
    }

    fn halve(&mut self) {
        self.weights[0] >>= 1;
        self.total = self.weights[0];
        let mut best = 0u16;
        let mut best_index = usize::MAX;
        let mut i = 1;
        'all: while i <= self.used {
            while self.weights[i] < 2 {
                if self.used <= i {
                    self.weights[i] = 0;
                    self.used -= 1;
                    break 'all;
                }
                self.weights[i] = self.weights[self.used];
                self.values[i] = self.values[self.used];
                self.weights[self.used] = 0;
                self.used -= 1;
            }
            self.weights[i] >>= 1;
            self.total = self.total.wrapping_add(self.weights[i]);
            if self.weights[i] > best {
                best = self.weights[i];
                best_index = i;
            }
            i += 1;
        }
        if best != 0 && self.used != 0 && best_index != self.used {
            self.weights.swap(best_index, self.used);
            self.values.swap(best_index, self.used);
        }
        if self.used != self.capacity && self.weights[0] == 0 {
            self.weights[0] = 1;
            self.total = self.total.wrapping_add(1);
        }
    }

    fn rebuild(&mut self) {
        let scale = 0x20000 / self.total.max(1) as u32;
        let mut acc = 0x8000u32;
        self.ranges[0] = 0x8000;
        for i in 0..=self.used {
            acc += (self.weights[i] as u32 * scale) >> 3;
            self.ranges[i + 1] = acc as u16;
        }
        let doubled = self.step as u32 * 2;
        let ahead = if doubled <= self.step_cap as u32 {
            self.step = doubled as u16;
            self.step
        } else {
            self.step_cap
        };
        self.rebuild_at = self.total.wrapping_add(ahead);
        self.built = self.used;
        for r in &mut self.ranges[self.used + 1..] {
            *r = 0xc000;
        }
    }

    /// Liefert den dekodierten Wert; `fresh` ist die Anzahl möglicher neuer Werte.
    fn decode(&mut self, rc: &mut RangeDecoder, fresh: u32) -> u32 {
        if self.rebuild_at <= self.total {
            if self.halve_at <= self.rebuild_at {
                self.halve();
            }
            self.rebuild();
        }
        let (value, step) = rc.peek(14);
        let key = value as u16 + 0x8000;
        let index = self.ranges[..self.built + 2].partition_point(|&r| r <= key).max(1) - 1;
        let start = self.ranges[index] as u32;
        let end = self.ranges[index + 1] as u32;
        rc.consume(start - 0x8000, end - start, 0x4000, step);
        self.weights[index] = self.weights[index].wrapping_add(1);
        self.total = self.total.wrapping_add(1);
        if index > 0 {
            return self.values[index] as u32;
        }
        if self.used == self.built || rc.bit() == 0 {
            // Ein Wert, der in dieser Tabelle noch nie vorkam.
            let slot = self.used + 1;
            if slot >= self.weights.len() {
                return rc.uniform(fresh);
            }
            self.used = slot;
            self.weights[slot] += 2;
            self.total = self.total.wrapping_add(2);
            if self.used == self.capacity {
                self.total = self.total.wrapping_sub(self.weights[0]);
                self.weights[0] = 0;
            }
            let v = rc.uniform(fresh);
            self.values[slot] = v as u16;
            return v;
        }
        // Neu seit dem letzten Umbau, aber schon einmal gesehen.
        let slot = rc.uniform((self.used - self.built) as u32) as usize + self.built + 1;
        self.weights[slot] = self.weights[slot].wrapping_add(2);
        self.total = self.total.wrapping_add(2);
        self.values[slot] as u32
    }
}

/// Ein Teilstrom mit eigenen Tabellen (GR2 legt drei hintereinander).
struct Block {
    literal_values: u32,
    window: u32,
    produced: u32,
    last_length: usize,
    literals: Vec<Model>,
    lengths: Vec<Model>,
    low: Model,
    high: Model,
    mid: Vec<Model>,
}

const LONG_LENGTHS: [usize; 4] = [128, 192, 256, 512];

impl Block {
    fn new(params: [u32; 3]) -> Self {
        let literal_values = params[0] & 0x1ff;
        let window = params[0] >> 9;
        let low_values = (window + 1).min(4);
        let mid_values = ((window >> 2) + 1).min(0x100);
        let high_values = (window >> 10) + 1;
        let literal_used = params[1] & 0x1ff;
        let high_used = (params[1] >> 19) + 1;
        let literals = (0..4)
            .map(|_| Model::new(literal_values.wrapping_sub(1), literal_used))
            .collect();
        let mut lengths: Vec<Model> = Vec::with_capacity(65);
        for group in 0..4 {
            let used = (params[2] >> ((3 - group) * 8)) & 0xff;
            lengths.extend((0..16).map(|_| Model::new(0x40, used)));
        }
        lengths.push(Model::new(0x40, params[2] & 0xff));
        Self {
            literal_values,
            window,
            produced: 0,
            last_length: 0,
            literals,
            lengths,
            low: Model::new(low_values - 1, low_values),
            high: Model::new(high_values - 1, high_used),
            mid: (0..high_values).map(|_| Model::new(mid_values - 1, mid_values)).collect(),
        }
    }

    fn step(&mut self, rc: &mut RangeDecoder, out: &mut Vec<u8>) -> Result<(), String> {
        let symbol = self.lengths[self.last_length].decode(rc, 0x41) as usize;
        if symbol > 64 {
            return Err("ungültige Länge im gepackten Datenstrom".into());
        }
        self.last_length = symbol;
        if symbol == 0 {
            let lane = out.len() & 3;
            let byte = self.literals[lane].decode(rc, self.literal_values);
            out.push(byte as u8);
            self.produced += 1;
            return Ok(());
        }
        let reach = self.produced.min(self.window);
        let length = if symbol < 0x3d { symbol + 1 } else { LONG_LENGTHS[symbol - 0x3d] };
        let low = self.low.decode(rc, (self.window + 1).min(4));
        let high = self.high.decode(rc, (reach >> 10) + 1);
        let mid_count = if reach < 0x400 { (reach >> 2) + 1 } else { 0x100 };
        let mid = self
            .mid
            .get_mut(high as usize)
            .ok_or("ungültiger Verweis im gepackten Datenstrom")?
            .decode(rc, mid_count);
        let distance = (high * 0x400 + mid * 4 + low + 1) as usize;
        if distance > out.len() {
            return Err("Verweis vor den Anfang der Daten".into());
        }
        self.produced += length as u32;
        let from = out.len() - distance;
        for i in 0..length {
            out.push(out[from + i]);
        }
        Ok(())
    }
}

/// `stops` sind die Grenzen der drei Teilströme; die letzte ist die Endgröße.
pub fn decompress(input: &[u8], stops: [usize; 3], big_endian: bool) -> Result<Vec<u8>, String> {
    if input.len() < 36 {
        return Err("gepackter Abschnitt ist zu kurz".into());
    }
    let word = |i: usize| {
        let b = [input[i * 4], input[i * 4 + 1], input[i * 4 + 2], input[i * 4 + 3]];
        if big_endian { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) }
    };
    let mut rc = RangeDecoder::new(&input[36..]);
    let mut out = Vec::with_capacity(stops[2] + 512);
    for (i, &stop) in stops.iter().enumerate() {
        let mut block = Block::new([word(i * 3), word(i * 3 + 1), word(i * 3 + 2)]);
        while out.len() < stop {
            if rc.pos > rc.data.len() + 16 {
                return Err("gepackter Datenstrom endet zu früh".into());
            }
            block.step(&mut rc, &mut out)?;
        }
    }
    out.truncate(stops[2]);
    Ok(out)
}
