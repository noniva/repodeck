use crate::media::check_media_size;
use eframe::glow::{self, HasContext};
use image::imageops::FilterType;
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;

const GLB_MAGIC: u32 = 0x4654_6C67; // "glTF"
const CHUNK_JSON: u32 = 0x4E4F_534A; // "JSON"
const CHUNK_BIN: u32 = 0x004E_4942; // "BIN\0"
const MAX_TEXTURE_DIM: u32 = 2048;

#[derive(Clone, Debug)]
pub struct GlbVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlphaMode {
    Opaque,
    Mask,
    Blend,
}

#[derive(Clone, Debug)]
pub struct GlbMaterial {
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub alpha_mode: AlphaMode,
    pub alpha_cutoff: f32,
    pub double_sided: bool,
    pub base_color_tex: Option<usize>,
    pub metallic_roughness_tex: Option<usize>,
    pub normal_tex: Option<usize>,
    pub emissive_tex: Option<usize>,
}

impl Default for GlbMaterial {
    fn default() -> Self {
        Self {
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 1.0,
            emissive: [0.0, 0.0, 0.0],
            alpha_mode: AlphaMode::Opaque,
            alpha_cutoff: 0.5,
            double_sided: false,
            base_color_tex: None,
            metallic_roughness_tex: None,
            normal_tex: None,
            emissive_tex: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct GlbTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct GlbPrimitive {
    pub vertices: Vec<GlbVertex>,
    pub indices: Vec<u32>,
    pub material: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct GlbMesh {
    pub primitives: Vec<GlbPrimitive>,
}

#[derive(Clone, Debug)]
pub struct GlbNode {
    pub name: String,
    pub children: Vec<usize>,
    pub mesh: Option<usize>,
    /// If present, overrides TRS unless an animation targets this node.
    pub matrix: Option<[f32; 16]>,
    pub translation: [f32; 3],
    pub rotation: [f32; 4], // xyzw
    pub scale: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimPath {
    Translation,
    Rotation,
    Scale,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimInterp {
    Step,
    Linear,
    CubicSpline,
}

#[derive(Clone, Debug)]
pub struct AnimChannel {
    pub node: usize,
    pub path: AnimPath,
    pub interp: AnimInterp,
    pub times: Vec<f32>,
    /// Flattened values: 3 floats per key for T/S, 4 for R (x3 if CubicSpline).
    pub values: Vec<f32>,
}

#[derive(Clone, Debug)]
pub struct GlbAnimation {
    pub name: String,
    pub duration: f32,
    pub channels: Vec<AnimChannel>,
}

#[derive(Clone, Debug)]
pub struct GlbScene {
    pub nodes: Vec<GlbNode>,
    pub roots: Vec<usize>,
    pub meshes: Vec<GlbMesh>,
    pub materials: Vec<GlbMaterial>,
    pub textures: Vec<GlbTexture>,
    pub animations: Vec<GlbAnimation>,
    pub center: [f32; 3],
    pub norm_scale: f32,
    pub vertex_count: usize,
    pub tri_count: usize,
}

impl GlbScene {
    pub fn load_file(path: &Path) -> Result<Self, String> {
        check_media_size(path)?;
        let bytes = std::fs::read(path).map_err(|e| format!("Failed to read GLB: {e}"))?;
        Self::parse(&bytes)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 12 {
            return Err("Invalid GLB: file too small".into());
        }
        let magic = read_u32(bytes, 0)?;
        if magic != GLB_MAGIC {
            return Err("Invalid GLB: bad magic header".into());
        }
        let version = read_u32(bytes, 4)?;
        if version != 2 {
            return Err(format!("Unsupported GLB version: {version} (expected 2)"));
        }
        let total_len = read_u32(bytes, 8)? as usize;
        if total_len > bytes.len() {
            return Err("Truncated GLB file".into());
        }

        let mut json_chunk: Option<&[u8]> = None;
        let mut bin_chunk: &[u8] = &[];
        let mut offset = 12usize;
        while offset + 8 <= total_len {
            let chunk_len = read_u32(bytes, offset)? as usize;
            let chunk_type = read_u32(bytes, offset + 4)?;
            let data_start = offset + 8;
            let data_end = data_start
                .checked_add(chunk_len)
                .ok_or_else(|| "GLB chunk length overflow".to_string())?;
            if data_end > total_len {
                return Err("Truncated GLB chunk".into());
            }
            let chunk = &bytes[data_start..data_end];
            match chunk_type {
                CHUNK_JSON if json_chunk.is_none() => json_chunk = Some(chunk),
                CHUNK_BIN if bin_chunk.is_empty() => bin_chunk = chunk,
                _ => {}
            }
            offset = data_end;
        }

        let json_bytes = json_chunk.ok_or_else(|| "GLB missing JSON chunk".to_string())?;
        let root: Value =
            serde_json::from_slice(json_bytes).map_err(|e| format!("Invalid GLB JSON: {e}"))?;

        if let Some(reqs) = root.get("extensionsRequired").and_then(Value::as_array) {
            for req in reqs.iter().filter_map(Value::as_str) {
                if req == "KHR_draco_mesh_compression" || req == "EXT_meshopt_compression" {
                    return Err(format!(
                        "Unsupported GLB compression extension: {req}. Use Open to view externally."
                    ));
                }
            }
        }

        let buffer_views = root
            .get("bufferViews")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let accessors = root
            .get("accessors")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let accessor_ctx = AccessorCtx {
            bin: bin_chunk,
            views: &buffer_views,
            accessors: &accessors,
        };

        // Decode embedded textures once.
        let images_json = root
            .get("images")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let textures_json = root
            .get("textures")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut decoded_images: Vec<Option<GlbTexture>> = Vec::with_capacity(images_json.len());
        for img_val in &images_json {
            let tex = img_val
                .get("bufferView")
                .and_then(Value::as_u64)
                .and_then(|bv_idx| buffer_views.get(bv_idx as usize))
                .and_then(|bv| slice_buffer_view(bin_chunk, bv).ok())
                .and_then(decode_image_rgba);
            decoded_images.push(tex);
        }
        let mut textures = Vec::new();
        let mut tex_to_decoded: Vec<Option<usize>> = Vec::with_capacity(textures_json.len());
        for tex_val in &textures_json {
            let src = tex_val.get("source").and_then(Value::as_u64).map(|i| i as usize);
            if let Some(Some(img)) = src.and_then(|i| decoded_images.get(i)) {
                let idx = textures.len();
                textures.push(img.clone());
                tex_to_decoded.push(Some(idx));
            } else {
                tex_to_decoded.push(None);
            }
        }
        let map_tex = |obj: Option<&Value>, key: &str| -> Option<usize> {
            let idx = obj?.get(key)?.get("index")?.as_u64()? as usize;
            tex_to_decoded.get(idx).copied().flatten()
        };

        // Parse materials.
        let mut materials = Vec::new();
        if let Some(mats) = root.get("materials").and_then(Value::as_array) {
            for m in mats {
                let pbr = m.get("pbrMetallicRoughness");
                let base_color = pbr
                    .and_then(|p| read_f32_array::<4>(p, "baseColorFactor"))
                    .unwrap_or([1.0, 1.0, 1.0, 1.0]);
                let metallic = pbr
                    .and_then(|p| p.get("metallicFactor"))
                    .and_then(Value::as_f64)
                    .map(|v| v as f32)
                    .unwrap_or(1.0);
                let roughness = pbr
                    .and_then(|p| p.get("roughnessFactor"))
                    .and_then(Value::as_f64)
                    .map(|v| v as f32)
                    .unwrap_or(1.0);
                let emissive = read_f32_array::<3>(m, "emissiveFactor").unwrap_or([0.0, 0.0, 0.0]);
                let alpha_mode = match m.get("alphaMode").and_then(Value::as_str) {
                    Some("MASK") => AlphaMode::Mask,
                    Some("BLEND") => AlphaMode::Blend,
                    _ => AlphaMode::Opaque,
                };
                let alpha_cutoff = m
                    .get("alphaCutoff")
                    .and_then(Value::as_f64)
                    .map(|v| v as f32)
                    .unwrap_or(0.5);
                let double_sided = m
                    .get("doubleSided")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                materials.push(GlbMaterial {
                    base_color,
                    metallic,
                    roughness,
                    emissive,
                    alpha_mode,
                    alpha_cutoff,
                    double_sided,
                    base_color_tex: map_tex(pbr, "baseColorTexture"),
                    metallic_roughness_tex: map_tex(pbr, "metallicRoughnessTexture"),
                    normal_tex: map_tex(Some(m), "normalTexture"),
                    emissive_tex: map_tex(Some(m), "emissiveTexture"),
                });
            }
        }

        // Parse meshes.
        let mut meshes = Vec::new();
        let mut vertex_count = 0usize;
        let mut tri_count = 0usize;
        if let Some(meshes_json) = root.get("meshes").and_then(Value::as_array) {
            for mesh_val in meshes_json {
                let mut primitives = Vec::new();
                if let Some(prims) = mesh_val.get("primitives").and_then(Value::as_array) {
                    for prim in prims {
                        let mode = prim.get("mode").and_then(Value::as_u64).unwrap_or(4);
                        if mode != 4 {
                            continue;
                        }
                        let Some(attrs) = prim.get("attributes") else {
                            continue;
                        };
                        let Some(pos_idx) = attrs
                            .get("POSITION")
                            .and_then(Value::as_u64)
                            .map(|i| i as usize)
                        else {
                            continue;
                        };
                        let positions = accessor_ctx.read_vec3(pos_idx)?;
                        if positions.is_empty() {
                            continue;
                        }
                        let indices = match prim.get("indices").and_then(Value::as_u64) {
                            Some(idx) => accessor_ctx.read_indices(idx as usize)?,
                            None => (0..positions.len() as u32).collect(),
                        };
                        let normals = attrs
                            .get("NORMAL")
                            .and_then(Value::as_u64)
                            .and_then(|i| accessor_ctx.read_vec3(i as usize).ok())
                            .filter(|v| v.len() == positions.len())
                            .unwrap_or_else(|| compute_flat_normals(&positions, &indices));
                        let uvs = attrs
                            .get("TEXCOORD_0")
                            .and_then(Value::as_u64)
                            .and_then(|i| accessor_ctx.read_vec2(i as usize).ok())
                            .filter(|v| v.len() == positions.len())
                            .unwrap_or_else(|| vec![[0.0, 0.0]; positions.len()]);
                        let colors = attrs
                            .get("COLOR_0")
                            .and_then(Value::as_u64)
                            .and_then(|i| accessor_ctx.read_color4(i as usize).ok())
                            .filter(|v| v.len() == positions.len())
                            .unwrap_or_else(|| vec![[1.0, 1.0, 1.0, 1.0]; positions.len()]);

                        let vertices: Vec<GlbVertex> = (0..positions.len())
                            .map(|i| GlbVertex {
                                pos: positions[i],
                                normal: normals[i],
                                uv: uvs[i],
                                color: colors[i],
                            })
                            .collect();
                        vertex_count += vertices.len();
                        tri_count += indices.len() / 3;
                        let material = prim
                            .get("material")
                            .and_then(Value::as_u64)
                            .map(|i| i as usize)
                            .filter(|i| *i < materials.len());
                        primitives.push(GlbPrimitive {
                            vertices,
                            indices,
                            material,
                        });
                    }
                }
                meshes.push(GlbMesh { primitives });
            }
        }

        if vertex_count == 0 {
            return Err("GLB contains no renderable triangle meshes".into());
        }

        // Parse nodes.
        let mut nodes = Vec::new();
        let mut has_parent = HashSet::new();
        if let Some(nodes_json) = root.get("nodes").and_then(Value::as_array) {
            for (idx, n) in nodes_json.iter().enumerate() {
                let name = n
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("Node {idx}"));
                let children: Vec<usize> = n
                    .get("children")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_u64)
                            .map(|c| {
                                let ci = c as usize;
                                has_parent.insert(ci);
                                ci
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let mesh = n
                    .get("mesh")
                    .and_then(Value::as_u64)
                    .map(|i| i as usize)
                    .filter(|i| *i < meshes.len());
                let matrix = read_f32_array::<16>(n, "matrix");
                let translation = read_f32_array::<3>(n, "translation").unwrap_or([0.0, 0.0, 0.0]);
                let rotation = read_f32_array::<4>(n, "rotation").unwrap_or([0.0, 0.0, 0.0, 1.0]);
                let scale = read_f32_array::<3>(n, "scale").unwrap_or([1.0, 1.0, 1.0]);
                nodes.push(GlbNode {
                    name,
                    children,
                    mesh,
                    matrix,
                    translation,
                    rotation,
                    scale,
                });
            }
        }

        // Determine scene roots.
        let roots: Vec<usize> = root
            .get("scene")
            .and_then(Value::as_u64)
            .and_then(|s_idx| root.get("scenes")?.as_array()?.get(s_idx as usize))
            .and_then(|s| s.get("nodes"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_u64)
                    .map(|i| i as usize)
                    .filter(|i| *i < nodes.len())
                    .collect()
            })
            .filter(|v: &Vec<usize>| !v.is_empty())
            .unwrap_or_else(|| {
                (0..nodes.len())
                    .filter(|i| !has_parent.contains(i))
                    .collect()
            });

        // Parse animations.
        let mut animations = Vec::new();
        if let Some(anims) = root.get("animations").and_then(Value::as_array) {
            for (idx, a) in anims.iter().enumerate() {
                let name = a
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("Animation {}", idx + 1));
                let samplers = a
                    .get("samplers")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut channels = Vec::new();
                let mut duration = 0.0f32;
                if let Some(chs) = a.get("channels").and_then(Value::as_array) {
                    for ch in chs {
                        let Some(target) = ch.get("target") else {
                            continue;
                        };
                        let Some(node) = target
                            .get("node")
                            .and_then(Value::as_u64)
                            .map(|i| i as usize)
                            .filter(|i| *i < nodes.len())
                        else {
                            continue;
                        };
                        let path = match target.get("path").and_then(Value::as_str) {
                            Some("translation") => AnimPath::Translation,
                            Some("rotation") => AnimPath::Rotation,
                            Some("scale") => AnimPath::Scale,
                            _ => continue,
                        };
                        let Some(sampler) = ch
                            .get("sampler")
                            .and_then(Value::as_u64)
                            .and_then(|s| samplers.get(s as usize))
                        else {
                            continue;
                        };
                        let interp = match sampler.get("interpolation").and_then(Value::as_str) {
                            Some("STEP") => AnimInterp::Step,
                            Some("CUBICSPLINE") => AnimInterp::CubicSpline,
                            _ => AnimInterp::Linear,
                        };
                        let Some(in_idx) = sampler
                            .get("input")
                            .and_then(Value::as_u64)
                            .map(|i| i as usize)
                        else {
                            continue;
                        };
                        let Some(out_idx) = sampler
                            .get("output")
                            .and_then(Value::as_u64)
                            .map(|i| i as usize)
                        else {
                            continue;
                        };
                        let Ok(times) = accessor_ctx.read_f32_flat(in_idx) else {
                            continue;
                        };
                        let Ok(values) = accessor_ctx.read_f32_flat(out_idx) else {
                            continue;
                        };
                        if times.is_empty() {
                            continue;
                        }
                        duration = duration.max(*times.last().unwrap_or(&0.0));
                        channels.push(AnimChannel {
                            node,
                            path,
                            interp,
                            times,
                            values,
                        });
                    }
                }
                if !channels.is_empty() {
                    animations.push(GlbAnimation {
                        name,
                        duration,
                        channels,
                    });
                }
            }
        }

        let mut scene = Self {
            nodes,
            roots,
            meshes,
            materials,
            textures,
            animations,
            center: [0.0, 0.0, 0.0],
            norm_scale: 1.0,
            vertex_count,
            tri_count,
        };
        let (center, norm_scale) = scene.compute_bounds();
        scene.center = center;
        scene.norm_scale = norm_scale;
        Ok(scene)
    }

    fn compute_bounds(&self) -> ([f32; 3], f32) {
        let mats = self.world_matrices(None, 0.0);
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        let mut any = false;
        for (idx, node) in self.nodes.iter().enumerate() {
            let Some(mesh_idx) = node.mesh else { continue };
            let m = mats[idx];
            for prim in &self.meshes[mesh_idx].primitives {
                for v in &prim.vertices {
                    let p = mat4_mul_point(&m, v.pos);
                    for k in 0..3 {
                        min[k] = min[k].min(p[k]);
                        max[k] = max[k].max(p[k]);
                    }
                    any = true;
                }
            }
        }
        if !any {
            return ([0.0, 0.0, 0.0], 1.0);
        }
        let center = [
            (min[0] + max[0]) * 0.5,
            (min[1] + max[1]) * 0.5,
            (min[2] + max[2]) * 0.5,
        ];
        let span = (max[0] - min[0])
            .max(max[1] - min[1])
            .max(max[2] - min[2])
            .max(1e-5);
        (center, 2.0 / span)
    }

    pub fn world_matrices(&self, anim_idx: Option<usize>, time: f32) -> Vec<[f32; 16]> {
        let mut translations: Vec<[f32; 3]> = self.nodes.iter().map(|n| n.translation).collect();
        let mut rotations: Vec<[f32; 4]> = self.nodes.iter().map(|n| n.rotation).collect();
        let mut scales: Vec<[f32; 3]> = self.nodes.iter().map(|n| n.scale).collect();
        let mut animated = vec![false; self.nodes.len()];

        if let Some(anim) = anim_idx.and_then(|i| self.animations.get(i)) {
            let t = if anim.duration > 1e-6 {
                time.rem_euclid(anim.duration)
            } else {
                0.0
            };
            for ch in &anim.channels {
                animated[ch.node] = true;
                match ch.path {
                    AnimPath::Translation => {
                        if let Some(v) = sample_vec3(ch, t) {
                            translations[ch.node] = v;
                        }
                    }
                    AnimPath::Scale => {
                        if let Some(v) = sample_vec3(ch, t) {
                            scales[ch.node] = v;
                        }
                    }
                    AnimPath::Rotation => {
                        if let Some(q) = sample_quat(ch, t) {
                            rotations[ch.node] = q;
                        }
                    }
                }
            }
        }

        let mut locals = Vec::with_capacity(self.nodes.len());
        for (i, node) in self.nodes.iter().enumerate() {
            let m = if !animated[i] {
                node.matrix
                    .unwrap_or_else(|| mat4_trs(translations[i], rotations[i], scales[i]))
            } else {
                mat4_trs(translations[i], rotations[i], scales[i])
            };
            locals.push(m);
        }

        let mut globals = vec![mat4_identity(); self.nodes.len()];
        let mut stack: Vec<(usize, [f32; 16])> =
            self.roots.iter().map(|&r| (r, mat4_identity())).collect();
        while let Some((idx, parent_mat)) = stack.pop() {
            let world = mat4_mul(&parent_mat, &locals[idx]);
            globals[idx] = world;
            for &child in &self.nodes[idx].children {
                if child < self.nodes.len() {
                    stack.push((child, world));
                }
            }
        }
        globals
    }
}

// ---------- GLB / Accessor decoding helpers ----------

struct AccessorCtx<'a> {
    bin: &'a [u8],
    views: &'a [Value],
    accessors: &'a [Value],
}

impl<'a> AccessorCtx<'a> {
    fn info(&self, idx: usize) -> Result<(&'a [u8], usize, usize, u64, bool, usize), String> {
        let acc = self
            .accessors
            .get(idx)
            .ok_or_else(|| format!("Accessor index {idx} out of bounds"))?;
        let bv_idx = acc
            .get("bufferView")
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("Accessor {idx} missing bufferView"))? as usize;
        let bv = self
            .views
            .get(bv_idx)
            .ok_or_else(|| format!("bufferView {bv_idx} out of bounds"))?;
        let view_bytes = slice_buffer_view(self.bin, bv)?;
        let count = acc
            .get("count")
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("Accessor {idx} missing count"))? as usize;
        let acc_off = acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
        let comp = acc
            .get("componentType")
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("Accessor {idx} missing componentType"))?;
        let normalized = acc
            .get("normalized")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let num_comps = match acc.get("type").and_then(Value::as_str) {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            other => return Err(format!("Unsupported accessor type: {other:?}")),
        };
        let comp_size = match comp {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err(format!("Unsupported componentType: {comp}")),
        };
        let stride = bv
            .get("byteStride")
            .and_then(Value::as_u64)
            .map(|s| s as usize)
            .unwrap_or(num_comps * comp_size);
        let start = view_bytes
            .get(acc_off..)
            .ok_or_else(|| "Accessor byteOffset out of bounds".to_string())?;
        Ok((start, count, stride, comp, normalized, num_comps))
    }

