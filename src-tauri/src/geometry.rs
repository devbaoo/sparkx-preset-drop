use super::{
    arrange_surface_parts, build_multi_preview_parts, split_report_to_dto, ContourCut, CutSpec,
    CutSpecDto, MultiCutItem, MultiSplitResponseDto, MultiSplitResult, PartMesh, PreviewPartDto,
    SurfaceSeam, Vec3,
};
use serde::Serialize;
use std::{borrow::Cow, path::Path};

const STALE: &str = "Mô hình hoặc thiết lập đã thay đổi. Vui lòng thử lại.";

pub(super) struct SplitOutput {
    pub parts: Vec<PartMesh>,
    pub colors: Option<Vec<(u16, String)>>,
    pub surface: bool,
}

// IDs are assigned at the UI event, not on worker completion. Late IPC must
// neither revive old geometry nor discard a more recent successful preview.
#[derive(Default)]
pub(super) struct GeometryState {
    revision: u64,
    load_id: u64,
    model_id: u64,
    output: Option<SplitOutput>,
}

impl GeometryState {
    pub fn invalidate(&mut self, request_id: u64) -> Result<(), String> {
        if request_id <= self.revision {
            return Err(STALE.into());
        }
        self.revision = request_id;
        self.output = None;
        Ok(())
    }

    pub fn start_load(&mut self, request_id: u64) -> Result<(), String> {
        self.invalidate(request_id)?;
        self.load_id = request_id;
        Ok(())
    }

    pub fn finish_load(&mut self, request_id: u64) -> Result<(), String> {
        if request_id != self.load_id {
            return Err(STALE.into());
        }
        self.model_id = request_id;
        self.output = None;
        Ok(())
    }

    pub fn fail_load(&mut self, request_id: u64) {
        if self.load_id == request_id {
            self.load_id = self.model_id;
        }
    }

    pub fn check_model(&self, model_id: u64) -> Result<(), String> {
        if model_id == 0 || self.model_id != model_id || self.load_id != model_id {
            return Err(STALE.into());
        }
        Ok(())
    }

    pub fn start_split(&mut self, model_id: u64, request_id: u64) -> Result<(), String> {
        self.check_model(model_id)?;
        self.invalidate(request_id)
    }

    pub fn publish(
        &mut self,
        model_id: u64,
        request_id: u64,
        output: SplitOutput,
    ) -> Result<(), String> {
        self.check_model(model_id)?;
        if request_id != self.revision {
            return Err(STALE.into());
        }
        self.output = Some(output);
        Ok(())
    }

    pub fn for_export(&self, result_id: u64) -> Result<&SplitOutput, String> {
        if result_id != self.revision {
            return Err(STALE.into());
        }
        self.output
            .as_ref()
            .filter(|o| !o.parts.is_empty())
            .ok_or_else(|| "Hãy chạy Cắt mô hình trước khi xuất file.".into())
    }
}

impl SplitOutput {
    pub fn export_parts(&self, smooth: bool) -> Cow<'_, [PartMesh]> {
        if self.surface || !smooth {
            return Cow::Borrowed(&self.parts);
        }
        let mut parts = self.parts.clone();
        for p in &mut parts {
            p.mesh.smooth_surface(4);
        }
        Cow::Owned(parts)
    }
}

pub(super) fn check_destination(source: Option<&Path>, dest: &Path) -> Result<(), String> {
    let Some(source) = source else { return Ok(()) };
    if dest.try_exists().map_err(|e| e.to_string())? {
        let src = source.canonicalize().map_err(|e| e.to_string())?;
        let dst = dest.canonicalize().map_err(|e| e.to_string())?;
        if src == dst || src.as_os_str().eq_ignore_ascii_case(dst.as_os_str()) {
            return Err("Hãy chọn tên khác, không ghi đè lên mô hình gốc.".into());
        }
    }
    Ok(())
}

impl From<&SurfaceSeam> for CutSpecDto {
    fn from(seam: &SurfaceSeam) -> Self {
        Self {
            closed_contour: true,
            stroke: Some(seam.points.iter().map(Vec3::to_array).collect()),
            stroke_kind: Some("seam".into()),
            ..Self::from(&seam.spec)
        }
    }
}

