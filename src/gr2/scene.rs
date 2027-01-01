//! Der Inhalt einer GR2-Datei in leicht nutzbarer Form.

use super::container::{Field, GrFile, Kind, Loc, Obj};
use super::curve::Curve;
use super::texture::Texture;
use glam::{Mat3, Mat4, Quat, Vec3};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub position: Vec3,
    pub rotation: Quat,
    /// Skalierung und Scherung als 3×3-Matrix.
    pub scale: Mat3,
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform {
    pub const IDENTITY: Self = Self { position: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Mat3::IDENTITY };

    /// 17 Werte: Kennzeichen, Position, Drehung (x y z w), 3×3 zeilenweise.
    fn from_numbers(v: &[f64]) -> Self {
        if v.len() != 17 {
            return Self::IDENTITY;
        }
        let f = |i: usize| v[i] as f32;
        let flags = v[0] as u32;
        let mut t = Self::IDENTITY;
        if flags & 1 != 0 {
            t.position = Vec3::new(f(1), f(2), f(3));
        }
        if flags & 2 != 0 {
            t.rotation = Quat::from_xyzw(f(4), f(5), f(6), f(7));
        }
        if flags & 4 != 0 {
            t.scale = Mat3::from_cols_array(&std::array::from_fn(|i| f(8 + i))).transpose();
        }
        t
    }

    pub fn matrix(&self) -> Mat4 {
        let m = Mat3::from_quat(self.rotation) * self.scale;
        Mat4::from_translation(self.position) * Mat4::from_mat3(m)
    }
}

#[derive(Clone, Debug)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    pub local: Transform,
    pub inverse_world: Mat4,
}

#[derive(Clone, Default, Debug)]
pub struct Skeleton {
    pub name: String,
    pub bones: Vec<Bone>,
}

#[derive(Clone, Default)]
pub struct Material {
    pub name: String,
    pub texture: Option<usize>,
    /// Name der Bilddatei, falls bekannt.
    pub image_name: String,
}

#[derive(Clone, Debug)]
pub struct Group {
    pub material: usize,
    pub first: usize,
    pub count: usize,
}

#[derive(Clone, Default)]
pub struct MorphTarget {
    pub name: String,
    pub positions: Vec<Vec3>,
    pub deltas: bool,
}

#[derive(Clone, Default)]
pub struct Mesh {
    pub name: String,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<Vec<[f32; 2]>>,
    pub colors: Vec<[f32; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub joints: Vec<[u16; 4]>,
    /// Namen der Knochen, auf die sich `joints` bezieht.
    pub bone_names: Vec<String>,
    pub triangles: Vec<[u32; 3]>,
    pub groups: Vec<Group>,
    /// Verweise auf `Scene::materials`.
    pub materials: Vec<Option<usize>>,
    pub morphs: Vec<MorphTarget>,
}

impl Skeleton {
    pub fn bone(&self, name: &str) -> Option<usize> {
        let find = |same: fn(&str, &str) -> bool| self.bones.iter().position(|b| same(&b.name, name));
        find(|a, b| a == b).or_else(|| find(str::eq_ignore_ascii_case))
    }
}

impl Mesh {
    /// Ein starres Netz hängt an genau einem Knochen.
    pub fn is_rigid(&self) -> bool {
        self.weights.is_empty()
    }
}

#[derive(Clone)]
pub struct Model {
    pub name: String,
    pub skeleton: Option<usize>,
    pub placement: Transform,
    pub meshes: Vec<usize>,
}

#[derive(Clone)]
pub struct Track {
    pub name: String,
    pub rotation: Curve,
    pub position: Curve,
    pub scale: Curve,
}

#[derive(Clone)]
pub struct VectorTrack {
    pub name: String,
    pub dimension: usize,
    pub curve: Curve,
}

#[derive(Clone, Default)]
pub struct TrackGroup {
    pub name: String,
    pub tracks: Vec<Track>,
    pub vectors: Vec<VectorTrack>,
    /// (Spurname, Zeitpunkt, Text)
    pub texts: Vec<(String, f32, String)>,
    /// Startposition der Bewegung. Sie gilt beim Abspielen statt der des Modells.
    pub placement: Transform,
    pub loop_translation: Vec3,
    pub flags: u32,
    index: HashMap<String, usize>,
}

impl TrackGroup {
    pub fn new(
        name: String,
        tracks: Vec<Track>,
        vectors: Vec<VectorTrack>,
        texts: Vec<(String, f32, String)>,
    ) -> Self {
        let mut index = HashMap::new();
        for (i, t) in tracks.iter().enumerate() {
            index.entry(t.name.to_lowercase()).or_insert(i);
        }
        for (i, t) in tracks.iter().enumerate() {
            index.insert(t.name.clone(), i);
        }
        Self { name, tracks, vectors, texts, index, ..Default::default() }
    }

