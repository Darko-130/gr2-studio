//! Schreibt eine Szene als GR2-Datei: Version 7, 32 Bit, unkomprimiert, mit
//! vollständiger Typbeschreibung. Aufbau: MECHANICS.md, Abschnitt „Dateirahmen“.

use super::container::{crc32, Kind, Loc, MAGIC_LE32};
use super::curve::Curve;
use super::scene::{Axes, Mesh, Scene, Skeleton, TrackGroup, Transform};
use super::pose;
use glam::Vec3;
use std::collections::HashMap;

/// Kennung des aktuellen Dateiaufbaus dieser Bibliotheksversion.
const TAG: u32 = 0x8000_0039;
const SECTIONS: usize = 8;
const HEADER: usize = 32 + 72 + SECTIONS * 44;

const MAIN: usize = 0;
const RIGID_VERTEX: usize = 1;
const RIGID_INDEX: usize = 2;
const SKINNED_VERTEX: usize = 3;
const SKINNED_INDEX: usize = 4;
const TEXTURE: usize = 5;
const TYPES: usize = 6;
/// Texte entstehen getrennt und werden am Ende hinter Abschnitt 0 gehängt.
const STRINGS: usize = SECTIONS;

// ---- Typbeschreibungen -------------------------------------------------------

type Def = &'static Struct;
struct Struct(&'static [Entry]);
struct Entry(Kind, &'static str, Option<Def>, u32);

const fn n(kind: Kind, name: &'static str) -> Entry {
    Entry(kind, name, None, 0)
}
const fn w(kind: Kind, name: &'static str, width: u32) -> Entry {
    Entry(kind, name, None, width)
}
const fn r(kind: Kind, name: &'static str, to: Def) -> Entry {
    Entry(kind, name, Some(to), 0)
}

use Kind::{
    ArrayOfReferences as Refs, Inline, Int16, Int32, NormalUInt8, Real32, Reference as Ref,
    ReferenceToArray as List, ReferenceToVariantArray as FreeList, String as Text, Transform as Trs, UInt16, UInt32,
    UInt8, Variant,
};

const EXTENDED: Entry = n(Variant, "ExtendedData");

static INT32: Struct = Struct(&[n(Int32, "Int32")]);
static INT16: Struct = Struct(&[n(Int16, "Int16")]);
static REAL32: Struct = Struct(&[n(Real32, "Real32")]);
static BYTE: Struct = Struct(&[n(UInt8, "UInt8")]);
static STRING: Struct = Struct(&[n(Text, "String")]);
static ART_TOOL: Struct = Struct(&[
    n(Text, "FromArtToolName"),
    n(Int32, "ArtToolMajorRevision"),
    n(Int32, "ArtToolMinorRevision"),
    n(Int32, "ArtToolPointerSize"),
    n(Real32, "UnitsPerMeter"),
    w(Real32, "Origin", 3),
    w(Real32, "RightVector", 3),
    w(Real32, "UpVector", 3),
    w(Real32, "BackVector", 3),
    EXTENDED,
]);
static EXPORTER: Struct = Struct(&[
    n(Text, "ExporterName"),
    n(Int32, "ExporterMajorRevision"),
    n(Int32, "ExporterMinorRevision"),
    n(Int32, "ExporterCustomization"),
    n(Int32, "ExporterBuildNumber"),
    EXTENDED,
]);
static LAYOUT: Struct =
    Struct(&[n(Int32, "BytesPerPixel"), w(Int32, "ShiftForComponent", 4), w(Int32, "BitsForComponent", 4)]);
static MIP: Struct = Struct(&[n(Int32, "Stride"), r(List, "PixelBytes", &BYTE)]);
static IMAGE: Struct = Struct(&[r(List, "MIPLevels", &MIP)]);
static TEXTURE_T: Struct = Struct(&[
    n(Text, "FromFileName"),
    n(Int32, "TextureType"),
    n(Int32, "Width"),
    n(Int32, "Height"),
    n(Int32, "Encoding"),
    n(Int32, "SubFormat"),
    r(Inline, "Layout", &LAYOUT),
    r(List, "Images", &IMAGE),
    EXTENDED,
]);
static MAP: Struct = Struct(&[n(Text, "Usage"), r(Ref, "Map", &MATERIAL)]);
static MATERIAL: Struct =
    Struct(&[n(Text, "Name"), r(List, "Maps", &MAP), r(Ref, "Texture", &TEXTURE_T), EXTENDED]);
static BONE: Struct = Struct(&[
    n(Text, "Name"),
    n(Int32, "ParentIndex"),
    n(Trs, "Transform"),
    w(Real32, "InverseWorldTransform", 16),
    n(Real32, "LODError"),
    EXTENDED,
]);
static SKELETON: Struct =
    Struct(&[n(Text, "Name"), r(List, "Bones", &BONE), n(Int32, "LODType"), EXTENDED]);
static VERTEX_NOTES: Struct = Struct(&[
    n(Text, "Name"),
    n(FreeList, "VertexAnnotations"),
    n(Int32, "IndicesMapFromVertexToAnnotation"),
    r(List, "VertexAnnotationIndices", &INT32),
]);
static VERTEX_DATA: Struct = Struct(&[
    n(FreeList, "Vertices"),
    r(List, "VertexComponentNames", &STRING),
    r(List, "VertexAnnotationSets", &VERTEX_NOTES),
]);
static GROUP: Struct = Struct(&[n(Int32, "MaterialIndex"), n(Int32, "TriFirst"), n(Int32, "TriCount")]);
static TRI_NOTES: Struct = Struct(&[
    n(Text, "Name"),
    n(FreeList, "TriAnnotations"),
    n(Int32, "IndicesMapFromTriToAnnotation"),
    r(List, "TriAnnotationIndices", &INT32),
]);
static TOPOLOGY: Struct = Struct(&[
    r(List, "Groups", &GROUP),
    r(List, "Indices", &INT32),
    r(List, "Indices16", &INT16),
    r(List, "VertexToVertexMap", &INT32),
    r(List, "VertexToTriangleMap", &INT32),
    r(List, "SideToNeighborMap", &INT32),
    r(List, "PolygonIndexStarts", &INT32),
    r(List, "PolygonIndices", &INT32),
    r(List, "BonesForTriangle", &INT32),
    r(List, "TriangleToBoneIndices", &INT32),
    r(List, "TriAnnotationSets", &TRI_NOTES),
]);
static MORPH: Struct =
    Struct(&[n(Text, "ScalarName"), r(Ref, "VertexData", &VERTEX_DATA), n(Int32, "DataIsDeltas")]);
static MATERIAL_BINDING: Struct = Struct(&[r(Ref, "Material", &MATERIAL)]);
static BONE_BINDING: Struct = Struct(&[
    n(Text, "BoneName"),
    w(Real32, "OBBMin", 3),
    w(Real32, "OBBMax", 3),
    r(List, "TriangleIndices", &INT32),
]);
static MESH: Struct = Struct(&[
    n(Text, "Name"),
    r(Ref, "PrimaryVertexData", &VERTEX_DATA),
    r(List, "MorphTargets", &MORPH),
    r(Ref, "PrimaryTopology", &TOPOLOGY),
    r(List, "MaterialBindings", &MATERIAL_BINDING),
    r(List, "BoneBindings", &BONE_BINDING),
    EXTENDED,
]);
static MESH_BINDING: Struct = Struct(&[r(Ref, "Mesh", &MESH)]);
static MODEL: Struct = Struct(&[
    n(Text, "Name"),
    r(Ref, "Skeleton", &SKELETON),
    n(Trs, "InitialPlacement"),
    r(List, "MeshBindings", &MESH_BINDING),
    EXTENDED,
]);
static CURVE: Struct = Struct(&[n(Variant, "CurveData")]);
static VECTOR_TRACK: Struct = Struct(&[
    n(Text, "Name"),
    n(UInt32, "TrackKey"),
    n(Int32, "Dimension"),
    r(Inline, "ValueCurve", &CURVE),
]);
static TRACK: Struct = Struct(&[
    n(Text, "Name"),
    n(Int32, "Flags"),
    r(Inline, "OrientationCurve", &CURVE),
    r(Inline, "PositionCurve", &CURVE),
    r(Inline, "ScaleShearCurve", &CURVE),
]);
static TEXT_ENTRY: Struct = Struct(&[n(Real32, "TimeStamp"), n(Text, "Text")]);
static TEXT_TRACK: Struct = Struct(&[n(Text, "Name"), r(List, "Entries", &TEXT_ENTRY)]);
static PERIODIC: Struct = Struct(&[
    n(Real32, "Radius"),
    n(Real32, "dAngle"),
    n(Real32, "dZ"),
    w(Real32, "BasisX", 3),
    w(Real32, "BasisY", 3),
    w(Real32, "Axis", 3),
]);
static TRACK_GROUP: Struct = Struct(&[
    n(Text, "Name"),
    r(List, "VectorTracks", &VECTOR_TRACK),
    r(List, "TransformTracks", &TRACK),
    r(List, "TransformLODErrors", &REAL32),
    r(List, "TextTracks", &TEXT_TRACK),
    n(Trs, "InitialPlacement"),
    n(Int32, "AccumulationFlags"),
    w(Real32, "LoopTranslation", 3),
    r(Ref, "PeriodicLoop", &PERIODIC),
    EXTENDED,
]);
static ANIMATION: Struct = Struct(&[
    n(Text, "Name"),
    n(Real32, "Duration"),
    n(Real32, "TimeStep"),
    n(Real32, "Oversampling"),
    r(Refs, "TrackGroups", &TRACK_GROUP),
    n(Int32, "DefaultLoopCount"),
    n(Int32, "Flags"),
    EXTENDED,
]);
static FILE_INFO: Struct = Struct(&[
    r(Ref, "ArtToolInfo", &ART_TOOL),
    r(Ref, "ExporterInfo", &EXPORTER),
    n(Text, "FromFileName"),
    r(Refs, "Textures", &TEXTURE_T),
    r(Refs, "Materials", &MATERIAL),
    r(Refs, "Skeletons", &SKELETON),
    r(Refs, "VertexDatas", &VERTEX_DATA),
    r(Refs, "TriTopologies", &TOPOLOGY),
    r(Refs, "Meshes", &MESH),
    r(Refs, "Models", &MODEL),
    r(Refs, "TrackGroups", &TRACK_GROUP),
    r(Refs, "Animations", &ANIMATION),
    EXTENDED,
]);

static HEAD: Struct = Struct(&[n(UInt8, "Format"), n(UInt8, "Degree")]);
static CURVE_KEYS: Struct = Struct(&[
    r(Inline, "CurveDataHeader_DaKeyframes32f", &HEAD),
    n(Int16, "Dimension"),
    r(List, "Controls", &REAL32),
]);
static CURVE_SPLINE: Struct = Struct(&[
    r(Inline, "CurveDataHeader_DaK32fC32f", &HEAD),
    n(Int16, "Padding"),
    r(List, "Knots", &REAL32),
    r(List, "Controls", &REAL32),
]);
static CURVE_NEUTRAL: Struct =
    Struct(&[r(Inline, "CurveDataHeader_DaIdentity", &HEAD), n(Int16, "Dimension")]);
static CURVE_CONST: Struct = Struct(&[
    r(Inline, "CurveDataHeader_DaConstant32f", &HEAD),
    n(Int16, "Padding"),
    r(List, "Controls", &REAL32),
]);
static CURVE_CONST3: Struct = Struct(&[
    r(Inline, "CurveDataHeader_D3Constant32f", &HEAD),
    n(Int16, "Padding"),
    w(Real32, "Controls", 3),
]);
static CURVE_CONST4: Struct = Struct(&[
    r(Inline, "CurveDataHeader_D4Constant32f", &HEAD),
    n(Int16, "Padding"),
    w(Real32, "Controls", 4),
]);

// ---- Ausgabe -------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Many(usize, Option<Loc>);

/// Ein Feldinhalt; die Reihenfolge muss der Typbeschreibung entsprechen.
enum V<'a> {
    I(i64),
    F(&'a [f32]),
    S(&'a str),
    P(Option<Loc>),
    L(Many),
    Free(Option<(Loc, Loc)>),
    FreeL(Loc, Many),
    T(&'a Transform),
    In(Vec<V<'a>>),
}

#[derive(Default)]
struct Buffer {
    data: Vec<u8>,
    fixups: Vec<(u32, Loc)>,
    /// Stellen mit gemischten Zahlenbreiten: (Anzahl, Versatz, Typ).
    mixed: Vec<(u32, u32, Loc)>,
}

struct Writer {
    out: Vec<Buffer>,
    strings: HashMap<String, Loc>,
    types: HashMap<*const Struct, Loc>,
}

impl Writer {
    fn new() -> Self {
        Self {
            out: (0..=SECTIONS).map(|_| Buffer::default()).collect(),
            strings: HashMap::new(),
            types: HashMap::new(),
        }
    }

    fn here(&self, section: usize) -> Loc {
        Loc { section: section as u32, offset: self.out[section].data.len() as u32 }
    }

    fn word(&mut self, section: usize, v: u32) {
        self.out[section].data.extend(v.to_le_bytes());
    }

    fn pointer(&mut self, section: usize, to: Option<Loc>) {
        if let Some(to) = to {
            let from = self.here(section).offset;
            self.out[section].fixups.push((from, to));
        }
        self.word(section, 0);
    }

    fn string(&mut self, s: &str) -> Loc {
        if let Some(l) = self.strings.get(s) {
            return *l;
        }
        let at = self.here(STRINGS);
        self.out[STRINGS].data.extend(s.bytes().filter(|b| *b != 0));
        self.out[STRINGS].data.push(0);
        self.strings.insert(s.to_owned(), at);
        at
    }

    /// Legt die Beschreibung eines Typs (und alles, worauf er verweist) ab.
    fn type_of(&mut self, def: Def) -> Loc {
        if let Some(l) = self.types.get(&(def as *const _)) {
            return *l;
        }
        let list: Vec<_> = def.0.iter().map(|e| (e.0, e.1, e.2, e.3)).collect();
        // Platz zuerst vergeben, damit Kreisverweise (Material → Material) gehen.
        let at = self.here(TYPES);
        self.types.insert(def, at);
        self.out[TYPES].data.resize(at.offset as usize + (list.len() + 1) * 32, 0);
        for (i, (kind, name, to, width)) in list.into_iter().enumerate() {
            let to = to.map(|t| self.type_of(t));
            self.type_entry(at.plus(i * 32), kind, name, to, width);
        }
        at
    }

    fn type_entry(&mut self, at: Loc, kind: Kind, name: &str, to: Option<Loc>, width: u32) {
        let name = self.string(name);
        let b = &mut self.out[TYPES];
        let p = at.offset as usize;
        b.data[p..p + 4].copy_from_slice(&kind.code().to_le_bytes());
        b.data[p + 12..p + 16].copy_from_slice(&width.to_le_bytes());
        b.fixups.push((at.offset + 4, name));
        if let Some(to) = to {
            b.fixups.push((at.offset + 8, to));
        }
    }

    fn put(&mut self, section: usize, def: Def, values: Vec<V>) {
        assert_eq!(def.0.len(), values.len(), "Feldzahl passt nicht zur Beschreibung");
        for (e, v) in def.0.iter().zip(values) {
            match (e.0, v) {
                (Kind::Int32 | Kind::UInt32, V::I(x)) => self.word(section, x as u32),
                (Kind::Int16, V::I(x)) => self.out[section].data.extend((x as i16).to_le_bytes()),
                (Kind::UInt8, V::I(x)) => self.out[section].data.push(x as u8),
                (Kind::Int32, V::In(list)) => {
                    assert_eq!(list.len(), e.3 as usize);
                    for x in list {
                        let V::I(x) = x else { unreachable!() };
                        self.word(section, x as u32);
                    }
                }
                (Kind::Real32, V::F(x)) => {
                    assert_eq!(x.len(), e.3.max(1) as usize, "{}", e.1);
                    x.iter().for_each(|x| self.word(section, x.to_bits()));
                }
                (Kind::String, V::S(s)) => {
                    let to = self.string(s);
                    self.pointer(section, Some(to));
                }
                (Kind::Reference, V::P(to)) => self.pointer(section, to),
                (Kind::ReferenceToArray | Kind::ArrayOfReferences, V::L(m)) => {
                    self.word(section, m.0 as u32);
                    self.pointer(section, m.1);
                }
                (Kind::Variant, V::Free(x)) => {
                    self.pointer(section, x.map(|x| x.0));
                    self.pointer(section, x.map(|x| x.1));
                }
                (Kind::ReferenceToVariantArray, V::FreeL(ty, m)) => {
                    self.pointer(section, Some(ty));
                    self.word(section, m.0 as u32);
                    self.pointer(section, m.1);
                }
                (Kind::Transform, V::T(t)) => {
                    let (has_p, has_r) = (t.position != Vec3::ZERO, t.rotation != glam::Quat::IDENTITY);
                    let has_s = t.scale != glam::Mat3::IDENTITY;
                    self.word(section, has_p as u32 | (has_r as u32) << 1 | (has_s as u32) << 2);
                    let s = t.scale.transpose().to_cols_array();
                    for x in t.position.to_array().iter().chain(&t.rotation.to_array()).chain(&s) {
                        self.word(section, x.to_bits());
                    }
                }
                (Kind::Inline, V::In(inner)) => self.put(section, e.2.unwrap(), inner),
                _ => panic!("Feld {} passt nicht zur Beschreibung", e.1),
            }
        }
    }

    fn one(&mut self, def: Def, values: Vec<V>) -> Loc {
        let at = self.here(MAIN);
        self.put(MAIN, def, values);
        at
    }

    fn many<'a>(&mut self, def: Def, items: impl IntoIterator<Item = Vec<V<'a>>>) -> Many {
        let at = self.here(MAIN);
        let mut count = 0;
        for i in items {
            self.put(MAIN, def, i);
            count += 1;
        }
        Many(count, (count > 0).then_some(at))
    }

    fn refs(&mut self, list: &[Loc]) -> Many {
        let at = self.here(MAIN);
        list.iter().for_each(|l| self.pointer(MAIN, Some(*l)));
        Many(list.len(), (!list.is_empty()).then_some(at))
    }

    fn words(&mut self, section: usize, list: impl Iterator<Item = u32>) -> Many {
        let at = self.here(section);
        let mut count = 0;
        for v in list {
            self.word(section, v);
            count += 1;
        }
        Many(count, (count > 0).then_some(at))
    }

    fn floats(&mut self, list: &[f32]) -> Many {
        self.words(MAIN, list.iter().map(|v| v.to_bits()))
    }

    // ---- Inhalt ----------------------------------------------------------------

    fn curve(&mut self, c: &Curve, dim: usize) -> Option<(Loc, Loc)> {
        let head = |format: i64, degree: usize| V::In(vec![V::I(format), V::I(degree as i64)]);
        let (def, at): (Def, Loc) = match c {
            Curve::Identity => (&CURVE_NEUTRAL, self.one(&CURVE_NEUTRAL, vec![head(2, 0), V::I(dim as i64)])),
            Curve::Constant(v) if v.len() == 3 => {
                (&CURVE_CONST3, self.one(&CURVE_CONST3, vec![head(4, 0), V::I(0), V::F(v)]))
            }
            Curve::Constant(v) if v.len() == 4 => {
                (&CURVE_CONST4, self.one(&CURVE_CONST4, vec![head(5, 0), V::I(0), V::F(v)]))
            }
            Curve::Constant(v) => {
                let list = self.floats(v);
                (&CURVE_CONST, self.one(&CURVE_CONST, vec![head(3, 0), V::I(0), V::L(list)]))
            }
            Curve::Keyframes { dim, controls } => {
                let list = self.floats(controls);
                (&CURVE_KEYS, self.one(&CURVE_KEYS, vec![head(0, 0), V::I(*dim as i64), V::L(list)]))
            }
            Curve::Spline { degree, knots, controls, .. } => {
                let k = self.floats(knots);
                let v = self.floats(controls);
                (&CURVE_SPLINE, self.one(&CURVE_SPLINE, vec![head(1, *degree), V::I(0), V::L(k), V::L(v)]))
            }
        };
        let ty = self.type_of(def);
        self.out[MAIN].mixed.push((1, at.offset, ty));
        Some((ty, at))
    }

    fn vertices(&mut self, mesh: &Mesh) -> Loc {
        // (Name in der Beschreibung, Anzeigename, Zahlenart, Anzahl)
        let mut layout: Vec<(String, String, Kind, u32)> =
            vec![("Position".into(), "Position".into(), Real32, 3)];
        let count = mesh.positions.len();
        let skinned = mesh.weights.len() == count && !mesh.is_rigid();
        let wide = mesh.bone_names.len() > 256;
        if skinned {
            layout.push(("BoneWeights".into(), "BoneWeights".into(), NormalUInt8, 4));
            layout.push(("BoneIndices".into(), "BoneIndices".into(), if wide { UInt16 } else { UInt8 }, 4));
        }
        let normals = mesh.normals.len() == count;
        if normals {
            layout.push(("Normal".into(), "Normal".into(), Real32, 3));
        }
        let colors = mesh.colors.len() == count;
        if colors {
            layout.push(("DiffuseColor0".into(), "DiffuseColor0".into(), NormalUInt8, 4));
        }
        let uvs: Vec<_> = mesh.uvs.iter().filter(|u| u.len() == count).collect();
        for i in 0..uvs.len() {
            layout.push((format!("TextureCoordinates{i}"), format!("map{}", i + 1), Real32, 2));
        }

        let ty = self.here(TYPES);
        self.out[TYPES].data.resize(ty.offset as usize + (layout.len() + 1) * 32, 0);
        for (i, (name, _, kind, width)) in layout.iter().enumerate() {
            self.type_entry(ty.plus(i * 32), *kind, name, None, *width);
        }

        let section = if skinned { SKINNED_VERTEX } else { RIGID_VERTEX };
        let at = self.here(section);
        let out = &mut self.out[section];
        let data = &mut out.data;
        let floats = |data: &mut Vec<u8>, v: &[f32]| v.iter().for_each(|x| data.extend(x.to_le_bytes()));
        for v in 0..count {
            floats(data, &mesh.positions[v].to_array());
            if skinned {
                let (w, j) = whole_weights(mesh.weights[v], mesh.joints[v]);
                data.extend(w);
                j.iter().for_each(|j| {
                    if wide { data.extend(j.to_le_bytes()) } else { data.push(*j as u8) }
                });
            }
            if normals {
                floats(data, &mesh.normals[v].to_array());
            }
            if colors {
                data.extend(mesh.colors[v].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
            }
            uvs.iter().for_each(|u| floats(data, &u[v]));
        }
        if skinned || colors {
            out.mixed.push((count as u32, at.offset, ty));
        }
        let names = self.many(&STRING, layout.iter().map(|l| vec![V::S(&l.1)]));
        let list = Many(count, (count > 0).then_some(at));
        self.one(&VERTEX_DATA, vec![V::FreeL(ty, list), V::L(names), V::L(Many(0, None))])
    }

    fn topology(&mut self, mesh: &Mesh) -> Loc {
        let none = || V::L(Many(0, None));
        let groups = self.many(
            &GROUP,
            mesh.groups.iter().map(|g| vec![V::I(g.material as i64), V::I(g.first as i64), V::I(g.count as i64)]),
        );
        let section = if mesh.is_rigid() { RIGID_INDEX } else { SKINNED_INDEX };
        let indices = self.words(section, mesh.triangles.iter().flatten().copied());
        let mut v = vec![V::L(groups), V::L(indices)];
        v.extend((0..9).map(|_| none()));
        self.one(&TOPOLOGY, v)
    }

    fn skeleton(&mut self, k: &Skeleton, reach: &[f32]) -> Loc {
        let bones = self.many(
            &BONE,
            k.bones.iter().zip(reach).map(|(b, reach)| {
                vec![
                    V::S(&b.name),
                    V::I(b.parent.map_or(-1, |p| p as i64)),
                    V::T(&b.local),
                    V::F(b.inverse_world.as_ref()),
                    V::F(std::slice::from_ref(reach)),
                    V::Free(None),
                ]
            }),
        );
        self.one(&SKELETON, vec![V::S(&k.name), V::L(bones), V::I(1), V::Free(None)])
    }

    fn track_group(&mut self, g: &TrackGroup) -> Loc {
        // Die Bibliothek sucht Spuren per Halbierung: Namen byteweise sortiert.
        let mut order: Vec<_> = g.tracks.iter().collect();
        order.sort_by(|a, b| a.name.cmp(&b.name));
        let curves: Vec<_> = order
            .iter()
            .map(|t| [self.curve(&t.rotation, 4), self.curve(&t.position, 3), self.curve(&t.scale, 9)])
            .collect();
        let inline = |c| V::In(vec![V::Free(c)]);
        let tracks = self.many(
            &TRACK,
            order
                .iter()
                .zip(curves)
                .map(|(t, [q, p, s])| vec![V::S(&t.name), V::I(0), inline(q), inline(p), inline(s)]),
        );
        let mut order: Vec<_> = g.vectors.iter().collect();
        order.sort_by(|a, b| a.name.cmp(&b.name));
        let curves: Vec<_> = order.iter().map(|t| self.curve(&t.curve, t.dimension)).collect();
        let vectors = self.many(
            &VECTOR_TRACK,
            order.iter().zip(curves).map(|(t, c)| vec![V::S(&t.name), V::I(0), V::I(t.dimension as i64), inline(c)]),
        );
        let mut texts: Vec<(&str, Vec<(f32, &str)>)> = Vec::new();
        for (name, time, text) in &g.texts {
            match texts.iter_mut().find(|t| t.0 == name) {
                Some(t) => t.1.push((*time, text)),
                None => texts.push((name, vec![(*time, text)])),
            }
        }
        let entries: Vec<_> = texts
            .iter()
            .map(|(_, list)| {
                self.many(&TEXT_ENTRY, list.iter().map(|(t, s)| vec![V::F(std::slice::from_ref(t)), V::S(s)]))
            })
            .collect();
        let texts =
            self.many(&TEXT_TRACK, texts.iter().zip(entries).map(|((name, _), e)| vec![V::S(name), V::L(e)]));
        self.one(
            &TRACK_GROUP,
            vec![
                V::S(&g.name),
                V::L(vectors),
                V::L(tracks),
                V::L(Many(0, None)),
                V::L(texts),
                V::T(&Transform::IDENTITY),
                V::I((g.flags | 2) as i64),
                V::F(&g.loop_translation.to_array()),
                V::P(None),
                V::Free(None),
            ],
        )
    }

    fn scene(&mut self, s: &Scene) -> (Loc, Loc) {
        let root_type = self.type_of(&FILE_INFO);
        // Das Wurzelobjekt steht wie bei den Originaldateien ganz vorn.
        let root_size = 4 * 3 + 8 * 9 + 8;
        self.out[MAIN].data.resize(root_size, 0);

        let default = Axes { units_per_meter: 1.0, origin: Vec3::ZERO, right: Vec3::X, up: Vec3::Y, back: Vec3::Z };
        let a = s.axes.as_ref().unwrap_or(&default);
        let tool = if s.tool.is_empty() { "GR2 Studio" } else { &s.tool };
        let art = self.one(
            &ART_TOOL,
            vec![
                V::S(tool),
                V::I(1),
                V::I(0),
                V::I(32),
                V::F(&[a.units_per_meter]),
                V::F(&a.origin.to_array()),
                V::F(&a.right.to_array()),
                V::F(&a.up.to_array()),
                V::F(&a.back.to_array()),
                V::Free(None),
            ],
        );
        let exporter = self
            .one(&EXPORTER, vec![V::S("GR2 Studio"), V::I(1), V::I(0), V::I(0), V::I(0), V::Free(None)]);

        let mut textures = Vec::new();
        for t in &s.textures {
            let pixels = if t.file.is_none() && t.rgba.len() == t.width * t.height * 4 { &t.rgba[..] } else { &[] };
            let at = self.here(TEXTURE);
            self.out[TEXTURE].data.extend(pixels);
            let bytes = Many(pixels.len(), (!pixels.is_empty()).then_some(at));
            let images = if pixels.is_empty() {
                Many(0, None)
            } else {
                let mips = self.many(&MIP, [vec![V::I(t.width as i64 * 4), V::L(bytes)]]);
                self.many(&IMAGE, [vec![V::L(mips)]])
            };
            let four = |v: [i64; 4]| V::In(v.map(V::I).into());
            textures.push(self.one(
                &TEXTURE_T,
                vec![
                    V::S(&t.name),
                    V::I(0),
                    V::I(t.width as i64),
                    V::I(t.height as i64),
                    V::I(1),
                    V::I(0),
                    V::In(vec![V::I(4), four([0, 8, 16, 24]), four([8, 8, 8, 8])]),
                    V::L(images),
                    V::Free(None),
                ],
            ));
        }

        // Je Material ein Eintrag; das Bild hängt als eigenes Material am
        // Kanal „Diffuse Color“, wie es Exporter üblicherweise ablegen.
        let mut materials = Vec::new();
        let mut maps = Vec::new();
        for m in &s.materials {
            let mut list = Many(0, None);
            if let Some(t) = m.texture.and_then(|i| textures.get(i)) {
                let name = format!("{} Bild", m.name);
                let map =
                    self.one(&MATERIAL, vec![V::S(&name), V::L(Many(0, None)), V::P(Some(*t)), V::Free(None)]);
                maps.push(map);
                list = self.many(&MAP, [vec![V::S("Diffuse Color"), V::P(Some(map))]]);
            }
            materials.push(self.one(&MATERIAL, vec![V::S(&m.name), V::L(list), V::P(None), V::Free(None)]));
        }

        let skeletons: Vec<_> = s
            .skeletons
            .iter()
            .enumerate()
            .map(|(i, k)| {
                let reach = bone_reach(s, i);
                self.skeleton(k, &reach)
            })
            .collect();

        let (mut vertices, mut topologies, mut meshes) = (Vec::new(), Vec::new(), Vec::new());
        for m in &s.meshes {
            let v = self.vertices(m);
            let t = self.topology(m);
            vertices.push(v);
            topologies.push(t);
            let mut shapes = Vec::new();
            for shape in &m.morphs {
                let only = Mesh { positions: shape.positions.clone(), ..Default::default() };
                let data = self.vertices(&only);
                vertices.push(data);
                shapes.push(data);
            }
            let morphs = self.many(
                &MORPH,
                m.morphs.iter().zip(shapes).map(|(x, d)| vec![V::S(&x.name), V::P(Some(d)), V::I(x.deltas as i64)]),
            );
            let used = self.many(
                &MATERIAL_BINDING,
                m.materials.iter().map(|i| vec![V::P(i.and_then(|i| materials.get(i).copied()))]),
            );
            let boxes = bone_boxes(m, s);
            let bones = self.many(
                &BONE_BINDING,
                m.bone_names
                    .iter()
                    .zip(&boxes)
                    .map(|(n, (lo, hi))| vec![V::S(n), V::F(lo), V::F(hi), V::L(Many(0, None))]),
            );
            meshes.push(self.one(
                &MESH,
                vec![V::S(&m.name), V::P(Some(v)), V::L(morphs), V::P(Some(t)), V::L(used), V::L(bones), V::Free(None)],
            ));
        }

        let mut models = Vec::new();
        for m in &s.models {
            let list = self.many(
                &MESH_BINDING,
                m.meshes.iter().filter_map(|&i| meshes.get(i)).map(|l| vec![V::P(Some(*l))]),
            );
            let skeleton = m.skeleton.and_then(|i| skeletons.get(i).copied());
            models.push(
                self.one(&MODEL, vec![V::S(&m.name), V::P(skeleton), V::T(&m.placement), V::L(list), V::Free(None)]),
            );
        }

        let groups: Vec<_> = s.groups.iter().map(|g| self.track_group(g)).collect();
        let mut animations = Vec::new();
        for a in &s.animations {
            let used: Vec<_> = a.groups.iter().filter_map(|&i| groups.get(i).copied()).collect();
            let used = self.refs(&used);
            animations.push(self.one(
                &ANIMATION,
                vec![
                    V::S(&a.name),
                    V::F(&[a.duration]),
                    V::F(&[a.time_step]),
                    V::F(&[1.0]),
                    V::L(used),
                    V::I(0),
                    V::I(0),
                    V::Free(None),
                ],
            ));
        }

        let materials: Vec<_> = materials.into_iter().chain(maps).collect();
        let lists: Vec<_> = [&textures, &materials, &skeletons, &vertices, &topologies, &meshes, &models, &groups, &animations]
            .into_iter()
            .map(|l| V::L(self.refs(l)))
            .collect();
        let mut fields = vec![V::P(Some(art)), V::P(Some(exporter)), V::S(&s.source)];
        fields.extend(lists);
        fields.push(V::Free(None));
        // Wurzelobjekt am Ende erzeugen und an den reservierten Platz schieben.
        let at = self.one(&FILE_INFO, fields).offset;
        let b = &mut self.out[MAIN];
        let tail = b.data.split_off(at as usize);
        assert_eq!(tail.len(), root_size);
        b.data[..root_size].copy_from_slice(&tail);
        b.fixups.iter_mut().filter(|f| f.0 >= at).for_each(|f| f.0 -= at);
        (root_type, Loc { section: MAIN as u32, offset: 0 })
    }

    fn finish(mut self, root_type: Loc, root: Loc) -> Vec<u8> {
        let strings = self.out.pop().unwrap();
        let base = self.out[MAIN].data.len() as u32;
        self.out[MAIN].data.extend(strings.data);
        for b in &mut self.out {
            for (_, to) in &mut b.fixups {
                if to.section as usize == STRINGS {
                    *to = Loc { section: MAIN as u32, offset: to.offset + base };
                }
            }
            b.fixups.sort_by_key(|f| f.0);
        }

        let mut body: Vec<u8> = Vec::new();
        let word = |body: &mut Vec<u8>, v: u32| body.extend(v.to_le_bytes());
        let align = |body: &mut Vec<u8>| body.resize(body.len().next_multiple_of(4), 0);
        let mut table = Vec::new();
        for (i, b) in self.out.iter().enumerate() {
            let size = b.data.len() as u32;
            // Ab hier folgen nur noch 16- bzw. 8-Bit-Werte.
            let small = match i {
                MAIN => base,
                TEXTURE => 0,
                _ => size,
            };
            table.push([0, (HEADER + body.len()) as u32, size, size, 4, small, small, 0, 0, 0, 0]);
            body.extend(&b.data);
            align(&mut body);
        }
        for (b, t) in self.out.iter().zip(&mut table) {
            (t[7], t[8]) = ((HEADER + body.len()) as u32, b.fixups.len() as u32);
            for (from, to) in &b.fixups {
                [*from, to.section, to.offset].iter().for_each(|v| word(&mut body, *v));
            }
        }
        for (b, t) in self.out.iter().zip(&mut table) {
            (t[9], t[10]) = ((HEADER + body.len()) as u32, b.mixed.len() as u32);
            for (count, at, ty) in &b.mixed {
                [*count, *at, ty.section, ty.offset].iter().for_each(|v| word(&mut body, *v));
            }
        }

        let mut checked: Vec<u8> = table.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        checked.extend(body);
        let mut file = MAGIC_LE32.to_vec();
        [HEADER as u32, 0, 0, 0].iter().for_each(|v| word(&mut file, *v));
        let total = (32 + 72 + checked.len()) as u32;
        for v in [7, total, crc32(&checked), 72, SECTIONS as u32] {
            word(&mut file, v);
        }
        for v in [root_type.section, root_type.offset, root.section, root.offset, TAG] {
            word(&mut file, v);
        }
        file.resize(32 + 72, 0);
        file.extend(checked);
        file
    }
}

/// Bringt Gewichte auf Bytes mit der Summe 255; Unbenutztes zeigt auf Knochen 0.
fn whole_weights(w: [f32; 4], j: [u16; 4]) -> ([u8; 4], [u16; 4]) {
    let sum: f32 = w.iter().map(|w| w.max(0.0)).sum();
    if sum <= 0.0 {
        return ([255, 0, 0, 0], j);
    }
    let mut out = w.map(|w| (w.max(0.0) / sum * 255.0).round() as i32);
    let top = (0..4).max_by_key(|&i| out[i]).unwrap();
    out[top] += 255 - out.iter().sum::<i32>();
    (out.map(|v| v as u8), std::array::from_fn(|i| if out[i] == 0 { 0 } else { j[i] }))
}

/// Umgebender Quader je gebundenem Knochen, in dessen eigenem Raum.
fn bone_boxes(m: &Mesh, s: &Scene) -> Vec<([f32; 3], [f32; 3])> {
    let index = s.meshes.iter().position(|x| std::ptr::eq(x, m));
    let skeleton = s
        .models
        .iter()
        .find(|k| index.is_some_and(|i| k.meshes.contains(&i)))
        .and_then(|k| s.skeletons.get(k.skeleton?));
    let bound = skeleton.map(|k| pose::bind(m, k)).unwrap_or_default();
    let mut boxes = vec![(Vec3::MAX, Vec3::MIN); m.bone_names.len()];
    let mut grow = |bone: usize, p: Vec3| {
        if let Some(b) = boxes.get_mut(bone) {
            let inverse = skeleton.zip(bound.get(bone).copied().flatten()).map(|(k, i)| k.bones[i].inverse_world);
            let p = inverse.map_or(p, |m| m.transform_point3(p));
            *b = (b.0.min(p), b.1.max(p));
        }
    };
    for (v, &p) in m.positions.iter().enumerate() {
        if m.is_rigid() {
            grow(0, p);
        } else {
            (0..4).filter(|&i| m.weights[v][i] > 0.0).for_each(|i| grow(m.joints[v][i] as usize, p));
        }
    }
    let empty = |b: &(Vec3, Vec3)| b.0.x > b.1.x;
    boxes.iter().map(|b| if empty(b) { ([0.0; 3], [0.0; 3]) } else { (b.0.to_array(), b.1.to_array()) }).collect()
}

/// Fehlermaß fürs Weglassen ferner Knochen: Abstand des Knochens zum am
/// weitesten entfernten Punkt, den er selbst oder ein Nachfahre bewegt.
fn bone_reach(s: &Scene, skeleton: usize) -> Vec<f32> {
    let k = &s.skeletons[skeleton];
    let world: Vec<Vec3> = k.bones.iter().map(|b| b.inverse_world.inverse().w_axis.truncate()).collect();
    let mut reach = vec![0f32; k.bones.len()];
    for m in s.models.iter().filter(|m| m.skeleton == Some(skeleton)).flat_map(|m| &m.meshes) {
        let Some(mesh) = s.meshes.get(*m) else { continue };
        let bound = pose::bind(mesh, k);
        let mut touch = |binding: usize, p: Vec3| {
            let mut bone = bound.get(binding).copied().flatten();
            let mut steps = 0;
            while let (Some(b), true) = (bone, steps < 1024) {
                reach[b] = reach[b].max(p.distance(world[b]));
                bone = k.bones[b].parent;
                steps += 1;
            }
        };
        for (v, &p) in mesh.positions.iter().enumerate() {
            if mesh.is_rigid() {
                touch(0, p);
            } else {
                (0..4).filter(|&i| mesh.weights[v][i] > 0.0).for_each(|i| touch(mesh.joints[v][i] as usize, p));
            }
        }
    }
    reach.iter().map(|r| if r.is_finite() { *r } else { 0.0 }).collect()
}

pub fn write(scene: &Scene) -> Vec<u8> {
    let mut w = Writer::new();
    let (root_type, root) = w.scene(scene);
    w.finish(root_type, root)
}
