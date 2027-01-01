//! Der Dateirahmen: Kennung, Abschnittstabelle, Zeiger-Korrekturen und die
//! selbstbeschreibenden Typen, mit denen sich jede GR2-Datei lesen lässt.

use super::{bitknit, oodle1};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

pub const MAGIC_LE32: [u8; 16] = [
    0x29, 0xde, 0x6c, 0xc0, 0xba, 0xa4, 0x53, 0x2b, 0x25, 0xf5, 0xb7, 0xa5, 0xf6, 0x66, 0xe2, 0xee,
];
const MAGIC_LE64: [u8; 16] = [
    0xe5, 0x9b, 0x49, 0x5e, 0x6f, 0x63, 0x1f, 0x14, 0x1e, 0x13, 0xeb, 0xa9, 0x90, 0xbe, 0xed, 0xc4,
];
const MAGIC_BE32: [u8; 16] = [
    0x0e, 0x11, 0x95, 0xb5, 0x6a, 0xa5, 0xb5, 0x4b, 0xeb, 0x28, 0x28, 0x50, 0x25, 0x78, 0xb3, 0x04,
];
const MAGIC_BE64: [u8; 16] = [
    0x31, 0x95, 0xd4, 0xe3, 0x20, 0xdc, 0x4f, 0x62, 0xcc, 0x36, 0xd0, 0x3a, 0xb1, 0x82, 0xff, 0x89,
];
const MAGIC_OLD: [u8; 16] = [
    0xb8, 0x67, 0xb0, 0xca, 0xf8, 0x6d, 0xb1, 0x0f, 0x84, 0x72, 0x8c, 0x7e, 0x5e, 0x19, 0x00, 0x1e,
];

const NAMES: [&str; 5] = ["keine", "Oodle0", "Oodle1", "BitKnit", "BitKnit2"];

/// Ort in der Datei: Abschnitt und Versatz.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Loc {
    pub section: u32,
    pub offset: u32,
}

impl Loc {
    pub fn plus(self, n: usize) -> Loc {
        Loc { section: self.section, offset: self.offset.saturating_add(n as u32) }
    }
}

pub struct Section {
    pub data: Vec<u8>,
    pub compression: u32,
    pub packed_size: usize,
    fixups: HashMap<u32, Loc>,
}

impl Section {
    pub fn compression_name(&self) -> &'static str {
        NAMES.get(self.compression as usize).copied().unwrap_or("unbekannt")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Inline,
    Reference,
    ReferenceToArray,
    ArrayOfReferences,
    Variant,
    ReferenceToVariantArray,
    String,
    Transform,
    Real32,
    Int8,
    UInt8,
    BinormalInt8,
    NormalUInt8,
    Int16,
    UInt16,
    BinormalInt16,
    NormalUInt16,
    Int32,
    UInt32,
    Real16,
    EmptyReference,
}

impl Kind {
    pub const ALL: [Option<Kind>; 23] = [
        None,
        Some(Kind::Inline),
        Some(Kind::Reference),
        Some(Kind::ReferenceToArray),
        Some(Kind::ArrayOfReferences),
        Some(Kind::Variant),
        None,
        Some(Kind::ReferenceToVariantArray),
        Some(Kind::String),
        Some(Kind::Transform),
        Some(Kind::Real32),
        Some(Kind::Int8),
        Some(Kind::UInt8),
        Some(Kind::BinormalInt8),
        Some(Kind::NormalUInt8),
        Some(Kind::Int16),
        Some(Kind::UInt16),
        Some(Kind::BinormalInt16),
        Some(Kind::NormalUInt16),
        Some(Kind::Int32),
        Some(Kind::UInt32),
        Some(Kind::Real16),
        Some(Kind::EmptyReference),
    ];

    pub fn code(self) -> u32 {
        Self::ALL.iter().position(|k| *k == Some(self)).unwrap() as u32
    }