    fn read_indices(&self, idx: usize) -> Result<Vec<u32>, String> {
        let (data, count, stride, comp, _, _) = self.info(idx)?;
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let off = i * stride;
            let v = match comp {
                5121 => *data.get(off).ok_or("Index OOB")? as u32,
                5123 => read_u16(data, off)? as u32,
                5125 => read_u32(data, off)?,
                _ => return Err(format!("Unsupported index componentType: {comp}")),
            };
            out.push(v);
        }
        Ok(out)
    }

    fn read_vec2(&self, idx: usize) -> Result<Vec<[f32; 2]>, String> {
        let (data, count, stride, comp, norm, _) = self.info(idx)?;
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let off = i * stride;
            let csz = comp_bytes(comp)?;
            out.push([
                read_comp_f32(data, off, comp, norm)?,
                read_comp_f32(data, off + csz, comp, norm)?,
            ]);
        }
        Ok(out)
    }

    fn read_vec3(&self, idx: usize) -> Result<Vec<[f32; 3]>, String> {
        let (data, count, stride, comp, norm, _) = self.info(idx)?;
        let mut out = Vec::with_capacity(count);
        let csz = comp_bytes(comp)?;
        for i in 0..count {
            let off = i * stride;
            out.push([
                read_comp_f32(data, off, comp, norm)?,
                read_comp_f32(data, off + csz, comp, norm)?,
                read_comp_f32(data, off + csz * 2, comp, norm)?,
            ]);
        }
        Ok(out)
    }

    fn read_color4(&self, idx: usize) -> Result<Vec<[f32; 4]>, String> {
        let (data, count, stride, comp, norm, num_comps) = self.info(idx)?;
        let mut out = Vec::with_capacity(count);
        let csz = comp_bytes(comp)?;
        for i in 0..count {
            let off = i * stride;
            let r = read_comp_f32(data, off, comp, norm)?;
            let g = read_comp_f32(data, off + csz, comp, norm)?;
            let b = read_comp_f32(data, off + csz * 2, comp, norm)?;
            let a = if num_comps >= 4 {
                read_comp_f32(data, off + csz * 3, comp, norm)?
            } else {
                1.0
            };
            out.push([r, g, b, a]);
        }
        Ok(out)
    }

    fn read_f32_flat(&self, idx: usize) -> Result<Vec<f32>, String> {
        let (data, count, stride, comp, norm, num_comps) = self.info(idx)?;
        let csz = comp_bytes(comp)?;
        let mut out = Vec::with_capacity(count * num_comps);
        for i in 0..count {
            let off = i * stride;
            for c in 0..num_comps {
                out.push(read_comp_f32(data, off + c * csz, comp, norm)?);
            }
        }
        Ok(out)
    }
}