    pub fn track(&self, bone: &str) -> Option<&Track> {
        // Groß- und Kleinschreibung zählt („L_Toe“ und „L_toe“ sind zwei
        // Knochen); erst wenn nichts passt, wird sie ignoriert.
        let found = self.index.get(bone).or_else(|| self.index.get(&bone.to_lowercase()));
        found.map(|&i| &self.tracks[i])
    }
}

#[derive(Clone)]
pub struct Animation {
    pub name: String,
    pub duration: f32,
    pub time_step: f32,
    pub groups: Vec<usize>,
}

#[derive(Clone)]
pub struct Axes {
    pub units_per_meter: f32,
    pub origin: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub back: Vec3,
}

#[derive(Clone, Default)]
pub struct Scene {
    pub source: String,
    pub tool: String,
    pub exporter: String,
    pub axes: Option<Axes>,
    pub textures: Vec<Texture>,
    pub materials: Vec<Material>,
    pub skeletons: Vec<Skeleton>,
    pub meshes: Vec<Mesh>,
    pub models: Vec<Model>,
    pub groups: Vec<TrackGroup>,
    pub animations: Vec<Animation>,
}

/// Letzter Teil eines Pfads, egal mit welchem Trennzeichen.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn vectors(o: &Obj, f: &Field, count: usize, stride: usize) -> Vec<[f32; 4]> {
    let kind = f.member.kind;
    let Some(size) = kind.number_size() else { return Vec::new() };
    let width = f.member.width.min(4);
    (0..count)
        .map(|v| {
            let mut out = [0.0; 4];
            for (i, slot) in out.iter_mut().enumerate().take(width) {
                let at = o.at.plus(v * stride + f.member.at + i * size);
                *slot = o.file.number(kind, at).unwrap_or(0.0) as f32;
            }
            out
        })
        .collect()
}

fn xyz(v: Vec<[f32; 4]>) -> Vec<Vec3> {
    v.into_iter().map(|[x, y, z, _]| Vec3::new(x, y, z)).collect()
}

fn read_vertices(data: &Obj, mesh: &mut Mesh) {
    let Some(field) = data.field("Vertices") else { return };
    let count = field.count();
    let Some(first) = field.objects().into_iter().next() else { return };
    let stride = first.ty.size;
    let available = first.file.sections[first.at.section as usize].data.len();
    let count = count.min(available / stride.max(1));
    for f in first.fields() {
        let name = f.member.name.as_str();
        let all = || vectors(&first, &f, count, stride);
        match name {
            "Position" => mesh.positions = xyz(all()),
            "Normal" => mesh.normals = xyz(all()),
            "BoneWeights" => {
                let scale = if f.member.kind == Kind::UInt8 { 1.0 / 255.0 } else { 1.0 };
                mesh.weights = all().into_iter().map(|w| w.map(|x| x * scale)).collect();
            }
            "BoneIndices" => mesh.joints = all().into_iter().map(|w| w.map(|x| x as u16)).collect(),
            _ if name.starts_with("DiffuseColor") && mesh.colors.is_empty() => {
                let scale = if f.member.kind == Kind::UInt8 { 1.0 / 255.0 } else { 1.0 };
                let opaque = f.member.width < 4;
                mesh.colors = all()
                    .into_iter()
                    .map(|c| {
                        let mut c = c.map(|x| x * scale);
                        if opaque {
                            c[3] = 1.0;
                        }
                        c
                    })
                    .collect();
            }
            _ if name.starts_with("TextureCoordinates") || name.starts_with("MaxChannel") => {
                mesh.uvs.push(all().into_iter().map(|[u, v, ..]| [u, v]).collect());
            }
            _ => {}
        }
    }
    if mesh.joints.len() != mesh.weights.len() {
        mesh.joints.clear();
        mesh.weights.clear();
    }
}