    /// Breite eines einzelnen Zahlenwerts; `None` bei allem anderen.
    pub fn number_size(self) -> Option<usize> {
        use Kind::*;
        Some(match self {
            Real32 | Int32 | UInt32 => 4,
            Int16 | UInt16 | BinormalInt16 | NormalUInt16 | Real16 => 2,
            Int8 | UInt8 | BinormalInt8 | NormalUInt8 => 1,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        use Kind::*;
        match self {
            Inline => "Struktur",
            Reference => "Verweis",
            ReferenceToArray => "Liste",
            ArrayOfReferences => "Liste von Verweisen",
            Variant => "freies Objekt",
            ReferenceToVariantArray => "freie Liste",
            String => "Text",
            Transform => "Transformation",
            Real32 => "real32",
            Int8 => "int8",
            UInt8 => "uint8",
            BinormalInt8 => "int8 (−1…1)",
            NormalUInt8 => "uint8 (0…1)",
            Int16 => "int16",
            UInt16 => "uint16",
            BinormalInt16 => "int16 (−1…1)",
            NormalUInt16 => "uint16 (0…1)",
            Int32 => "int32",
            UInt32 => "uint32",
            Real16 => "real16",
            EmptyReference => "leerer Verweis",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Member {
    pub kind: Kind,
    pub name: String,
    pub target: Option<Loc>,
    pub width: usize,
    /// Versatz innerhalb der Struktur.
    pub at: usize,
    pub size: usize,
}

#[derive(Debug)]
pub struct Type {
    pub members: Vec<Member>,
    pub size: usize,
}

pub struct GrFile {
    pub sections: Vec<Section>,
    pub version: u32,
    pub tag: u32,
    pub big_endian: bool,
    pub wide: bool,
    pub crc_ok: bool,
    pub total_size: usize,
    pub string_crc: u32,
    root_type: Loc,
    root: Loc,
    strings: Option<Vec<String>>,
    types: RefCell<HashMap<Loc, Rc<Type>>>,
    /// So viele Einträge darf das Einlesen noch anfassen. Beschädigte Dateien
    /// mit ineinander verschachtelten Riesenlisten enden so nach kurzer Zeit.
    budget: Cell<usize>,
}

fn half_to_f32(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = (h >> 10 & 0x1f) as i32;
    let frac = (h & 0x3ff) as f32;
    sign * match exp {
        0 => frac * 2f32.powi(-24),
        31 if frac == 0.0 => f32::INFINITY,
        31 => f32::NAN,
        _ => (1.0 + frac / 1024.0) * 2f32.powi(exp - 15),
    }
}

impl GrFile {
    /// Öffnet eine Datei. Wurden ihre Texte in eine gemeinsame Textdatei
    /// (`.gsd`) ausgelagert, wird diese im selben Ordner gesucht.
    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("Datei nicht lesbar: {e}"))?;
        let mut file = Self::parse(&bytes)?;
        if file.needs_strings() {
            let folder = path.parent().unwrap_or(Path::new("."));
            let candidates = std::fs::read_dir(folder).into_iter().flatten().flatten();
            for entry in candidates {
                let p = entry.path();
                if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gsd")) && file.attach_strings(&p) {
                    break;
                }
            }
            if file.strings.is_none() {
                return Err("Diese Datei hat ihre Namen in eine gemeinsame Textdatei (.gsd) \
                            ausgelagert. Lege die passende .gsd-Datei in denselben Ordner."
                    .into());
            }
        }
        Ok(file)
    }

    fn needs_strings(&self) -> bool {
        self.version >= 7 && self.string_crc != 0
    }

    fn attach_strings(&mut self, path: &Path) -> bool {
        let Ok(bytes) = std::fs::read(path) else { return false };
        let Ok(db) = Self::parse(&bytes) else { return false };
        let Ok(root) = db.root() else { return false };
        if root.int("DatabaseCRC").map(|v| v as u32) != Some(self.string_crc) {
            return false;
        }
        self.strings = root.field("Strings").map(|f| f.string_list());
        self.strings.is_some()
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let magic: [u8; 16] = bytes.get(..16).ok_or("Die Datei ist zu kurz.")?.try_into().unwrap();
        let (big_endian, wide) = match magic {
            MAGIC_LE32 | MAGIC_OLD => (false, false),
            MAGIC_LE64 => (false, true),
            MAGIC_BE32 => (true, false),
            MAGIC_BE64 => (true, true),
            _ => return Err("Das ist keine GR2-Datei (unbekannte Kennung).".into()),
        };
        let word = |at: usize| -> Result<u32, String> {
            let b: [u8; 4] = bytes
                .get(at..at.saturating_add(4))
                .ok_or("Die Datei ist unvollständig.")?
                .try_into()
                .unwrap();
            Ok(if big_endian { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) })
        };
        let head = 32;
        let version = word(head)?;
        if !(6..=7).contains(&version) {
            return Err(format!("GR2-Version {version} wird nicht unterstützt (nur 6 und 7)."));
        }
        let total_size = word(head + 4)? as usize;
        let crc = word(head + 8)?;
        let array_at = head + word(head + 12)? as usize;
        let count = word(head + 16)? as usize;
        if count > 32 {
            return Err("Die Abschnittstabelle ist beschädigt.".into());
        }
        let loc = |at| -> Result<Loc, String> { Ok(Loc { section: word(at)?, offset: word(at + 4)? }) };
        let root_type = loc(head + 20)?;
        let root = loc(head + 28)?;
        let tag = word(head + 36)?;
        let header_size = if version == 7 { 72 } else { 56 };
        let string_crc = if version == 7 { word(head + 56)? } else { 0 };
        let end = total_size.min(bytes.len());
        let crc_ok = total_size <= bytes.len()
            && bytes.get(head + header_size..end).is_some_and(|b| crc32(b) == crc);

        let mut sections = Vec::with_capacity(count);
        for i in 0..count {
            let at = array_at + i * 44;
            let mut w = [0u32; 11];
            for (k, v) in w.iter_mut().enumerate() {
                *v = word(at + k * 4)?;
            }
            sections.push(Self::load_section(bytes, w, big_endian).map_err(|e| format!("Abschnitt {i}: {e}"))?);
        }
        // Zeiger, die ins Leere führen, gelten als nicht gesetzt.
        let sizes: Vec<usize> = sections.iter().map(|s: &Section| s.data.len()).collect();
        let valid = |l: &Loc| sizes.get(l.section as usize).is_some_and(|n| l.offset as usize <= *n);
        if !valid(&root_type) || !valid(&root) {
            return Err("Die Datei ist beschädigt: Der Einstiegspunkt fehlt.".into());
        }
        for s in &mut sections {
            s.fixups.retain(|_, to| valid(to));
        }
        Ok(Self {
            sections,
            version,
            tag,
            big_endian,
            wide,
            crc_ok,
            total_size,
            string_crc,
            root_type,
            root,
            strings: None,
            types: RefCell::default(),
            budget: Cell::new(usize::MAX),
        })
    }

    fn load_section(bytes: &[u8], w: [u32; 11], big_endian: bool) -> Result<Section, String> {
        let compression = w[0];
        let (at, packed, size) = (w[1] as usize, w[2] as usize, w[3] as usize);
        let (first16, first8) = (w[5] as usize, w[6] as usize);
        if size > 1 << 30 {
            return Err("unplausible Größe".into());
        }
        let input = if size == 0 {
            &[][..]
        } else {
            bytes.get(at..at.saturating_add(packed)).ok_or("Daten fehlen")?
        };
        let data = match compression {
            _ if size == 0 => Vec::new(),
            0 => input.get(..size).ok_or("Daten fehlen")?.to_vec(),
            1 => return Err("Das veraltete Packverfahren Oodle0 wird nicht unterstützt.".into()),
            2 => oodle1::decompress(input, [first16.min(size), first8.min(size), size], big_endian)?,
            3 => {
                let mut out = Vec::with_capacity(size);
                let mut used = 0;
                for stop in [first16, first8, size] {
                    let part = stop.saturating_sub(out.len());
                    let (piece, n) = bitknit::decompress(&input[used..], part)?;
                    out.extend(piece);
                    used += n;
                }
                out
            }
            4 => bitknit::decompress(input, size)?.0,
            other => return Err(format!("unbekanntes Packverfahren {other}")),
        };

        let fix_at = w[7] as usize;
        let fix_count = w[8] as usize;
        let mut fixups = HashMap::with_capacity(fix_count.min(1 << 20));
        if fix_count > 0 {
            let length = fix_count.checked_mul(12).ok_or("Zeigertabelle beschädigt")?;
            let table = if compression == 4 {
                let b = bytes.get(fix_at..fix_at.saturating_add(4)).ok_or("Zeigertabelle fehlt")?;
                let b: [u8; 4] = b.try_into().unwrap();
                let n = if big_endian { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) } as usize;
                let part = bytes.get(fix_at + 4..(fix_at + 4).saturating_add(n)).ok_or("Zeigertabelle fehlt")?;
                bitknit::decompress(part, length)?.0
            } else {
                bytes.get(fix_at..fix_at.saturating_add(length)).ok_or("Zeigertabelle fehlt")?.to_vec()
            };
            for entry in table.chunks_exact(12) {
                let v = |i: usize| {
                    let b: [u8; 4] = entry[i * 4..i * 4 + 4].try_into().unwrap();
                    if big_endian { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) }
                };
                fixups.insert(v(0), Loc { section: v(1), offset: v(2) });
            }
        }
        Ok(Section { data, compression, packed_size: packed, fixups })
    }

    // ---- einfache Lesezugriffe ---------------------------------------------

    pub fn bytes(&self, at: Loc, len: usize) -> Option<&[u8]> {
        let start = at.offset as usize;
        self.sections.get(at.section as usize)?.data.get(start..start.checked_add(len)?)
    }

    fn pointer_size(&self) -> usize {
        if self.wide { 8 } else { 4 }
    }

    pub fn u32_at(&self, at: Loc) -> Option<u32> {
        let b: [u8; 4] = self.bytes(at, 4)?.try_into().ok()?;
        Some(if self.big_endian { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) })
    }

    fn u16_at(&self, at: Loc) -> Option<u16> {
        let b: [u8; 2] = self.bytes(at, 2)?.try_into().ok()?;
        Some(if self.big_endian { u16::from_be_bytes(b) } else { u16::from_le_bytes(b) })
    }

    pub fn pointer(&self, at: Loc) -> Option<Loc> {
        self.sections.get(at.section as usize)?.fixups.get(&at.offset).copied()
    }

    /// Zahl beliebigen Typs, normierte Typen bereits auf 0…1 bzw. −1…1 gebracht.
    pub fn number(&self, kind: Kind, at: Loc) -> Option<f64> {
        use Kind::*;
        Some(match kind {
            Real32 => f32::from_bits(self.u32_at(at)?) as f64,
            Int32 => self.u32_at(at)? as i32 as f64,
            UInt32 => self.u32_at(at)? as f64,
            Real16 => half_to_f32(self.u16_at(at)?) as f64,
            Int16 => self.u16_at(at)? as i16 as f64,
            UInt16 => self.u16_at(at)? as f64,
            BinormalInt16 => self.u16_at(at)? as i16 as f64 / 32767.0,
            NormalUInt16 => self.u16_at(at)? as f64 / 65535.0,
            Int8 => self.bytes(at, 1)?[0] as i8 as f64,
            UInt8 => self.bytes(at, 1)?[0] as f64,
            BinormalInt8 => self.bytes(at, 1)?[0] as i8 as f64 / 127.0,
            NormalUInt8 => self.bytes(at, 1)?[0] as f64 / 255.0,
            _ => return None,
        })
    }

    fn raw_string(&self, at: Loc) -> Option<String> {
        let data = &self.sections.get(at.section as usize)?.data;
        let tail = data.get(at.offset as usize..)?;
        let end = tail.iter().position(|&b| b == 0)?;
        Some(match std::str::from_utf8(&tail[..end]) {
            Ok(s) => s.to_owned(),
            // Alte Exporter schreiben Windows-Zeichensätze.
            Err(_) => tail[..end].iter().map(|&b| b as char).collect(),
        })
    }

    pub fn string_at(&self, at: Loc) -> Option<String> {
        if let Some(target) = self.pointer(at) {
            return self.raw_string(target);
        }
        let strings = self.strings.as_ref()?;
        strings.get(self.u32_at(at)? as usize).cloned()
    }

    // ---- Typen ---------------------------------------------------------------

    pub fn type_at(&self, at: Loc) -> Option<Rc<Type>> {
        if let Some(t) = self.types.borrow().get(&at) {
            return Some(t.clone());
        }
        // Platzhalter gegen Endlosschleifen bei beschädigten Dateien.
        self.types.borrow_mut().insert(at, Rc::new(Type { members: Vec::new(), size: 0 }));
        let p = self.pointer_size();
        let entry = 4 + p + p + 4 + 12 + p;
        let mut members = Vec::new();
        let mut size = 0usize;
        for i in 0..512 {
            let e = at.plus(i * entry);
            let code = self.u32_at(e)? as usize;
            if code == 0 {
                break;
            }
            let kind = (*Kind::ALL.get(code)?)?;
            let name = self.string_at(e.plus(4)).unwrap_or_default();
            let target = self.pointer(e.plus(4 + p));
            let width = (self.u32_at(e.plus(4 + 2 * p))? as usize).max(1);
            let one = match kind {
                Kind::Inline => self.type_at(target?)?.size,
                Kind::Reference | Kind::String | Kind::EmptyReference => p,
                Kind::ReferenceToArray | Kind::ArrayOfReferences => 4 + p,
                Kind::Variant => 2 * p,
                Kind::ReferenceToVariantArray => 2 * p + 4,
                Kind::Transform => 68,
                other => other.number_size()?,
            };
            let bytes = one.checked_mul(width).filter(|b| *b < 1 << 24)?;
            members.push(Member { kind, name, target, width, at: size, size: bytes });
            size = size.checked_add(bytes)?;
        }
        let t = Rc::new(Type { members, size });
        self.types.borrow_mut().insert(at, t.clone());
        Some(t)
    }

    /// Begrenzt den Aufwand fürs Einlesen (`true`) oder hebt die Grenze auf;
    /// meldet, ob sie vorher erreicht wurde.
    pub fn limit_work(&self, on: bool) -> bool {
        let full: usize = self.sections.iter().map(|s| s.data.len()).sum();
        let before = self.budget.replace(if on { full * 8 + 100_000 } else { usize::MAX });
        before == 0
    }

    /// Höchstens so viele Einträge, wie das Budget noch hergibt.
    fn allow(&self, count: usize) -> usize {
        let left = self.budget.get();
        let count = count.min(left);
        if left != usize::MAX {
            self.budget.set(left - count);
        }
        count
    }

    pub fn root_type(&self) -> Loc {
        self.root_type
    }

    pub fn root(&self) -> Result<Obj<'_>, String> {
        let ty = self.type_at(self.root_type).ok_or("Die Typbeschreibung der Datei ist beschädigt.")?;
        Ok(Obj { file: self, ty, at: self.root })
    }
}