fn comp_bytes(comp: u64) -> Result<usize, String> {
    match comp {
        5120 | 5121 => Ok(1),
        5122 | 5123 => Ok(2),
        5125 | 5126 => Ok(4),
        _ => Err(format!("Unsupported componentType: {comp}")),
    }
}

fn read_comp_f32(data: &[u8], off: usize, comp: u64, normalized: bool) -> Result<f32, String> {
    match comp {
        5126 => read_f32(data, off),
        5121 => {
            let v = *data.get(off).ok_or("Accessor OOB")? as f32;
            Ok(if normalized { v / 255.0 } else { v })
        }
        5120 => {
            let v = *data.get(off).ok_or("Accessor OOB")? as i8 as f32;
            Ok(if normalized { (v / 127.0).max(-1.0) } else { v })
        }
        5123 => {
            let v = read_u16(data, off)? as f32;
            Ok(if normalized { v / 65535.0 } else { v })
        }
        5122 => {
            let v = read_u16(data, off)? as i16 as f32;
            Ok(if normalized {
                (v / 32767.0).max(-1.0)
            } else {
                v
            })
        }
        _ => Err(format!("Unsupported float componentType: {comp}")),
    }
}

fn slice_buffer_view<'a>(bin: &'a [u8], bv: &Value) -> Result<&'a [u8], String> {
    let off = bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let len = bv
        .get("byteLength")
        .and_then(Value::as_u64)
        .ok_or("bufferView missing byteLength")? as usize;
    let end = off.checked_add(len).ok_or("bufferView overflow")?;
    bin.get(off..end)
        .ok_or_else(|| "bufferView out of bounds".to_string())
}

