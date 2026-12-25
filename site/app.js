const I18N = {
  vi: {
    navPreset: "Preset 7.3",
    navSplit: "Tách khớp 3D",
    navCost: "Chi phí VN",
    navDownload: "Tải xuống",
    heroTitle: "Chuẩn bị file in 3D chính xác cho Creality SPARKX i7.",
    heroLead:
      "Thả file .3mf, .stl hoặc .obj để phân tích hình học, xuất preset Creality Print 7.3 dễ tháo support, tách khớp đa mảnh kín khối và tính đúng tiền nhựa lẫn tiền điện EVN.",
    downloadBtn: "Tải cho Windows (.exe)",
    sourceBtn: "Xem mã nguồn",
    heroMeta:
      "Windows 10/11 · File độc lập ~6.6 MB (Rust + Tauri v2) · Tự động cập nhật từ GitHub Releases",
    presetTitle: "Preset sinh từ hình học thật, support bóc sạch không phá tóc mô hình.",
    presetDesc:
      "Thay vì dùng một bộ thông số chung, app đọc toàn bộ lưới tam giác trong file .3mf để nhận diện tượng chi tiết cao, lược răng mảnh hay vỏ kỹ thuật, rồi tự áp tốc độ overhang, lớp tiếp xúc support và quạt làm mát 100% đúng chuẩn Creality Print 7.3.",
    specFigurineDt: "Tượng tóc chi tiết (Goku 159 mm)",
    specCombDt: "Lược / Răng mảnh",
    specMeshDt: "Mesh nặng ≥ 500k tam giác",
    splitTitle: "Tách khớp 3D kín khối, lắp khít không hở sau khi in.",
    splitDesc:
      "Kéo thanh trượt dưới đây để so sánh trực tiếp mô hình Goku 1,45 triệu tam giác trước và sau khi tách bằng khớp chốt khóa chữ D chống xoay. Nửa trên tự động xoay úp phẳng lên bàn in và đã kiểm chứng kín khối (watertight) trong SolidCraft.",
    beforeTag: "Trước khi tách",
    afterTag: "Sau khi tách (KeyedPeg)",
    vWatertight: "Kín khối (SolidCraft)",
    vVolErr: "Sai số thể tích",
    vGap: "Khe hở mặt cắt",
    vDepth: "Chiều sâu chốt khóa",
    p25Title: "Chạm thẳng lên vai, cổ hoặc chân để đặt vùng cắt cục bộ.",
    p25Desc:
      "Với mô hình toàn thân có tay chân, bạn không cần nhập tọa độ phức tạp: bật chế độ Chạm lên 3D và click đúng khớp muốn tách. Đĩa cắt cục bộ chỉ cắt đứt riêng nhánh nằm trong vòng tròn bán kính R, giữ nguyên phần thân còn lại kín khối và hỗ trợ cắt liên hoàn ra nhiều mảnh.",
    p25Li1: "Tự động gợi ý các điểm thắt cổ chai (cổ, eo, vai trái/phải) chỉ với 1 click",
    p25Li2: "3 kiểu khớp: Chốt côn tự định tâm, Chốt khóa chữ D, Đuôi én khóa trượt",
    p25Li3: "Xuất trực tiếp file .3mf đã xếp bàn in hoặc mở sang SolidCraft",
    costTitle: "Biết ngay chi phí từng bản in theo giá nhựa Việt Nam & biểu giá điện EVN.",
    costDesc:
      "Tự động đọc số gram nhựa và giờ in từ Slicer CLI (OrcaSlicer / Bambu Studio / PrusaSlicer) hoặc metadata .3mf, fallback về ước tính hình học hiệu chuẩn khi chỉ có Creality Print GUI.",
    priceMore: "+ 10 loại nhựa khác & Điện EVN 5 bậc + VAT",
    dlTitle: "Cài một lần, tự động cập nhật khi có phiên bản mới.",
    dlDesc:
      "Chuyển nhanh giữa giao diện Sáng ấm và Tối sâu, song ngữ Việt/Anh. Khi có bản phát hành mới trên GitHub Releases, ứng dụng tự thông báo, tải tệp thực thi mới và khởi động lại mà không cần cài thủ công.",
    downloadLatest: "Tải Invora Print Studio mới nhất",
    allReleases: "Lịch sử phiên bản",
  },
  en: {
    navPreset: "Preset 7.3",
    navSplit: "3D Splitting",
    navCost: "Costing",
    navDownload: "Download",
    heroTitle: "Precision 3D print prep built for Creality SPARKX i7.",
    heroLead:
      "Drop any .3mf, .stl, or .obj file to analyze geometry, generate easy-peel Creality Print 7.3 presets, split multi-part watertight joints, and calculate real filament and electricity costs.",
    downloadBtn: "Download for Windows (.exe)",
    sourceBtn: "View source",
    heroMeta:
      "Windows 10/11 · Standalone ~6.6 MB binary (Rust + Tauri v2) · Auto-updates via GitHub Releases",
    presetTitle: "Geometry-driven presets with clean breakaway supports.",
    presetDesc:
      "Instead of generic defaults, Invora reads every triangle in your .3mf to distinguish fine figurines, thin comb teeth, and enclosures — tuning overhang slowdowns, tree-slim supports, and 100% interface cooling valid against Creality Print 7.3.",
    specFigurineDt: "Intricate figurine (Goku 159 mm)",
    specCombDt: "Comb / Thin teeth",
    specMeshDt: "Dense mesh ≥ 500k triangles",
    splitTitle: "Watertight 3D joint splitting that assembles without gaps.",
    splitDesc:
      "Drag the handle below to compare the 1.45M-triangle Goku bust before and after splitting with an anti-rotation D-keyed peg. Part B flips flat onto the build plate automatically and is verified closed and watertight in SolidCraft.",
    beforeTag: "Before split",
    afterTag: "After split (KeyedPeg)",
    vWatertight: "Mesh integrity (SolidCraft)",
    vVolErr: "Volume error",
    vGap: "Cut cap gap",
    vDepth: "Interlock depth",
    p25Title: "Click directly on a shoulder, neck, or limb to place a local cut disc.",
    p25Desc:
      "For full-body models with arms and legs, turn on Click on 3D and click the exact joint. Local circular cuts sever only the branch inside radius R — leaving the torso untouched and watertight — and support sequential multi-part cuts.",
    p25Li1: "One-click Auto Suggest detects neck, waist, and left/right shoulder bottlenecks",
    p25Li2: "Three joint types: Tapered Peg, Anti-rotation Keyed Peg, and Z-undercut Dovetail",
    p25Li3: "Export plate-arranged .3mf directly or launch straight into SolidCraft",
    costTitle: "Know exact print cost from Vietnam filament pricing and EVN tariffs.",
    costDesc:
      "Reads actual grams and print hours from Slicer CLI (OrcaSlicer / Bambu Studio / PrusaSlicer) or embedded .3mf metadata, with a calibrated geometric fallback when only Creality Print GUI is installed.",
    priceMore: "+ 10 more filaments & 5-tier EVN electricity + VAT",
    dlTitle: "Install once, update automatically from GitHub Releases.",
    dlDesc:
      "Switch smoothly between Warm Light and Dark Studio modes in Vietnamese or English. Whenever a new GitHub Release ships, the app notifies you, downloads the verified binary, and relaunches cleanly.",
    downloadLatest: "Download latest Invora Print Studio",
    allReleases: "Release history",
  },
};