/// Eine Struktur in der Datei, zusammen mit ihrer Beschreibung.
#[derive(Clone)]
pub struct Obj<'a> {
    pub file: &'a GrFile,
    pub ty: Rc<Type>,
    pub at: Loc,
}

#[derive(Clone)]
pub struct Field<'a> {
    pub file: &'a GrFile,
    pub member: Member,
    pub at: Loc,
}

impl<'a> Obj<'a> {
    pub fn fields(&self) -> impl Iterator<Item = Field<'a>> + '_ {
        self.ty.members.iter().map(|m| Field { file: self.file, member: m.clone(), at: self.at.plus(m.at) })
    }

    pub fn field(&self, name: &str) -> Option<Field<'a>> {
        self.fields().find(|f| f.member.name == name)
    }

    pub fn text(&self, name: &str) -> String {
        self.field(name).and_then(|f| f.text()).unwrap_or_default()
    }

    pub fn int(&self, name: &str) -> Option<i64> {
        self.field(name)?.numbers().first().map(|v| *v as i64)
    }

    pub fn floats(&self, name: &str) -> Vec<f32> {
        self.field(name).map(|f| f.numbers().iter().map(|v| *v as f32).collect()).unwrap_or_default()
    }

    pub fn float(&self, name: &str) -> Option<f32> {
        self.floats(name).first().copied()
    }

    pub fn array<const N: usize>(&self, name: &str) -> Option<[f32; N]> {
        self.floats(name).try_into().ok()
    }

    pub fn list(&self, name: &str) -> Vec<Obj<'a>> {
        self.field(name).map(|f| f.objects()).unwrap_or_default()
    }

    pub fn object(&self, name: &str) -> Option<Obj<'a>> {
        self.field(name)?.objects().into_iter().next()
    }
}

