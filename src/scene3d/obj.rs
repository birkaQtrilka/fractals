//! Wavefront .obj parser. Pure CPU code, no GL calls.
//!
//! Supports v / vt / vn / f (any polygon, fan-triangulated, negative indices),
//! usemtl, mtllib. Triangles are grouped per material (one submesh per material).
//! Missing normals are generated (smooth), tangents are always generated from the UVs.
use std::collections::HashMap;

pub const DEFAULT_MATERIAL: &str = "default";

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Vertex {
  pub pos: [f32; 3],
  pub normal: [f32; 3],
  pub uv: [f32; 2],
  /// xyz = tangent, w = bitangent sign.
  pub tangent: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct SubMeshData {
  pub material: String,
  pub first_index: u32,
  pub index_count: u32,
}

#[derive(Clone, Debug, Default)]
pub struct ObjData {
  pub vertices: Vec<Vertex>,
  pub indices: Vec<u32>,
  pub submeshes: Vec<SubMeshData>,
  pub mtl_libs: Vec<String>,
}

type V3 = [f32; 3];
fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn mulf(a: V3, s: f32) -> V3 { [a[0] * s, a[1] * s, a[2] * s] }
fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: V3, b: V3) -> V3 {
  [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn normalized(a: V3) -> Option<V3> {
  let l = dot(a, a).sqrt();
  if l < 1e-12 { None } else { Some(mulf(a, 1.0 / l)) }
}

fn nums(parts: &[&str], n: usize, line: usize) -> Result<Vec<f32>, String> {
  if parts.len() < n {
    return Err(format!("line {}: expected {n} numbers", line + 1));
  }
  parts[..n]
    .iter()
    .map(|s| s.parse::<f32>().map_err(|_| format!("line {}: bad number '{s}'", line + 1)))
    .collect()
}

/// 1-based, or negative = relative to the end.
fn resolve(tok: &str, len: usize, line: usize) -> Result<usize, String> {
  let i: i64 = tok.parse().map_err(|_| format!("line {}: bad index '{tok}'", line + 1))?;
  let r = if i > 0 { i - 1 } else if i < 0 { len as i64 + i } else { -1 };
  if r < 0 || r as usize >= len {
    return Err(format!("line {}: index {i} out of range", line + 1));
  }
  Ok(r as usize)
}

pub fn parse(src: &str) -> Result<ObjData, String> {
  let mut pos: Vec<[f32; 3]> = vec![];
  let mut uvs: Vec<[f32; 2]> = vec![];
  let mut nrm: Vec<[f32; 3]> = vec![];

  let mut vertices: Vec<Vertex> = vec![];
  let mut has_normal: Vec<bool> = vec![];
  let mut dedupe: HashMap<(usize, Option<usize>, Option<usize>), u32> = HashMap::new();

  let mut groups: Vec<(String, Vec<u32>)> = vec![];
  let mut group_of: HashMap<String, usize> = HashMap::new();
  let mut current = DEFAULT_MATERIAL.to_string();
  let mut mtl_libs = vec![];

  for (ln, raw) in src.lines().enumerate() {
    let line = raw.split('#').next().unwrap_or("").trim();
    if line.is_empty() {
      continue;
    }
    let mut it = line.split_whitespace();
    let key = it.next().unwrap();
    let parts: Vec<&str> = it.collect();

    match key {
      "v" => {
        let n = nums(&parts, 3, ln)?;
        pos.push([n[0], n[1], n[2]]);
      }
      "vt" => {
        let n = nums(&parts, 2, ln)?;
        uvs.push([n[0], n[1]]);
      }
      "vn" => {
        let n = nums(&parts, 3, ln)?;
        nrm.push(normalized([n[0], n[1], n[2]]).unwrap_or([0.0, 1.0, 0.0]));
      }
      "usemtl" => current = parts.join(" "),
      "mtllib" => mtl_libs.push(parts.join(" ")),
      "f" => {
        if parts.len() < 3 {
          return Err(format!("line {}: face with fewer than 3 vertices", ln + 1));
        }
        let mut corners: Vec<u32> = Vec::with_capacity(parts.len());
        for tok in &parts {
          let mut s = tok.split('/');
          let vi = resolve(s.next().unwrap_or(""), pos.len(), ln)?;
          let ti = match s.next() {
            Some(t) if !t.is_empty() => Some(resolve(t, uvs.len(), ln)?),
            _ => None,
          };
          let ni = match s.next() {
            Some(t) if !t.is_empty() => Some(resolve(t, nrm.len(), ln)?),
            _ => None,
          };
          let idx = *dedupe.entry((vi, ti, ni)).or_insert_with(|| {
            vertices.push(Vertex {
              pos: pos[vi],
              normal: ni.map(|i| nrm[i]).unwrap_or([0.0; 3]),
              uv: ti.map(|i| uvs[i]).unwrap_or([0.0; 2]),
              tangent: [0.0; 4],
            });
            has_normal.push(ni.is_some());
            (vertices.len() - 1) as u32
          });
          corners.push(idx);
        }
        let gi = *group_of.entry(current.clone()).or_insert_with(|| {
          groups.push((current.clone(), vec![]));
          groups.len() - 1
        });
        for i in 1..corners.len() - 1 {
          groups[gi].1.extend_from_slice(&[corners[0], corners[i], corners[i + 1]]);
        }
      }
      _ => {}
    }
  }

  let mut indices = vec![];
  let mut submeshes = vec![];
  for (name, idx) in groups {
    if idx.is_empty() {
      continue;
    }
    submeshes.push(SubMeshData {
      material: name,
      first_index: indices.len() as u32,
      index_count: idx.len() as u32,
    });
    indices.extend(idx);
  }
  if indices.is_empty() {
    return Err("no faces found".into());
  }

  finish_vertices(&mut vertices, &has_normal, &indices);
  Ok(ObjData { vertices, indices, submeshes, mtl_libs })
}

/// Generates missing normals (area weighted, smooth) and per-vertex tangents.
fn finish_vertices(vs: &mut [Vertex], has_normal: &[bool], indices: &[u32]) {
  let n = vs.len();
  let mut nacc = vec![[0.0f32; 3]; n];
  let mut tacc = vec![[0.0f32; 3]; n];
  let mut bacc = vec![[0.0f32; 3]; n];

  for tri in indices.chunks_exact(3) {
    let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
    let e1 = sub(vs[b].pos, vs[a].pos);
    let e2 = sub(vs[c].pos, vs[a].pos);
    let fnrm = cross(e1, e2); // length = 2 * area -> area weighting
    for &i in tri {
      nacc[i as usize] = add(nacc[i as usize], fnrm);
    }

    let (du1, dv1) = (vs[b].uv[0] - vs[a].uv[0], vs[b].uv[1] - vs[a].uv[1]);
    let (du2, dv2) = (vs[c].uv[0] - vs[a].uv[0], vs[c].uv[1] - vs[a].uv[1]);
    let det = du1 * dv2 - du2 * dv1;
    if det.abs() > 1e-12 {
      let r = 1.0 / det;
      let t = mulf(sub(mulf(e1, dv2), mulf(e2, dv1)), r);
      let bt = mulf(sub(mulf(e2, du1), mulf(e1, du2)), r);
      for &i in tri {
        tacc[i as usize] = add(tacc[i as usize], t);
        bacc[i as usize] = add(bacc[i as usize], bt);
      }
    }
  }

  for i in 0..n {
    if !has_normal[i] {
      vs[i].normal = normalized(nacc[i]).unwrap_or([0.0, 1.0, 0.0]);
    }
    let nn = vs[i].normal;
    let t = sub(tacc[i], mulf(nn, dot(nn, tacc[i])));
    let t = normalized(t).unwrap_or_else(|| {
      // No usable UVs: any vector perpendicular to the normal.
      let axis = if nn[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
      normalized(cross(nn, axis)).unwrap_or([1.0, 0.0, 0.0])
    });
    let w = if dot(cross(nn, t), bacc[i]) < 0.0 { -1.0 } else { 1.0 };
    vs[i].tangent = [t[0], t[1], t[2], w];
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn quad_is_triangulated_and_generates_normals() {
    let src = "v 0 0 0\nv 1 0 0\nv 1 0 1\nv 0 0 1\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n\
               usemtl floor\nf 1/1 2/2 3/3 4/4\n";
    let d = parse(src).unwrap();
    assert_eq!(d.indices.len(), 6);
    assert_eq!(d.submeshes.len(), 1);
    assert_eq!(d.submeshes[0].material, "floor");
    assert!(d.vertices.iter().all(|v| v.normal[1].abs() > 0.99));
  }
}