fn read_mesh(o: &Obj, material_at: &HashMap<Loc, usize>) -> Mesh {
    let mut mesh = Mesh { name: o.text("Name"), ..Default::default() };
    if let Some(data) = o.object("PrimaryVertexData") {
        read_vertices(&data, &mut mesh);
    }
    mesh.bone_names = o.list("BoneBindings").iter().map(|b| b.text("BoneName")).collect();
    mesh.materials = o
        .list("MaterialBindings")
        .iter()
        .map(|b| b.field("Material").and_then(|f| f.target()).and_then(|l| material_at.get(&l).copied()))
        .collect();
    if let Some(topo) = o.object("PrimaryTopology") {
        let list = |n: &str| topo.field(n).map(|f| f.number_list()).unwrap_or_default();
        let mut indices = list("Indices");
        if indices.is_empty() {
            // Als int16 abgelegt, gemeint sind 0…65535.
            indices = list("Indices16").into_iter().map(|v| (v as i64 & 0xffff) as f64).collect();
        }
        let limit = mesh.positions.len() as u32;
        mesh.triangles = indices
            .chunks_exact(3)
            .map(|t| [t[0] as u32, t[1] as u32, t[2] as u32])
            .map(|t| if t.iter().all(|&i| i < limit) { t } else { [0; 3] })
            .collect();
        for g in topo.list("Groups") {
            let n = |k: &str| g.int(k).unwrap_or(0).max(0) as usize;
            let first = n("TriFirst").min(mesh.triangles.len());
            let count = n("TriCount").min(mesh.triangles.len() - first);
            mesh.groups.push(Group { material: n("MaterialIndex"), first, count });
        }
    }
    if mesh.groups.is_empty() && !mesh.triangles.is_empty() {
        mesh.groups.push(Group { material: 0, first: 0, count: mesh.triangles.len() });
    }
    for m in o.list("MorphTargets") {
        let mut shape = Mesh::default();
        if let Some(data) = m.object("VertexData") {
            read_vertices(&data, &mut shape);
        }
        if shape.positions.len() == mesh.positions.len() {
            mesh.morphs.push(MorphTarget {
                name: m.text("ScalarName"),
                positions: shape.positions,
                deltas: m.int("DataIsDeltas").unwrap_or(0) != 0,
            });
        }
    }
    mesh
}

fn transform(o: &Obj, name: &str) -> Transform {
    o.field(name).map_or(Transform::IDENTITY, |f| Transform::from_numbers(&f.numbers()))
}

fn read_track_group(o: &Obj) -> TrackGroup {
    let curve = |t: &Obj, n: &str, dim| t.object(n).map_or(Curve::Identity, |c| Curve::read(&c, dim));
    let tracks: Vec<Track> = o
        .list("TransformTracks")
        .iter()
        .map(|t| Track {
            name: t.text("Name"),
            rotation: curve(t, "OrientationCurve", 4),
            position: curve(t, "PositionCurve", 3),
            scale: curve(t, "ScaleShearCurve", 9),
        })
        .collect();
    let vectors = o
        .list("VectorTracks")
        .iter()
        .map(|t| {
            let dimension = t.int("Dimension").unwrap_or(1).clamp(1, 9) as usize;
            VectorTrack { name: t.text("Name"), dimension, curve: curve(t, "ValueCurve", dimension) }
        })
        .collect();
    let mut texts = Vec::new();
    for t in o.list("TextTracks") {
        for e in t.list("Entries") {
            texts.push((t.text("Name"), e.float("TimeStamp").unwrap_or(0.0), e.text("Text")));
        }
    }
    let loop_translation = o.array("LoopTranslation").map_or(Vec3::ZERO, Vec3::from_array);
    let flags = o.int("AccumulationFlags").unwrap_or(0) as u32;
    let placement = transform(o, "InitialPlacement");
    TrackGroup { placement, loop_translation, flags, ..TrackGroup::new(o.text("Name"), tracks, vectors, texts) }
}

impl Scene {
    pub fn open(path: &Path) -> Result<(GrFile, Scene), String> {
        let file = GrFile::open(path)?;
        let scene = Scene::from_file(&file)?;
        Ok((file, scene))
    }

    pub fn from_file(file: &GrFile) -> Result<Scene, String> {
        file.limit_work(true);
        let scene = Self::read(file);
        if file.limit_work(false) {
            return Err("Die Datei ist beschädigt: Ihre Listen sind ineinander verschachtelt.".into());
        }
        scene
    }