pub(super) fn cut_items(mut cuts: Vec<CutSpecDto>) -> Result<(bool, Vec<MultiCutItem>), String> {
    cuts.retain(|c| c.enabled);
    if cuts.is_empty() {
        return Err("Chọn ít nhất một đường tách.".into());
    }
    let surface = cuts
        .iter()
        .any(|c| c.stroke_kind.as_deref() == Some("seam"));
    let mut items = Vec::with_capacity(cuts.len());
    for mut c in cuts {
        let points: Vec<_> = c
            .stroke
            .take()
            .unwrap_or_default()
            .into_iter()
            .map(Vec3::from)
            .collect();
        if surface {
            if c.stroke_kind.as_deref() != Some("seam") {
                return Err("Không kết hợp đường tách bề mặt với kiểu cắt khác.".into());
            }
            if !c.closed_contour
                || c.allow_unjointed
                || !(4..=128).contains(&points.len())
                || !points.iter().all(|p| p.is_finite())
                || Vec3::from(c.normal).try_normalize().is_none()
                || !matches!(c.joint.as_str(), "keyed" | "tapered")
                || ![c.radial_clear, c.axial_clear, c.min_wall]
                    .iter()
                    .all(|x| x.is_finite() && *x > 0.)
                || !c.chamfer.is_finite()
                || c.chamfer < 0.
            {
                return Err(format!(
                    "{}: kiểm tra vòng kín, kiểu chốt và kích thước khớp.",
                    c.label
                ));
            }
            items.push(MultiCutItem::Seam(SurfaceSeam {
                spec: c.into(),
                points,
            }));
        } else if !matches!(c.stroke_kind.as_deref(), None | Some("ring" | "patch")) {
            return Err("Kiểu đường cắt không được hỗ trợ.".into());
        } else if c.closed_contour {
            if points.len() < 3 {
                return Err("Vòng kín cần ít nhất ba điểm.".into());
            }
            let normals = c
                .stroke_normals
                .take()
                .unwrap_or_default()
                .into_iter()
                .map(Vec3::from)
                .collect();
            items.push(MultiCutItem::Contour(ContourCut {
                spec: c.into(),
                points,
                normals,
            }));
        } else {
            items.push(MultiCutItem::Plane {
                allow_unjointed: c.allow_unjointed,
                spec: CutSpec::from(c),
            });
        }
    }
    Ok((surface, items))
}

pub(super) const BED: [f32; 3] = [260., 260., 255.];

pub(super) fn prepare_multi(
    mut result: MultiSplitResult,
    surface: bool,
    arrange_plate: bool,
    result_id: u64,
) -> Result<(MultiSplitResponseDto, SplitOutput), String> {
    if surface {
        let mut order = result.assembly_order.clone();
        order.sort_unstable();
        if !result.all_watertight
            || result.reports.is_empty()
            || result.parts.len() != result.reports.len() + 1
            || !order.into_iter().eq(1..result.parts.len())
            || result
                .reports
                .iter()
                .any(|r| !r.min_wall_ok || r.joints.len() != 1)
        {
            return Err("Không thể xác nhận đủ cặp chốt và lỗ lắp.".into());
        }
    }
    // The inspector and viewport use the source frame, including for arranged exports.
    let preview_parts = build_multi_preview_parts(&result.parts, surface);
    if surface && arrange_plate {
        arrange_surface_parts(&mut result, BED)?;
    }
    let dto = MultiSplitResponseDto {
        result_id,
        assembly_order: result.assembly_order,
        part_count: result.parts.len(),
        all_watertight: result.all_watertight,
        warnings: result.warnings,
        reports: result.reports.iter().map(split_report_to_dto).collect(),
        preview_parts,
    };
    let parts = result.parts.into_iter().map(|p| p.part).collect();
    Ok((
        dto,
        SplitOutput {
            parts,
            colors: None,
            surface,
        },
    ))
}

/// See previewPacket in the UI. Keep the floats aligned for zero-copy typed
/// arrays in the webview, and serialize only small metadata fields as JSON.
pub(super) fn preview_packet<T: Serialize>(
    mut result: T,
    parts: impl FnOnce(&mut T) -> &mut [PreviewPartDto],
) -> Result<Vec<u8>, String> {
    let parts = parts(&mut result);
    let mut sizes = Vec::with_capacity(parts.len());
    let mut bytes = Vec::new();
    for part in parts {
        let arrays = [
            std::mem::take(&mut part.positions),
            part.normals.take().unwrap_or_default(),
            part.vertex_colors.take().unwrap_or_default(),
        ];
        sizes.push(arrays.each_ref().map(Vec::len));
        for array in arrays {
            bytes.reserve(array.len() * 4);
            for value in array {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
    }
    let start = bytes.len();
    serde_json::to_writer(&mut bytes, &(result, sizes)).map_err(|e| e.to_string())?;
    let len = u32::try_from(bytes.len() - start).map_err(|_| "Preview metadata too large")?;
    bytes.extend_from_slice(&len.to_le_bytes());
    Ok(bytes)
}