fn read_u16(b: &[u8], off: usize) -> Result<u16, String> {
    let slice = b.get(off..off + 2).ok_or("Unexpected EOF (u16)")?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(b: &[u8], off: usize) -> Result<u32, String> {
    let slice = b.get(off..off + 4).ok_or("Unexpected EOF (u32)")?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_f32(b: &[u8], off: usize) -> Result<f32, String> {
    let slice = b.get(off..off + 4).ok_or("Unexpected EOF (f32)")?;
    Ok(f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_f32_array<const N: usize>(obj: &Value, key: &str) -> Option<[f32; N]> {
    let arr = obj.get(key)?.as_array()?;
    if arr.len() < N {
        return None;
    }
    let mut out = [0.0f32; N];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = arr[i].as_f64()? as f32;
    }
    Some(out)
}

fn decode_image_rgba(bytes: &[u8]) -> Option<GlbTexture> {
    let mut img = image::load_from_memory(bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    if w > MAX_TEXTURE_DIM || h > MAX_TEXTURE_DIM {
        let ratio = (MAX_TEXTURE_DIM as f32 / w.max(h) as f32).min(1.0);
        let nw = ((w as f32 * ratio).round() as u32).max(1);
        let nh = ((h as f32 * ratio).round() as u32).max(1);
        img = img.resize_exact(nw, nh, FilterType::Triangle);
    }
    let rgba = img.into_rgba8();
    Some(GlbTexture {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    })
}

fn compute_flat_normals(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut normals = vec![[0.0f32; 3]; positions.len()];
    for tri in indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= positions.len() || b >= positions.len() || c >= positions.len() {
            continue;
        }
        let ab = sub3(positions[b], positions[a]);
        let ac = sub3(positions[c], positions[a]);
        let n = cross3(ab, ac);
        for i in [a, b, c] {
            normals[i][0] += n[0];
            normals[i][1] += n[1];
            normals[i][2] += n[2];
        }
    }
    for n in &mut normals {
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if len > 1e-6 {
            n[0] /= len;
            n[1] /= len;
            n[2] /= len;
        } else {
            *n = [0.0, 1.0, 0.0];
        }
    }
    normals
}

// ---------- Animation sampling ----------

fn find_keyframe(times: &[f32], t: f32) -> (usize, usize, f32) {
    if times.len() <= 1 || t <= times[0] {
        return (0, 0, 0.0);
    }
    let last = times.len() - 1;
    if t >= times[last] {
        return (last, last, 0.0);
    }
    let hi = times.partition_point(|&x| x < t).clamp(1, last);
    let lo = hi - 1;
    let dt = (times[hi] - times[lo]).max(1e-6);
    (lo, hi, ((t - times[lo]) / dt).clamp(0.0, 1.0))
}

fn sample_vec3(ch: &AnimChannel, t: f32) -> Option<[f32; 3]> {
    let (lo, hi, alpha) = find_keyframe(&ch.times, t);
    let stride = if ch.interp == AnimInterp::CubicSpline {
        9
    } else {
        3
    };
    let val_off = if ch.interp == AnimInterp::CubicSpline {
        3
    } else {
        0
    };
    let a = ch.values.get(lo * stride + val_off..lo * stride + val_off + 3)?;
    if ch.interp == AnimInterp::Step || lo == hi {
        return Some([a[0], a[1], a[2]]);
    }
    let b = ch.values.get(hi * stride + val_off..hi * stride + val_off + 3)?;
    Some([
        a[0] + (b[0] - a[0]) * alpha,
        a[1] + (b[1] - a[1]) * alpha,
        a[2] + (b[2] - a[2]) * alpha,
    ])
}

fn sample_quat(ch: &AnimChannel, t: f32) -> Option<[f32; 4]> {
    let (lo, hi, alpha) = find_keyframe(&ch.times, t);
    let stride = if ch.interp == AnimInterp::CubicSpline {
        12
    } else {
        4
    };
    let val_off = if ch.interp == AnimInterp::CubicSpline {
        4
    } else {
        0
    };
    let a = ch.values.get(lo * stride + val_off..lo * stride + val_off + 4)?;
    let qa = normalize4([a[0], a[1], a[2], a[3]]);
    if ch.interp == AnimInterp::Step || lo == hi {
        return Some(qa);
    }
    let b = ch.values.get(hi * stride + val_off..hi * stride + val_off + 4)?;
    let qb = normalize4([b[0], b[1], b[2], b[3]]);
    Some(slerp(qa, qb, alpha))
}

// ---------- Column-major 4x4 linear algebra ----------

pub fn mat4_identity() -> [f32; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

pub fn mat4_mul(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for c in 0..4 {
        for r in 0..4 {
            out[c * 4 + r] = a[r] * b[c * 4]
                + a[4 + r] * b[c * 4 + 1]
                + a[8 + r] * b[c * 4 + 2]
                + a[12 + r] * b[c * 4 + 3];
        }
    }
    out
}

pub fn mat4_mul_point(m: &[f32; 16], p: [f32; 3]) -> [f32; 3] {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}

fn mat4_trs(t: [f32; 3], q: [f32; 4], s: [f32; 3]) -> [f32; 16] {
    let [x, y, z, w] = normalize4(q);
    let xx = x * x;
    let yy = y * y;
    let zz = z * z;
    let xy = x * y;
    let xz = x * z;
    let yz = y * z;
    let wx = w * x;
    let wy = w * y;
    let wz = w * z;
    [
        (1.0 - 2.0 * (yy + zz)) * s[0],
        (2.0 * (xy + wz)) * s[0],
        (2.0 * (xz - wy)) * s[0],
        0.0,
        (2.0 * (xy - wz)) * s[1],
        (1.0 - 2.0 * (xx + zz)) * s[1],
        (2.0 * (yz + wx)) * s[1],
        0.0,
        (2.0 * (xz + wy)) * s[2],
        (2.0 * (yz - wx)) * s[2],
        (1.0 - 2.0 * (xx + yy)) * s[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

pub fn mat4_perspective(fov_y_rad: f32, aspect: f32, near: f32, far: f32) -> [f32; 16] {
    let f = 1.0 / (fov_y_rad * 0.5).tan();
    let nf = 1.0 / (near - far);
    [
        f / aspect.max(0.01),
        0.0,
        0.0,
        0.0,
        0.0,
        f,
        0.0,
        0.0,
        0.0,
        0.0,
        (far + near) * nf,
        -1.0,
        0.0,
        0.0,
        2.0 * far * near * nf,
        0.0,
    ]
}

pub fn mat4_look_at(eye: [f32; 3], target: [f32; 3], up: [f32; 3]) -> [f32; 16] {
    let f = normalize3(sub3(target, eye));
    let s = normalize3(cross3(f, up));
    let u = cross3(s, f);
    [
        s[0],
        u[0],
        -f[0],
        0.0,
        s[1],
        u[1],
        -f[1],
        0.0,
        s[2],
        u[2],
        -f[2],
        0.0,
        -dot3(s, eye),
        -dot3(u, eye),
        dot3(f, eye),
        1.0,
    ]
}

fn mat4_translate(t: [f32; 3]) -> [f32; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, t[0], t[1], t[2], 1.0,
    ]
}

fn mat4_scale(s: f32) -> [f32; 16] {
    [
        s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len = dot3(v, v).sqrt();
    if len > 1e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn normalize4(q: [f32; 4]) -> [f32; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len > 1e-6 {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

fn slerp(a: [f32; 4], mut b: [f32; 4], t: f32) -> [f32; 4] {
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        dot = -dot;
        b = [-b[0], -b[1], -b[2], -b[3]];
    }
    if dot > 0.9995 {
        return normalize4([
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[3] + (b[3] - a[3]) * t,
        ]);
    }
    let theta_0 = dot.clamp(-1.0, 1.0).acos();
    let theta = theta_0 * t;
    let sin_t = theta.sin();
    let sin_t0 = theta_0.sin().max(1e-6);
    let s0 = theta.cos() - dot * sin_t / sin_t0;
    let s1 = sin_t / sin_t0;
    [
        s0 * a[0] + s1 * b[0],
        s0 * a[1] + s1 * b[1],
        s0 * a[2] + s1 * b[2],
        s0 * a[3] + s1 * b[3],
    ]
}

// ---------- Hardware OpenGL (glow) PBR Renderer ----------

#[derive(Clone, Copy, Debug)]
pub struct GlbRenderParams {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub pan: [f32; 2],
    pub wireframe: bool,
    pub anim_idx: Option<usize>,
    pub anim_time: f32,
    pub bg_color: [f32; 4],
}

struct GpuPrim {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    index_count: i32,
    material: Option<usize>,
}

struct GpuMesh {
    primitives: Vec<GpuPrim>,
}

pub struct GlbRenderer {
    program: glow::Program,
    blit_program: glow::Program,
    blit_vao: glow::VertexArray,
    white_tex: glow::Texture,
    flat_normal_tex: glow::Texture,
    fbo: Option<glow::Framebuffer>,
    fbo_color: Option<glow::Texture>,
    fbo_depth: Option<glow::Renderbuffer>,
    fbo_size: [i32; 2],
    uploaded_generation: u64,
    meshes: Vec<GpuMesh>,
    textures: Vec<glow::Texture>,
    last_render_key: Option<(u64, [i32; 2], [u32; 8])>,
}

unsafe impl Send for GlbRenderer {}
unsafe impl Sync for GlbRenderer {}

impl GlbRenderer {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        let ver = shader_header(gl);
        let pbr_vs = format!("{ver}{PBR_VERT_BODY}");
        let pbr_fs = format!("{ver}{PBR_FRAG_BODY}");
        let blit_vs = format!("{ver}{BLIT_VERT_BODY}");
        let blit_fs = format!("{ver}{BLIT_FRAG_BODY}");
        let program = compile_program(
            gl,
            &pbr_vs,
            &pbr_fs,
            &[(0, "aPos"), (1, "aNormal"), (2, "aUv"), (3, "aColor")],
        )?;
        let blit_program = compile_program(gl, &blit_vs, &blit_fs, &[])?;
        let blit_vao = unsafe { gl.create_vertex_array() }
            .map_err(|e| format!("create_vertex_array failed: {e}"))?;
        let white_tex = upload_rgba_texture(gl, 1, 1, &[255, 255, 255, 255]);
        let flat_normal_tex = upload_rgba_texture(gl, 1, 1, &[128, 128, 255, 255]);
        Ok(Self {
            program,
            blit_program,
            blit_vao,
            white_tex,
            flat_normal_tex,
            fbo: None,
            fbo_color: None,
            fbo_depth: None,
            fbo_size: [0, 0],
            uploaded_generation: 0,
            meshes: Vec::new(),
            textures: Vec::new(),
            last_render_key: None,
        })
    }

    pub fn sync_scene(&mut self, gl: &glow::Context, generation: u64, scene: &GlbScene) {
        if self.uploaded_generation == generation {
            return;
        }
        self.clear_scene(gl);
        for tex in &scene.textures {
            self.textures
                .push(upload_rgba_texture(gl, tex.width, tex.height, &tex.rgba));
        }
        for mesh in &scene.meshes {
            let mut gpu_prims = Vec::new();
            for prim in &mesh.primitives {
                gpu_prims.push(upload_primitive(gl, prim));
            }
            self.meshes.push(GpuMesh {
                primitives: gpu_prims,
            });
        }
        self.uploaded_generation = generation;
        self.last_render_key = None;
    }

    pub fn clear_scene(&mut self, gl: &glow::Context) {
        unsafe {
            for m in self.meshes.drain(..) {
                for p in m.primitives {
                    gl.delete_vertex_array(p.vao);
                    gl.delete_buffer(p.vbo);
                    gl.delete_buffer(p.ebo);
                }
            }
            for t in self.textures.drain(..) {
                gl.delete_texture(t);
            }
        }
        self.uploaded_generation = 0;
        self.last_render_key = None;
    }

    fn ensure_fbo(&mut self, gl: &glow::Context, w: i32, h: i32) {
        if self.fbo.is_some() && self.fbo_size == [w, h] {
            return;
        }
        unsafe {
            if let Some(fbo) = self.fbo.take() {
                gl.delete_framebuffer(fbo);
            }
            if let Some(tex) = self.fbo_color.take() {
                gl.delete_texture(tex);
            }
            if let Some(rb) = self.fbo_depth.take() {
                gl.delete_renderbuffer(rb);
            }

            let color = gl.create_texture().expect("fbo color tex");
            gl.bind_texture(glow::TEXTURE_2D, Some(color));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                w,
                h,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_S,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_T,
                glow::CLAMP_TO_EDGE as i32,
            );

            let depth = gl.create_renderbuffer().expect("fbo depth rb");
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT24, w, h);

            let fbo = gl.create_framebuffer().expect("fbo");
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(color),
                0,
            );
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::DEPTH_ATTACHMENT,
                glow::RENDERBUFFER,
                Some(depth),
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.bind_renderbuffer(glow::RENDERBUFFER, None);
            gl.bind_texture(glow::TEXTURE_2D, None);

            self.fbo = Some(fbo);
            self.fbo_color = Some(color);
            self.fbo_depth = Some(depth);
            self.fbo_size = [w, h];
            self.last_render_key = None;
        }
    }

    pub fn paint(
        &mut self,
        gl: &glow::Context,
        viewport_px: [i32; 2],
        generation: u64,
        scene: &GlbScene,
        params: GlbRenderParams,
    ) {
        let w = viewport_px[0].max(1);
        let h = viewport_px[1].max(1);
        self.sync_scene(gl, generation, scene);
        self.ensure_fbo(gl, w, h);

        let key = (
            generation,
            [w, h],
            [
                params.yaw.to_bits(),
                params.pitch.to_bits(),
                params.zoom.to_bits(),
                params.pan[0].to_bits(),
                params.pan[1].to_bits(),
                params.wireframe as u32,
                params.anim_idx.map(|i| i as u32 + 1).unwrap_or(0),
                params.anim_time.to_bits(),
            ],
        );

        unsafe {
            let prev_fbo = gl.get_parameter_i32(glow::FRAMEBUFFER_BINDING);
            let prev_viewport = {
                let mut vp = [0i32; 4];
                gl.get_parameter_i32_slice(glow::VIEWPORT, &mut vp);
                vp
            };
            let prev_scissor = gl.is_enabled(glow::SCISSOR_TEST);

            if self.last_render_key != Some(key) {
                gl.bind_framebuffer(glow::FRAMEBUFFER, self.fbo);
                gl.disable(glow::SCISSOR_TEST);
                gl.viewport(0, 0, w, h);
                gl.depth_mask(true);
                gl.clear_color(
                    params.bg_color[0],
                    params.bg_color[1],
                    params.bg_color[2],
                    params.bg_color[3],
                );
                gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
                gl.enable(glow::DEPTH_TEST);
                gl.depth_func(glow::LESS);

                let dist = (3.4 / params.zoom.clamp(0.15, 10.0)).max(0.4);
                let (sy, cy) = params.yaw.sin_cos();
                let (sp, cp) = params.pitch.sin_cos();
                let target = [params.pan[0], params.pan[1], 0.0];
                let eye = [
                    target[0] + dist * cp * sy,
                    target[1] + dist * sp,
                    target[2] + dist * cp * cy,
                ];
                let view = mat4_look_at(eye, target, [0.0, 1.0, 0.0]);
                let proj = mat4_perspective(45f32.to_radians(), w as f32 / h as f32, 0.05, 100.0);
                let norm_mat = mat4_mul(
                    &mat4_scale(scene.norm_scale),
                    &mat4_translate([-scene.center[0], -scene.center[1], -scene.center[2]]),
                );
                let world_mats = scene.world_matrices(params.anim_idx, params.anim_time);

                gl.use_program(Some(self.program));
                set_mat4(gl, self.program, "uView", &view);
                set_mat4(gl, self.program, "uProj", &proj);
                set_vec3(gl, self.program, "uCamPos", eye);
                set_i32(gl, self.program, "uBaseColorTex", 0);
                set_i32(gl, self.program, "uMetalRoughTex", 1);
                set_i32(gl, self.program, "uNormalTex", 2);
                set_i32(gl, self.program, "uEmissiveTex", 3);

                if params.wireframe {
                    gl.polygon_mode(glow::FRONT_AND_BACK, glow::LINE);
                } else {
                    gl.polygon_mode(glow::FRONT_AND_BACK, glow::FILL);
                }

                // Draw opaque/mask first, then alpha-blended.
                for blend_pass in [false, true] {
                    if blend_pass {
                        gl.enable(glow::BLEND);
                        gl.blend_func_separate(
                            glow::SRC_ALPHA,
                            glow::ONE_MINUS_SRC_ALPHA,
                            glow::ONE,
                            glow::ONE_MINUS_SRC_ALPHA,
                        );
                        gl.depth_mask(false);
                    } else {
                        gl.disable(glow::BLEND);
                        gl.depth_mask(true);
                    }
                    for (node_idx, node) in scene.nodes.iter().enumerate() {
                        let Some(mesh_idx) = node.mesh else { continue };
                        let model = mat4_mul(&norm_mat, &world_mats[node_idx]);
                        set_mat4(gl, self.program, "uModel", &model);
                        for prim in &self.meshes[mesh_idx].primitives {
                            let mat = prim
                                .material
                                .and_then(|i| scene.materials.get(i))
                                .cloned()
                                .unwrap_or_default();
                            let is_blend = mat.alpha_mode == AlphaMode::Blend;
                            if is_blend != blend_pass {
                                continue;
                            }
                            if mat.double_sided || params.wireframe {
                                gl.disable(glow::CULL_FACE);
                            } else {
                                gl.enable(glow::CULL_FACE);
                                gl.cull_face(glow::BACK);
                            }
                            self.bind_material(gl, &mat);
                            gl.bind_vertex_array(Some(prim.vao));
                            gl.draw_elements(
                                glow::TRIANGLES,
                                prim.index_count,
                                glow::UNSIGNED_INT,
                                0,
                            );
                        }
                    }
                }

                gl.polygon_mode(glow::FRONT_AND_BACK, glow::FILL);
                gl.depth_mask(true);
                gl.disable(glow::DEPTH_TEST);
                gl.disable(glow::CULL_FACE);
                self.last_render_key = Some(key);
            }

            // Restore egui's FBO, viewport, and scissor, then blit our color texture.
            let prev_fbo_obj = std::num::NonZeroU32::new(prev_fbo as u32).map(glow::NativeFramebuffer);
            gl.bind_framebuffer(glow::FRAMEBUFFER, prev_fbo_obj);
            gl.viewport(
                prev_viewport[0],
                prev_viewport[1],
                prev_viewport[2],
                prev_viewport[3],
            );
            if prev_scissor {
                gl.enable(glow::SCISSOR_TEST);
            } else {
                gl.disable(glow::SCISSOR_TEST);
            }
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);

            gl.use_program(Some(self.blit_program));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, self.fbo_color);
            set_i32(gl, self.blit_program, "uTex", 0);
            gl.bind_vertex_array(Some(self.blit_vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.use_program(None);
        }
    }

    unsafe fn bind_material(&self, gl: &glow::Context, mat: &GlbMaterial) {
        set_vec4(gl, self.program, "uBaseColor", mat.base_color);
        set_f32(gl, self.program, "uMetallic", mat.metallic);
        set_f32(gl, self.program, "uRoughness", mat.roughness);
        set_vec3(gl, self.program, "uEmissive", mat.emissive);
        set_f32(
            gl,
            self.program,
            "uAlphaCutoff",
            match mat.alpha_mode {
                AlphaMode::Mask => mat.alpha_cutoff,
                AlphaMode::Opaque => -2.0,
                AlphaMode::Blend => -1.0,
            },
        );
        set_i32(
            gl,
            self.program,
            "uHasBaseTex",
            mat.base_color_tex.is_some() as i32,
        );
        set_i32(
            gl,
            self.program,
            "uHasMRTex",
            mat.metallic_roughness_tex.is_some() as i32,
        );
        set_i32(
            gl,
            self.program,
            "uHasNormalTex",
            mat.normal_tex.is_some() as i32,
        );
        set_i32(
            gl,
            self.program,
            "uHasEmissiveTex",
            mat.emissive_tex.is_some() as i32,
        );

        let bind_tex = |slot: u32, opt: Option<usize>, fallback: glow::Texture| {
            let t = opt.and_then(|i| self.textures.get(i).copied()).unwrap_or(fallback);
            gl.active_texture(glow::TEXTURE0 + slot);
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
        };
        bind_tex(0, mat.base_color_tex, self.white_tex);
        bind_tex(1, mat.metallic_roughness_tex, self.white_tex);
        bind_tex(2, mat.normal_tex, self.flat_normal_tex);
        bind_tex(3, mat.emissive_tex, self.white_tex);
    }
}

fn shader_header(gl: &glow::Context) -> &'static str {
    let ver = unsafe { gl.get_parameter_string(glow::SHADING_LANGUAGE_VERSION) };
    if ver.contains("OpenGL ES") {
        "#version 300 es\nprecision highp float;\n"
    } else {
        "#version 150\n"
    }
}

fn compile_program(
    gl: &glow::Context,
    vs_src: &str,
    fs_src: &str,
    attribs: &[(u32, &str)],
) -> Result<glow::Program, String> {
    unsafe {
        let program = gl.create_program().map_err(|e| e.to_string())?;
        let vs = compile_shader(gl, glow::VERTEX_SHADER, vs_src)?;
        let fs = match compile_shader(gl, glow::FRAGMENT_SHADER, fs_src) {
            Ok(s) => s,
            Err(e) => {
                gl.delete_shader(vs);
                gl.delete_program(program);
                return Err(e);
            }
        };
        gl.attach_shader(program, vs);
        gl.attach_shader(program, fs);
        for &(loc, name) in attribs {
            gl.bind_attrib_location(program, loc, name);
        }
        gl.link_program(program);
        let ok = gl.get_program_link_status(program);
        let log = gl.get_program_info_log(program);
        gl.delete_shader(vs);
        gl.delete_shader(fs);
        if !ok {
            gl.delete_program(program);
            return Err(format!("GLSL link error: {log}"));
        }
        Ok(program)
    }
}

unsafe fn compile_shader(
    gl: &glow::Context,
    shader_type: u32,
    src: &str,
) -> Result<glow::Shader, String> {
    let shader = gl.create_shader(shader_type).map_err(|e| e.to_string())?;
    gl.shader_source(shader, src);
    gl.compile_shader(shader);
    if !gl.get_shader_compile_status(shader) {
        let log = gl.get_shader_info_log(shader);
        gl.delete_shader(shader);
        return Err(format!("GLSL compile error: {log}"));
    }
    Ok(shader)
}

fn upload_rgba_texture(gl: &glow::Context, w: u32, h: u32, rgba: &[u8]) -> glow::Texture {
    unsafe {
        let tex = gl.create_texture().expect("create glb texture");
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            w as i32,
            h as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(rgba)),
        );
        gl.generate_mipmap(glow::TEXTURE_2D);
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MIN_FILTER,
            glow::LINEAR_MIPMAP_LINEAR as i32,
        );
        gl.tex_parameter_i32(
            glow::TEXTURE_2D,
            glow::TEXTURE_MAG_FILTER,
            glow::LINEAR as i32,
        );
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::REPEAT as i32);
        gl.bind_texture(glow::TEXTURE_2D, None);
        tex
    }
}