    fn read(file: &GrFile) -> Result<Scene, String> {
        let root = file.root()?;
        let mut s = Scene { source: root.text("FromFileName"), ..Default::default() };
        if let Some(t) = root.object("ArtToolInfo") {
            let n = |k: &str| t.int(k).unwrap_or(0);
            s.tool = format!("{} {}.{}", t.text("FromArtToolName"), n("ArtToolMajorRevision"), n("ArtToolMinorRevision"));
            let v = |k: &str, d: Vec3| t.array(k).map_or(d, Vec3::from_array);
            let axes = Axes {
                units_per_meter: t.float("UnitsPerMeter").unwrap_or(1.0),
                origin: v("Origin", Vec3::ZERO),
                right: v("RightVector", Vec3::X),
                up: v("UpVector", Vec3::Y),
                back: v("BackVector", Vec3::Z),
            };
            let basis = Mat3::from_cols(axes.right, axes.up, axes.back);
            if axes.units_per_meter > 0.0 && basis.determinant().abs() > 0.5 {
                s.axes = Some(axes);
            }
        }
        s.exporter = root.object("ExporterInfo").map(|e| e.text("ExporterName")).unwrap_or_default();

        let textures = root.list("Textures");
        let texture_at: HashMap<Loc, usize> = textures.iter().enumerate().map(|(i, t)| (t.at, i)).collect();
        s.textures = textures.iter().map(Texture::read).collect();

        let materials = root.list("Materials");
        let material_at: HashMap<Loc, usize> = materials.iter().enumerate().map(|(i, m)| (m.at, i)).collect();
        s.materials = materials
            .iter()
            .map(|m| {
                let found = find_texture(m, 0);
                Material {
                    name: m.text("Name"),
                    texture: found.as_ref().and_then(|t| texture_at.get(&t.at).copied()),
                    image_name: found.map(|t| t.text("FromFileName")).unwrap_or_default(),
                }
            })
            .collect();

        let skeletons = root.list("Skeletons");
        s.skeletons = skeletons
            .iter()
            .map(|k| {
                let bones = k.list("Bones");
                let count = bones.len() as i64;
                Skeleton {
                    name: k.text("Name"),
                    bones: bones
                        .iter()
                        .enumerate()
                        .map(|(i, b)| Bone {
                            name: b.text("Name"),
                            parent: b
                                .int("ParentIndex")
                                .filter(|p| (0..count).contains(p) && *p != i as i64)
                                .map(|p| p as usize),
                            local: transform(b, "Transform"),
                            inverse_world: b
                                .array::<16>("InverseWorldTransform")
                                .map_or(Mat4::IDENTITY, |m| Mat4::from_cols_array(&m)),
                        })
                        .collect(),
                }
            })
            .collect();

        let meshes = root.list("Meshes");
        s.meshes = meshes.iter().map(|m| read_mesh(m, &material_at)).collect();
        for m in root.list("Models") {
            let skeleton = m.field("Skeleton").and_then(|f| f.target());
            s.models.push(Model {
                name: m.text("Name"),
                skeleton: skeletons.iter().position(|k| Some(k.at) == skeleton),
                placement: transform(&m, "InitialPlacement"),
                meshes: m
                    .list("MeshBindings")
                    .iter()
                    .filter_map(|b| b.field("Mesh")?.target())
                    .filter_map(|at| meshes.iter().position(|k| k.at == at))
                    .collect(),
            });
        }

        let mut group_at: HashMap<Loc, usize> = HashMap::new();
        for g in root.list("TrackGroups") {
            group_at.insert(g.at, s.groups.len());
            s.groups.push(read_track_group(&g));
        }
        for a in root.list("Animations") {
            let mut groups = Vec::new();
            for g in a.list("TrackGroups") {
                let i = *group_at.entry(g.at).or_insert_with(|| {
                    s.groups.push(read_track_group(&g));
                    s.groups.len() - 1
                });
                groups.push(i);
            }
            s.animations.push(Animation {
                name: a.text("Name"),
                duration: a.float("Duration").unwrap_or(0.0).max(0.0),
                time_step: a.float("TimeStep").unwrap_or(1.0 / 30.0),
                groups,
            });
        }
        Ok(s)
    }

    /// Modelle, notfalls aus losen Netzen oder Skeletten gebildet.
    pub fn models_or_loose(&self) -> Vec<Model> {
        if !self.models.is_empty() {
            return self.models.clone();
        }
        if self.meshes.is_empty() && self.skeletons.is_empty() {
            return Vec::new();
        }
        vec![Model {
            name: file_name(&self.source).to_owned(),
            skeleton: (!self.skeletons.is_empty()).then_some(0),
            placement: Transform::IDENTITY,
            meshes: (0..self.meshes.len()).collect(),
        }]
    }

    /// Spurgruppe der Animation, die zu einem Modell gehört: erst nach Namen,
    /// sonst die mit den meisten passenden Knochen.
    pub fn group_for(&self, animation: &Animation, target: &Scene, model: &Model) -> Option<usize> {
        let bones = &target.skeletons.get(model.skeleton?)?.bones;
        let hits = |g: usize| bones.iter().filter(|b| self.groups[g].track(&b.name).is_some()).count();
        let by_name = animation.groups.iter().copied().find(|&g| self.groups[g].name == model.name && hits(g) > 0);
        by_name.or_else(|| animation.groups.iter().copied().max_by_key(|&g| hits(g)).filter(|&g| hits(g) > 0))
    }
}

/// Sucht die Farbtextur eines Materials, auch über verschachtelte Kanäle.
fn find_texture<'a>(m: &Obj<'a>, depth: usize) -> Option<Obj<'a>> {
    if depth > 4 {
        return None;
    }
    if let Some(t) = m.object("Texture") {
        return Some(t);
    }
    let maps = m.list("Maps");
    let color = maps.iter().find(|x| {
        let u = x.text("Usage").to_lowercase();
        u.contains("diffuse") || u.contains("color")
    });
    color.into_iter().chain(&maps).find_map(|x| find_texture(&x.object("Map")?, depth + 1))
}