impl<'a> Field<'a> {
    pub fn text(&self) -> Option<String> {
        (self.member.kind == Kind::String).then(|| self.file.string_at(self.at)).flatten()
    }

    /// Alle Zahlen dieses Feldes; bei Transformationen die 17 Werte
    /// (Kennzeichen, Position, Drehung, Skalierung/Scherung).
    pub fn numbers(&self) -> Vec<f64> {
        if self.member.kind == Kind::Transform {
            let mut out = vec![self.file.u32_at(self.at).unwrap_or(0) as f64];
            out.extend((1..17).filter_map(|i| self.file.number(Kind::Real32, self.at.plus(i * 4))));
            return out;
        }
        let Some(size) = self.member.kind.number_size() else { return Vec::new() };
        (0..self.file.allow(self.member.width))
            .filter_map(|i| self.file.number(self.member.kind, self.at.plus(i * size)))
            .collect()
    }

    /// Anzahl der Einträge einer Liste.
    pub fn count(&self) -> usize {
        let at = match self.member.kind {
            Kind::ReferenceToArray | Kind::ArrayOfReferences => self.at,
            Kind::ReferenceToVariantArray => self.at.plus(self.file.pointer_size()),
            _ => return 0,
        };
        self.file.u32_at(at).unwrap_or(0) as i32 as i64 as usize & 0x7fff_ffff
    }