fn upload_primitive(gl: &glow::Context, prim: &GlbPrimitive) -> GpuPrim {
    let mut packed: Vec<f32> = Vec::with_capacity(prim.vertices.len() * 12);
    for v in &prim.vertices {
        packed.extend_from_slice(&v.pos);
        packed.extend_from_slice(&v.normal);
        packed.extend_from_slice(&v.uv);
        packed.extend_from_slice(&v.color);
    }
    let vert_bytes = unsafe {
        std::slice::from_raw_parts(
            packed.as_ptr() as *const u8,
            std::mem::size_of_val(packed.as_slice()),
        )
    };
    let idx_bytes = unsafe {
        std::slice::from_raw_parts(
            prim.indices.as_ptr() as *const u8,
            std::mem::size_of_val(prim.indices.as_slice()),
        )
    };
    let stride = (12 * std::mem::size_of::<f32>()) as i32;

    unsafe {
        let vao = gl.create_vertex_array().expect("vao");
        let vbo = gl.create_buffer().expect("vbo");
        let ebo = gl.create_buffer().expect("ebo");
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, vert_bytes, glow::STATIC_DRAW);
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
        gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, idx_bytes, glow::STATIC_DRAW);

        // 0: pos(3), 1: normal(3), 2: uv(2), 3: color(4)
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
        gl.enable_vertex_attrib_array(2);
        gl.vertex_attrib_pointer_f32(2, 2, glow::FLOAT, false, stride, 24);
        gl.enable_vertex_attrib_array(3);
        gl.vertex_attrib_pointer_f32(3, 4, glow::FLOAT, false, stride, 32);
        gl.bind_vertex_array(None);

        GpuPrim {
            vao,
            vbo,
            ebo,
            index_count: prim.indices.len() as i32,
            material: prim.material,
        }
    }
}

