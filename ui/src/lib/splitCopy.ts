import type { Lang } from './types';

// Engine labels are stable identifiers. Preserve custom labels verbatim.
const seams = new Map([
  ['Neck', ['Gốc cổ', 'Neck base', 'Head']],
  ['Right shoulder', ['Vai phải', 'Right shoulder', 'Right arm']],
  ['Left shoulder', ['Vai trái', 'Left shoulder', 'Left arm']],
  ['Right hip', ['Hông phải', 'Right hip', 'Right leg']],
  ['Left hip', ['Hông trái', 'Left hip', 'Left leg']],
  ['Manual seam', ['Đường tự vẽ', 'Manual seam']],
]);
const parts = new Map([
  ['Torso', 'Thân'], ['Head', 'Đầu và cổ'], ['Right arm', 'Tay phải'], ['Left arm', 'Tay trái'],
  ['Right leg', 'Chân phải'], ['Left leg', 'Chân trái'], ['Manual seam', 'Đường tự vẽ'],
]);

export function seamName(label: string, lang: Lang) {
  return seams.get(label)?.[lang === 'vi' ? 0 : 1] ?? label;
}
export function partName(label: string, lang: Lang) {
  if (lang === 'vi') return parts.get(label) ?? label;
  return label === 'Head' ? 'Head and neck' : label;
}
export function seamPart(label: string, lang: Lang) {
  const name = seams.get(label)?.[2];
  return name ? partName(name, lang) : '';
}
export function splitNumber(value: number, lang: Lang, digits = 2) {
  const text = value.toFixed(digits);
  return lang === 'vi' ? text.replace('.', ',') : text;
}

export function splitCopy(lang: Lang) {
  const vi = lang === 'vi';
  return {
    title: vi ? 'Đường cắt' : 'Cut lines',
    collapse: vi ? 'Thu gọn bảng' : 'Collapse inspector',
    suggest: vi ? 'Gợi ý tự động' : 'Auto suggest',
    draw: vi ? 'Vẽ đường' : 'Draw seam',
    empty: vi ? 'Tìm đường cắt theo bề mặt hoặc tự vẽ trên mô hình.' : 'Find seams automatically or draw one on the model.',
    drawing: vi ? 'Đặt ít nhất 4 điểm trên bề mặt. Nhấp lại điểm đầu để khép kín đường.' : 'Place at least 4 points on the surface. Click the first point to close the loop.',
    mixed: vi ? 'Tắt các đường cắt phẳng và mảng vẽ trước khi tách theo bề mặt.' : 'Disable planes and painted cuts before previewing surface seams.',
    count: (n: number, surface: boolean) => vi ? `${n} đường ${surface ? 'theo bề mặt' : 'cắt'}` : `${n} ${surface ? 'surface seam' : 'cut'}${n === 1 ? '' : 's'}`,
    hide: vi ? 'Ẩn' : 'Hide', show: vi ? 'Hiện' : 'Show',
    showAll: vi ? 'Hiện tất cả' : 'Show all',
    include: vi ? 'Dùng đường này' : 'Include this cut',
    off: vi ? 'Đã tắt' : 'Off',
    point: vi ? 'Điểm' : 'Point',
    pointHint: vi ? 'Kéo một điểm trên mô hình để chỉnh đường cắt.' : 'Drag a point on the model to adjust the seam.',
    reset: vi ? 'Đặt lại đường cắt' : 'Reset seam',
    removePoint: vi ? 'Xóa điểm' : 'Remove point',
    movePoint: vi ? 'Dịch điểm' : 'Move point',
    moveHint: vi ? 'Dịch theo trục lắp, tối đa 5 mm mỗi lần.' : 'Move along the insertion axis by up to 5 mm at a time.',
    isolate: vi ? 'Chỉ xem' : 'Isolate',
    isolateCut: vi ? 'Chỉ xem phần này' : 'Isolate this part',
    exitSolo: vi ? 'Thoát chế độ xem riêng' : 'Exit isolation',
    joint: vi ? 'Khớp nối' : 'Connector',
    style: vi ? 'Kiểu chốt' : 'Peg type',
    radial: vi ? 'Độ hở mỗi bên' : 'Clearance per side',
    axial: vi ? 'Độ hở đáy lỗ' : 'Socket end clearance',
    shared: vi ? 'Độ hở áp dụng cho mọi khớp.' : 'Clearances apply to all joints.',
    legacy: vi ? 'Mặt phẳng và vùng vẽ' : 'Planes and painted cuts',
    planar: vi ? 'Gợi ý mặt phẳng' : 'Suggest planes',
    arrange: vi ? 'Xếp lên bàn in khi xuất' : 'Arrange on plate for export',
    preview: vi ? 'Xem trước' : 'Preview',
    previewN: (n: number) => vi ? `Xem trước ${n} phần` : `Preview ${n} parts`,
    assembled: vi ? 'Ghép lại' : 'Assembled',
    apart: vi ? 'Tách rời' : 'Exploded',
    distance: vi ? 'Khoảng tách' : 'Separation',
    parts: (n: number) => vi ? `${n} phần` : `${n} part${n === 1 ? '' : 's'}`,
    pair: vi ? 'Xem chốt và lỗ' : 'Inspect peg and socket',
    peg: vi ? 'Chốt' : 'Peg', socket: vi ? 'Lỗ' : 'Socket',
    markers: vi ? 'Hiện vị trí khớp' : 'Show joint markers',
    back: vi ? 'Sửa đường cắt' : 'Edit cuts',
    measured: vi ? 'Số đo khớp' : 'Joint measurements',
    order: vi ? 'Thứ tự lắp' : 'Assembly order',
    depth: vi ? 'sâu' : 'depth',
    openMesh: vi ? 'Có phần chưa kín khối.' : 'Some parts are not watertight.',
    blocked: vi ? 'Chưa thể xuất. Kiểm tra lại đường cắt và khớp nối.' : 'Export unavailable. Check the cuts and connectors.',
    fitNote: vi ? 'Số đo trên mô hình, chưa thử lắp bản in.' : 'Model measurements only. Printed fit has not been tested.',
  };
}