    /// Ort der Daten, auf die dieses Feld zeigt.
    pub fn target(&self) -> Option<Loc> {
        let p = self.file.pointer_size();
        match self.member.kind {
            Kind::Reference | Kind::String => self.file.pointer(self.at),
            Kind::ReferenceToArray | Kind::ArrayOfReferences => self.file.pointer(self.at.plus(4)),
            Kind::Variant => self.file.pointer(self.at.plus(p)),
            Kind::ReferenceToVariantArray => self.file.pointer(self.at.plus(p + 4)),
            Kind::Inline => Some(self.at),
            _ => None,
        }
    }

    pub fn target_type(&self) -> Option<Rc<Type>> {
        let at = match self.member.kind {
            Kind::Variant | Kind::ReferenceToVariantArray => self.file.pointer(self.at)?,
            _ => self.member.target?,
        };
        self.file.type_at(at)
    }

    pub fn objects(&self) -> Vec<Obj<'a>> {
        let Some(ty) = self.target_type() else { return Vec::new() };
        let Some(at) = self.target() else { return Vec::new() };
        let file = self.file;
        let make = |at| Obj { file, ty: ty.clone(), at };
        let limit = |step: usize| {
            let left = file.sections.get(at.section as usize).map_or(0, |s| s.data.len());
            file.allow(self.count().min(left / step.max(1)))
        };
        match self.member.kind {
            Kind::Inline => (0..file.allow(self.member.width)).map(|i| make(at.plus(i * ty.size))).collect(),
            Kind::Reference | Kind::Variant => (0..file.allow(1)).map(|_| make(at)).collect(),
            Kind::ReferenceToArray | Kind::ReferenceToVariantArray => {
                (0..limit(ty.size)).map(|i| make(at.plus(i * ty.size))).collect()
            }
            Kind::ArrayOfReferences => {
                let p = file.pointer_size();
                (0..limit(p)).filter_map(|i| file.pointer(at.plus(i * p))).map(make).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Liste einfacher Zahlen (jede Struktur hat genau ein Zahlenfeld).
    pub fn number_list(&self) -> Vec<f64> {
        let (Some(ty), Some(at)) = (self.target_type(), self.target()) else { return Vec::new() };
        let [m] = &ty.members[..] else { return Vec::new() };
        let Some(size) = m.kind.number_size() else { return Vec::new() };
        let count = self.count().min(self.file.sections[at.section as usize].data.len() / size);
        (0..self.file.allow(count)).map_while(|i| self.file.number(m.kind, at.plus(i * size))).collect()
    }

    pub fn string_list(&self) -> Vec<String> {
        self.objects()
            .iter()
            .map(|o| o.fields().next().and_then(|f| f.text()).unwrap_or_default())
            .collect()
    }
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        *slot = (0..8).fold(i as u32, |c, _| if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 });
    }
    !data.iter().fold(!0u32, |c, &b| table[((c ^ b as u32) & 0xff) as usize] ^ (c >> 8))
}