unsafe fn set_mat4(gl: &glow::Context, prog: glow::Program, name: &str, m: &[f32; 16]) {
    if let Some(loc) = gl.get_uniform_location(prog, name) {
        gl.uniform_matrix_4_f32_slice(Some(&loc), false, m);
    }
}

unsafe fn set_vec3(gl: &glow::Context, prog: glow::Program, name: &str, v: [f32; 3]) {
    if let Some(loc) = gl.get_uniform_location(prog, name) {
        gl.uniform_3_f32(Some(&loc), v[0], v[1], v[2]);
    }
}

unsafe fn set_vec4(gl: &glow::Context, prog: glow::Program, name: &str, v: [f32; 4]) {
    if let Some(loc) = gl.get_uniform_location(prog, name) {
        gl.uniform_4_f32(Some(&loc), v[0], v[1], v[2], v[3]);
    }
}

unsafe fn set_f32(gl: &glow::Context, prog: glow::Program, name: &str, v: f32) {
    if let Some(loc) = gl.get_uniform_location(prog, name) {
        gl.uniform_1_f32(Some(&loc), v);
    }
}

unsafe fn set_i32(gl: &glow::Context, prog: glow::Program, name: &str, v: i32) {
    if let Some(loc) = gl.get_uniform_location(prog, name) {
        gl.uniform_1_i32(Some(&loc), v);
    }
}