// Language switching
document.querySelectorAll(".lang-btn").forEach((btn) => {
  btn.addEventListener("click", () => {
    const lang = btn.dataset.lang;
    document.documentElement.lang = lang;
    document.querySelectorAll(".lang-btn").forEach((b) => b.classList.toggle("active", b === btn));
    const dict = I18N[lang];
    document.querySelectorAll("[data-i18n]").forEach((el) => {
      const key = el.dataset.i18n;
      if (dict[key]) el.textContent = dict[key];
    });
  });
});

// Interactive Before / After comparison slider
const stage = document.getElementById("compare-stage");
const overlay = document.getElementById("compare-overlay");
const divider = document.getElementById("compare-divider");
let pct = 50;
let dragging = false;

function setSplit(nextPct) {
  pct = Math.max(5, Math.min(95, nextPct));
  overlay.style.clipPath = `inset(0 ${100 - pct}% 0 0)`;
  divider.style.left = `${pct}%`;
  divider.setAttribute("aria-valuenow", String(Math.round(pct)));
}

function pointerToPct(clientX) {
  const rect = stage.getBoundingClientRect();
  return ((clientX - rect.left) / rect.width) * 100;
}

stage.addEventListener("pointerdown", (e) => {
  dragging = true;
  stage.setPointerCapture(e.pointerId);
  setSplit(pointerToPct(e.clientX));
});

stage.addEventListener("pointermove", (e) => {
  if (!dragging) return;
  setSplit(pointerToPct(e.clientX));
});

stage.addEventListener("pointerup", () => {
  dragging = false;
});

divider.addEventListener("keydown", (e) => {
  if (e.key === "ArrowLeft") setSplit(pct - 5);
  if (e.key === "ArrowRight") setSplit(pct + 5);
});

// Live GitHub Releases version & direct .exe link
fetch("https://api.github.com/repos/devbaoo/invora-print-studio/releases/latest")
  .then((r) => (r.ok ? r.json() : null))
  .then((rel) => {
    if (!rel) return;
    const verEl = document.getElementById("release-ver");
    if (verEl && rel.tag_name) verEl.textContent = rel.tag_name;
    const exe = (rel.assets || []).find((a) => a.name && a.name.endsWith(".exe"));
    const targetUrl = exe ? exe.browser_download_url : rel.html_url;
    if (targetUrl) {
      ["hero-download-btn", "footer-download-btn"].forEach((id) => {
        const a = document.getElementById(id);
        if (a) a.href = targetUrl;
      });
    }
  })
  .catch(() => {});