const PBR_VERT_BODY: &str = r#"
in vec3 aPos;
in vec3 aNormal;
in vec2 aUv;
in vec4 aColor;

uniform mat4 uModel;
uniform mat4 uView;
uniform mat4 uProj;

out vec3 vWorldPos;
out vec3 vNormal;
out vec2 vUv;
out vec4 vColor;

void main() {
    vec4 wp = uModel * vec4(aPos, 1.0);
    vWorldPos = wp.xyz;
    vNormal = normalize(mat3(uModel) * aNormal);
    vUv = aUv;
    vColor = aColor;
    gl_Position = uProj * uView * wp;
}
"#;

const PBR_FRAG_BODY: &str = r#"
in vec3 vWorldPos;
in vec3 vNormal;
in vec2 vUv;
in vec4 vColor;

uniform vec3 uCamPos;
uniform vec4 uBaseColor;
uniform float uMetallic;
uniform float uRoughness;
uniform vec3 uEmissive;
uniform float uAlphaCutoff;

uniform int uHasBaseTex;
uniform int uHasMRTex;
uniform int uHasNormalTex;
uniform int uHasEmissiveTex;

uniform sampler2D uBaseColorTex;
uniform sampler2D uMetalRoughTex;
uniform sampler2D uNormalTex;
uniform sampler2D uEmissiveTex;

out vec4 FragColor;

const float PI = 3.14159265359;

vec3 perturbNormal(vec3 N, vec3 p, vec2 uv) {
    vec3 mapN = texture(uNormalTex, uv).xyz * 2.0 - 1.0;
    vec3 dp1 = dFdx(p);
    vec3 dp2 = dFdy(p);
    vec2 duv1 = dFdx(uv);
    vec2 duv2 = dFdy(uv);
    vec3 dp2perp = cross(dp2, N);
    vec3 dp1perp = cross(N, dp1);
    vec3 T = dp2perp * duv1.x + dp1perp * duv2.x;
    vec3 B = dp2perp * duv1.y + dp1perp * duv2.y;
    float invmax = inversesqrt(max(max(dot(T, T), dot(B, B)), 1e-8));
    return normalize(T * (mapN.x * invmax) + B * (mapN.y * invmax) + N * mapN.z);
}

vec3 evalLight(vec3 N, vec3 V, vec3 L, vec3 lightColor, vec3 albedo, float metallic, float roughness) {
    vec3 H = normalize(V + L);
    float ndl = max(dot(N, L), 0.0);
    if (ndl <= 0.0) return vec3(0.0);
    float ndv = max(dot(N, V), 1e-4);
    float ndh = max(dot(N, H), 0.0);
    float vdh = max(dot(V, H), 0.0);

    float a = max(roughness * roughness, 0.04);
    float a2 = a * a;
    float denom = ndh * ndh * (a2 - 1.0) + 1.0;
    float D = a2 / max(PI * denom * denom, 1e-6);

    float k = (roughness + 1.0);
    k = (k * k) * 0.125;
    float G = (ndv / (ndv * (1.0 - k) + k)) * (ndl / (ndl * (1.0 - k) + k));

    vec3 F0 = mix(vec3(0.04), albedo, metallic);
    vec3 F = F0 + (1.0 - F0) * pow(clamp(1.0 - vdh, 0.0, 1.0), 5.0);

    vec3 spec = (D * G * F) / max(4.0 * ndv * ndl, 1e-4);
    vec3 kd = (vec3(1.0) - F) * (1.0 - metallic);
    return (kd * albedo / PI + spec) * lightColor * ndl;
}

vec3 studioEnv(vec3 dir) {
    float t = clamp(dir.y * 0.5 + 0.5, 0.0, 1.0);
    vec3 ground = vec3(0.04, 0.05, 0.08);
    vec3 horizon = vec3(0.14, 0.18, 0.28);
    vec3 sky = vec3(0.32, 0.36, 0.52);
    return t < 0.5 ? mix(ground, horizon, t * 2.0) : mix(horizon, sky, (t - 0.5) * 2.0);
}

vec3 acesToneMap(vec3 x) {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

void main() {
    vec4 base = uBaseColor * vColor;
    if (uHasBaseTex != 0) {
        vec4 s = texture(uBaseColorTex, vUv);
        base.rgb *= pow(s.rgb, vec3(2.2));
        base.a *= s.a;
    }
    if (uAlphaCutoff >= 0.0 && base.a < uAlphaCutoff) {
        discard;
    }

    float metallic = clamp(uMetallic, 0.0, 1.0);
    float roughness = clamp(uRoughness, 0.04, 1.0);
    if (uHasMRTex != 0) {
        vec3 mr = texture(uMetalRoughTex, vUv).rgb;
        roughness = clamp(roughness * mr.g, 0.04, 1.0);
        metallic = clamp(metallic * mr.b, 0.0, 1.0);
    }

    vec3 N = normalize(vNormal);
    if (!gl_FrontFacing) N = -N;
    if (uHasNormalTex != 0) {
        N = perturbNormal(N, vWorldPos, vUv);
    }
    vec3 V = normalize(uCamPos - vWorldPos);

    vec3 col = vec3(0.0);
    col += evalLight(N, V, normalize(vec3(0.65, 0.85, 0.7)), vec3(3.1, 2.95, 2.75), base.rgb, metallic, roughness);
    col += evalLight(N, V, normalize(vec3(-0.75, 0.35, 0.4)), vec3(0.75, 1.15, 1.45), base.rgb, metallic, roughness);
    col += evalLight(N, V, normalize(vec3(0.0, 0.5, -0.9)), vec3(1.1, 0.85, 1.55), base.rgb, metallic, roughness);

    // Procedural studio IBL so metals and glossy surfaces read clearly.
    vec3 R = reflect(-V, N);
    vec3 envDiff = studioEnv(N);
    vec3 envSpec = studioEnv(R) * (1.0 - roughness * 0.65);
    vec3 F0 = mix(vec3(0.04), base.rgb, metallic);
    float fresnel = pow(clamp(1.0 - max(dot(N, V), 0.0), 0.0, 1.0), 5.0);
    vec3 F = F0 + (max(vec3(1.0 - roughness), F0) - F0) * fresnel;
    col += (1.0 - metallic) * (vec3(1.0) - F) * base.rgb * envDiff * 0.42;
    col += F * envSpec * 0.85;

    vec3 em = uEmissive;
    if (uHasEmissiveTex != 0) {
        em *= pow(texture(uEmissiveTex, vUv).rgb, vec3(2.2));
    }
    col += em;

    col = pow(acesToneMap(col), vec3(1.0 / 2.2));
    // glTF spec: OPAQUE ignores alpha channel.
    float outAlpha = (uAlphaCutoff < -1.5) ? 1.0 : base.a;
    FragColor = vec4(col, outAlpha);
}
"#;

const BLIT_VERT_BODY: &str = r#"
out vec2 vUv;
void main() {
    vec2 pos = vec2((gl_VertexID == 1) ? 3.0 : -1.0, (gl_VertexID == 2) ? 3.0 : -1.0);
    vUv = pos * 0.5 + 0.5;
    gl_Position = vec4(pos, 0.0, 1.0);
}
"#;

const BLIT_FRAG_BODY: &str = r#"
in vec2 vUv;
uniform sampler2D uTex;
out vec4 FragColor;
void main() {
    FragColor = texture(uTex, vUv);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn build_synthetic_glb(json: &str, bin: &[u8]) -> Vec<u8> {
        let mut json_padded = json.as_bytes().to_vec();
        while !json_padded.len().is_multiple_of(4) {
            json_padded.push(b' ');
        }
        let mut bin_padded = bin.to_vec();
        while !bin_padded.len().is_multiple_of(4) {
            bin_padded.push(0);
        }
        let total = 12 + 8 + json_padded.len() + 8 + bin_padded.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(&GLB_MAGIC.to_le_bytes());
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(json_padded.len() as u32).to_le_bytes());
        out.extend_from_slice(&CHUNK_JSON.to_le_bytes());
        out.extend_from_slice(&json_padded);
        out.extend_from_slice(&(bin_padded.len() as u32).to_le_bytes());
        out.extend_from_slice(&CHUNK_BIN.to_le_bytes());
        out.extend_from_slice(&bin_padded);
        out
    }

    #[test]
    fn parses_glb_triangle_material_and_animation() {
        let positions: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 2.0, 0.0];
        let indices: [u16; 3] = [0, 1, 2];
        let times: [f32; 2] = [0.0, 1.0];
        let translations: [f32; 6] = [0.0, 0.0, 0.0, 2.0, 0.0, 0.0];

        let mut bin = Vec::new();
        let pos_off = bin.len();
        for f in positions {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let pos_len = bin.len() - pos_off;

        let idx_off = bin.len();
        for i in indices {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let idx_len = bin.len() - idx_off;
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }

        let t_off = bin.len();
        for f in times {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let t_len = bin.len() - t_off;

        let tr_off = bin.len();
        for f in translations {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let tr_len = bin.len() - tr_off;

        let json = format!(
            r#"{{
  "asset": {{"version": "2.0"}},
  "scene": 0,
  "scenes": [{{"nodes": [0]}}],
  "nodes": [{{"name": "Tri", "mesh": 0}}],
  "materials": [{{"pbrMetallicRoughness": {{"baseColorFactor": [0.2, 0.8, 0.4, 1.0], "metallicFactor": 0.5, "roughnessFactor": 0.3}}}}],
  "meshes": [{{"primitives": [{{"attributes": {{"POSITION": 0}}, "indices": 1, "material": 0}}]}}],
  "animations": [{{"name": "Slide", "samplers": [{{"input": 2, "output": 3, "interpolation": "LINEAR"}}], "channels": [{{"sampler": 0, "target": {{"node": 0, "path": "translation"}}}}]}}],
  "bufferViews": [
    {{"buffer": 0, "byteOffset": {pos_off}, "byteLength": {pos_len}}},
    {{"buffer": 0, "byteOffset": {idx_off}, "byteLength": {idx_len}}},
    {{"buffer": 0, "byteOffset": {t_off}, "byteLength": {t_len}}},
    {{"buffer": 0, "byteOffset": {tr_off}, "byteLength": {tr_len}}}
  ],
  "accessors": [
    {{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}},
    {{"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"}},
    {{"bufferView": 2, "componentType": 5126, "count": 2, "type": "SCALAR"}},
    {{"bufferView": 3, "componentType": 5126, "count": 2, "type": "VEC3"}}
  ]
}}"#
        );

        let glb = build_synthetic_glb(&json, &bin);
        let scene = GlbScene::parse(&glb).expect("parse synthetic GLB");
        assert_eq!(scene.vertex_count, 3);
        assert_eq!(scene.tri_count, 1);
        assert_eq!(scene.materials.len(), 1);
        assert_eq!(scene.animations.len(), 1);
        assert!((scene.norm_scale - 1.0).abs() < 1e-4);

        let mid = scene.world_matrices(Some(0), 0.5);
        assert!((mid[0][12] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn rejects_invalid_and_draco_glb() {
        assert!(GlbScene::parse(b"not a glb").is_err());
        let draco = build_synthetic_glb(
            r#"{"asset":{"version":"2.0"},"extensionsRequired":["KHR_draco_mesh_compression"]}"#,
            &[],
        );
        let err = GlbScene::parse(&draco).unwrap_err();
        assert!(err.contains("KHR_draco_mesh_compression"));
    }
}
