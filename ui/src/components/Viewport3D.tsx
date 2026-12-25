import React, { useEffect, useRef, useState } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { Grid3x3, Layers, Maximize2, RotateCcw, SplitSquareVertical } from "lucide-react";
import type { CutSpecDto, JointSiteDto, Lang, PreviewPartDto, ThemeMode } from "../lib/types";
import { COPY } from "../lib/i18n";

interface Viewport3DProps {
  parts: PreviewPartDto[];
  splitParts: PreviewPartDto[] | null;
  showSplit: boolean;
  onToggleSplitView: (v: boolean) => void;
  joints: JointSiteDto[];
  explodeMm: number;
  onExplodeChange: (mm: number) => void;
  cutPlaneZ: number | null; // measured from model bottom in mm
  modelMinZ: number;
  theme: ThemeMode;
  lang: Lang;
  cutSpecs?: CutSpecDto[];
  selectedCutId?: number | null;
  pickMode?: boolean;
  onPickCutPoint?: (
    cadPoint: [number, number, number],
    cadNormal: [number, number, number],
  ) => void;
  loading?: boolean;
  children?: React.ReactNode; // empty state overlay
}

const PLATE_MM = 260;
const PART_COLORS_LIGHT = [0xd8d3c6, 0x52779b, 0x5f856e, 0xb86f52, 0xc7a35a, 0x846a8c];
const PART_COLORS_DARK = [0xc8c3b8, 0x678cb0, 0x709980, 0xc97f62, 0xd4b068, 0x997da1];

export const Viewport3D: React.FC<Viewport3DProps> = ({
  parts,
  splitParts,
  showSplit,
  onToggleSplitView,
  joints,
  explodeMm,
  onExplodeChange,
  cutPlaneZ,
  modelMinZ,
  theme,
  lang,
  cutSpecs = [],
  selectedCutId = null,
  pickMode = false,
  onPickCutPoint,
  loading,
  children,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [wireframe, setWireframe] = useState(false);
  const [showPlate, setShowPlate] = useState(true);

  const sceneRef = useRef<THREE.Scene | null>(null);
  const cameraRef = useRef<THREE.PerspectiveCamera | null>(null);
  const controlsRef = useRef<OrbitControls | null>(null);
  const modelGroupRef = useRef<THREE.Group | null>(null);
  const plateGroupRef = useRef<THREE.Group | null>(null);
  const cutPlaneRef = useRef<THREE.Mesh | null>(null);
  const jointGroupRef = useRef<THREE.Group | null>(null);
  const discGroupRef = useRef<THREE.Group | null>(null);
  const partMeshesRef = useRef<{ mesh: THREE.Mesh; dir: [number, number, number] }[]>([]);
  const pickRef = useRef({ pickMode, showSplit, onPickCutPoint });
  pickRef.current = { pickMode, showSplit, onPickCutPoint };
  const frameTargetRef = useRef<{ center: THREE.Vector3; radius: number }>({
    center: new THREE.Vector3(0, 40, 0),
    radius: 120,
  });

  const t = COPY[lang].viewport;
  const activeParts = showSplit && splitParts && splitParts.length > 0 ? splitParts : parts;

  // Initialize Three.js scene once
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;

    const scene = new THREE.Scene();
    sceneRef.current = scene;

    const camera = new THREE.PerspectiveCamera(
      38,
      Math.max(el.clientWidth, 1) / Math.max(el.clientHeight, 1),
      0.5,
      4000,
    );
    camera.position.set(175, 145, 210);
    cameraRef.current = camera;

    const renderer = new THREE.WebGLRenderer({
      antialias: true,
      alpha: false,
      powerPreference: "high-performance",
    });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setSize(el.clientWidth, el.clientHeight);
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.08;
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    el.appendChild(renderer.domElement);

    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.dampingFactor = 0.08;
    controls.maxDistance = 1400;
    controls.minDistance = 20;
    controls.target.set(0, 45, 0);
    controlsRef.current = controls;

    // 3-point warm studio lighting
    const hemi = new THREE.HemisphereLight(0xfffdf8, 0x7c786e, 0.85);
    scene.add(hemi);

    const keyLight = new THREE.DirectionalLight(0xfff8ee, 1.45);
    keyLight.position.set(180, 320, 210);
    keyLight.castShadow = true;
    keyLight.shadow.mapSize.set(1024, 1024);
    keyLight.shadow.camera.near = 20;
    keyLight.shadow.camera.far = 900;
    const d = 180;
    keyLight.shadow.camera.left = -d;
    keyLight.shadow.camera.right = d;
    keyLight.shadow.camera.top = d;
    keyLight.shadow.camera.bottom = -d;
    keyLight.shadow.bias = -0.0005;
    scene.add(keyLight);

    const fillLight = new THREE.DirectionalLight(0xdce7f5, 0.55);
    fillLight.position.set(-220, 140, -140);
    scene.add(fillLight);

    const rimLight = new THREE.DirectionalLight(0xffe6c2, 0.45);
    rimLight.position.set(-60, 180, -240);
    scene.add(rimLight);

    // Build plate group (260 x 260 mm SPARKX i7)
    const plateGroup = new THREE.Group();
    const plateGeo = new THREE.PlaneGeometry(PLATE_MM, PLATE_MM);
    const plateMat = new THREE.MeshStandardMaterial({
      color: 0xe3e0d7,
      roughness: 0.92,
      metalness: 0.02,
      polygonOffset: true,
      polygonOffsetFactor: 2,
      polygonOffsetUnits: 2,
    });
    const plateMesh = new THREE.Mesh(plateGeo, plateMat);
    plateMesh.rotation.x = -Math.PI / 2;
    plateMesh.receiveShadow = true;
    plateMesh.name = "plate_surface";
    plateGroup.add(plateMesh);

    const grid = new THREE.GridHelper(PLATE_MM, 26, 0xbcb7aa, 0xd4d0c5);
    grid.position.y = 0.08;
    grid.name = "plate_grid";
    plateGroup.add(grid);

    const borderGeo = new THREE.EdgesGeometry(new THREE.BoxGeometry(PLATE_MM, 0.4, PLATE_MM));
    const borderMat = new THREE.LineBasicMaterial({ color: 0xc86d14, transparent: true, opacity: 0.45 });
    const border = new THREE.LineSegments(borderGeo, borderMat);
    border.position.y = 0.1;
    plateGroup.add(border);

    scene.add(plateGroup);
    plateGroupRef.current = plateGroup;

    // Model group
    const modelGroup = new THREE.Group();
    scene.add(modelGroup);
    modelGroupRef.current = modelGroup;

    // Joint markers group
    const jointGroup = new THREE.Group();
    scene.add(jointGroup);
    jointGroupRef.current = jointGroup;

    const discGroup = new THREE.Group();
    scene.add(discGroup);
    discGroupRef.current = discGroup;

    // Cut plane preview mesh
    const cutGeo = new THREE.PlaneGeometry(170, 170);
    const cutMat = new THREE.MeshBasicMaterial({
      color: 0xd97706,
      transparent: true,
      opacity: 0.22,
      side: THREE.DoubleSide,
      depthWrite: false,
    });
    const cutMesh = new THREE.Mesh(cutGeo, cutMat);
    cutMesh.rotation.x = -Math.PI / 2;
    cutMesh.visible = false;
    const cutEdges = new THREE.LineSegments(
      new THREE.EdgesGeometry(cutGeo),
      new THREE.LineBasicMaterial({ color: 0xd97706, transparent: true, opacity: 0.85 }),
    );
    cutMesh.add(cutEdges);
    scene.add(cutMesh);
    cutPlaneRef.current = cutMesh;

    let rafId = 0;
    const animate = () => {
      rafId = requestAnimationFrame(animate);
      controls.update();
      renderer.render(scene, camera);
    };
    animate();

    const ro = new ResizeObserver(() => {
      if (!el) return;
      const w = Math.max(el.clientWidth, 1);
      const h = Math.max(el.clientHeight, 1);
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      renderer.setSize(w, h);
    });
    ro.observe(el);

    return () => {
      cancelAnimationFrame(rafId);
      ro.disconnect();
      controls.dispose();
      renderer.dispose();
      if (renderer.domElement.parentNode === el) {
        el.removeChild(renderer.domElement);
      }
    };
  }, []);

  // Update theme colors in scene
  useEffect(() => {
    const scene = sceneRef.current;
    const plateGroup = plateGroupRef.current;
    if (!scene || !plateGroup) return;

    const bgHex = theme === "dark" ? 0x151412 : 0xebe9e2;
    scene.background = new THREE.Color(bgHex);

    const surface = plateGroup.getObjectByName("plate_surface") as THREE.Mesh | undefined;
    if (surface && surface.material instanceof THREE.MeshStandardMaterial) {
      surface.material.color.setHex(theme === "dark" ? 0x1d1c19 : 0xe3e0d7);
    }
    const oldGrid = plateGroup.getObjectByName("plate_grid");
    if (oldGrid) plateGroup.remove(oldGrid);
    const nextGrid = new THREE.GridHelper(
      PLATE_MM,
      26,
      theme === "dark" ? 0x3a3730 : 0xb8b3a6,
      theme === "dark" ? 0x262420 : 0xd3cfc4,
    );
    nextGrid.position.y = 0.08;
    nextGrid.name = "plate_grid";
    plateGroup.add(nextGrid);
  }, [theme]);

  // Toggle plate visibility
  useEffect(() => {
    if (plateGroupRef.current) {
      plateGroupRef.current.visible = showPlate;
    }
  }, [showPlate]);

  // Rebuild meshes when activeParts change
  useEffect(() => {
    const group = modelGroupRef.current;
    const camera = cameraRef.current;
    const controls = controlsRef.current;
    if (!group) return;

    // Dispose old meshes
    while (group.children.length > 0) {
      const child = group.children[0] as THREE.Mesh;
      group.remove(child);
      child.geometry?.dispose();
      if (Array.isArray(child.material)) {
        child.material.forEach((m) => m.dispose());
      } else {
        child.material?.dispose();
      }
    }
    partMeshesRef.current = [];

    if (activeParts.length === 0) return;

    // Compute combined CAD bbox to center X/Y on plate and rest min Z on y=0
    let minX = Infinity,
      minY = Infinity,
      minZ = Infinity;
    let maxX = -Infinity,
      maxY = -Infinity,
      maxZ = -Infinity;
    for (const p of activeParts) {
      minX = Math.min(minX, p.bbox_min[0]);
      minY = Math.min(minY, p.bbox_min[1]);
      minZ = Math.min(minZ, p.bbox_min[2]);
      maxX = Math.max(maxX, p.bbox_max[0]);
      maxY = Math.max(maxY, p.bbox_max[1]);
      maxZ = Math.max(maxZ, p.bbox_max[2]);
    }
    const cx = 0.5 * (minX + maxX);
    const cy = 0.5 * (minY + maxY);
    const zBase = minZ;

    const palette = theme === "dark" ? PART_COLORS_DARK : PART_COLORS_LIGHT;

    for (const part of activeParts) {
      const raw = part.positions;
      const converted = new Float32Array(raw.length);
      // Map CAD (x, y, z) -> Three.js (x - cx, z - zBase, -(y - cy))
      for (let i = 0; i < raw.length; i += 3) {
        converted[i] = raw[i] - cx;
        converted[i + 1] = raw[i + 2] - zBase;
        converted[i + 2] = -(raw[i + 1] - cy);
      }
      const geo = new THREE.BufferGeometry();
      geo.setAttribute("position", new THREE.BufferAttribute(converted, 3));
      geo.computeVertexNormals();

      const mat = new THREE.MeshStandardMaterial({
        color: palette[part.part_index % palette.length],
        roughness: 0.5,
        metalness: 0.07,
        wireframe,
      });
      const mesh = new THREE.Mesh(geo, mat);
      mesh.castShadow = true;
      mesh.receiveShadow = true;
      mesh.userData = { isPartB: part.is_part_b };
      group.add(mesh);
      partMeshesRef.current.push({ mesh, dir: part.explode_dir });
    }

    // Store centering offset on group for cut plane / joint dots
    group.userData = { cx, cy, zBase, sizeX: maxX - minX, sizeY: maxY - minY, sizeZ: maxZ - minZ };

    // Frame camera nicely
    const sizeX = maxX - minX;
    const sizeY = maxY - minY;
    const sizeZ = maxZ - minZ;
    const radius = Math.max(Math.hypot(sizeX, sizeY, sizeZ) * 0.5, 25);
    const center = new THREE.Vector3(0, sizeZ * 0.48, 0);
    frameTargetRef.current = { center, radius };

    if (camera && controls) {
      const dist = radius * 2.45;
      camera.position.set(dist * 0.72, center.y + dist * 0.48, dist * 0.78);
      controls.target.copy(center);
      controls.update();
    }
  }, [activeParts, theme]);

  // Update wireframe without rebuilding geometry
  useEffect(() => {
    const group = modelGroupRef.current;
    if (!group) return;
    group.traverse((obj) => {
      if (obj instanceof THREE.Mesh && obj.material instanceof THREE.MeshStandardMaterial) {
        obj.material.wireframe = wireframe;
      }
    });
  }, [wireframe]);

  // Update explode offset smoothly
  useEffect(() => {
    const k = showSplit ? explodeMm : 0;
    for (const { mesh, dir } of partMeshesRef.current) {
      // CAD (dx, dy, dz) -> Three.js (dx, dz, -dy)
      mesh.position.set(dir[0] * k, dir[2] * k, -dir[1] * k);
    }
  }, [explodeMm, showSplit, activeParts]);

  // Update joint markers
  useEffect(() => {
    const jGroup = jointGroupRef.current;
    const mGroup = modelGroupRef.current;
    if (!jGroup || !mGroup) return;

    while (jGroup.children.length > 0) {
      const c = jGroup.children[0] as THREE.Mesh;
      jGroup.remove(c);
      c.geometry?.dispose();
    }

    if (!showSplit || joints.length === 0) return;
    const { cx = 0, cy = 0, zBase = 0 } = mGroup.userData;
    const sphereGeo = new THREE.SphereGeometry(2.6, 18, 18);
    const sphereMat = new THREE.MeshStandardMaterial({
      color: 0xea9a2e,
      emissive: 0xc86d14,
      emissiveIntensity: 0.45,
      roughness: 0.3,
    });

    for (const j of joints) {
      const dot = new THREE.Mesh(sphereGeo, sphereMat);
      dot.position.set(j.center[0] - cx, j.center[2] - zBase + explodeMm * 0.5, -(j.center[1] - cy));
      jGroup.add(dot);
    }
  }, [joints, showSplit, explodeMm, activeParts]);

  // Update translucent cut plane preview
  useEffect(() => {
    const plane = cutPlaneRef.current;
    const mGroup = modelGroupRef.current;
    if (!plane) return;
    if (cutPlaneZ === null || activeParts.length === 0 || showSplit) {
      plane.visible = false;
      return;
    }
    const { sizeX = 120, sizeY = 120 } = mGroup?.userData ?? {};
    const span = Math.max(sizeX, sizeY, 60) * 1.28;
    plane.scale.set(span / 170, span / 170, 1);
    plane.position.y = Math.max(0.5, cutPlaneZ);
    plane.visible = true;
  }, [cutPlaneZ, modelMinZ, activeParts, showSplit]);

  // 3D cut discs for every enabled cut (original view only)
  useEffect(() => {
    const dg = discGroupRef.current;
    const mGroup = modelGroupRef.current;
    if (!dg || !mGroup) return;
    while (dg.children.length > 0) {
      const c = dg.children[0];
      dg.remove(c);
      c.traverse((o) => {
        if (o instanceof THREE.Mesh || o instanceof THREE.Line) {
          o.geometry?.dispose();
          (o.material as THREE.Material).dispose();
        }
      });
    }
    if (showSplit || activeParts.length === 0) return;
    const { cx = 0, cy = 0, zBase = 0, sizeX = 100, sizeY = 100 } = mGroup.userData;
    for (const cut of cutSpecs) {
      if (!cut.enabled) continue;
      const selected = cut.id === selectedCutId;
      const color = selected ? 0xd97706 : 0x9a6b32;
      const r = cut.radius_mm ?? Math.max(sizeX, sizeY) * 0.62;
      const n = new THREE.Vector3(cut.normal[0], cut.normal[2], -cut.normal[1]).normalize();
      const g = new THREE.Group();
      g.position.set(cut.origin[0] - cx, cut.origin[2] - zBase, -(cut.origin[1] - cy));
      g.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), n);
      const disc = new THREE.Mesh(
        new THREE.CircleGeometry(r, 48),
        new THREE.MeshBasicMaterial({
          color,
          transparent: true,
          opacity: selected ? 0.32 : 0.14,
          side: THREE.DoubleSide,
          depthWrite: false,
        }),
      );
      const ring = new THREE.Mesh(
        new THREE.RingGeometry(Math.max(r - 0.7, 0.1), r, 64),
        new THREE.MeshBasicMaterial({
          color,
          transparent: true,
          opacity: selected ? 0.95 : 0.55,
          side: THREE.DoubleSide,
          depthWrite: false,
        }),
      );
      g.add(disc, ring);
      // arrow along local +Z (= cut normal)
      g.add(new THREE.ArrowHelper(new THREE.Vector3(0, 0, 1), new THREE.Vector3(), Math.min(r * 0.5, 22) + 6, color, 5, 3));
      dg.add(g);
    }
  }, [cutSpecs, selectedCutId, showSplit, activeParts]);

  // Click-to-place: raycast on click (not on orbit drags)
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    let down: { x: number; y: number } | null = null;
    const onDown = (e: PointerEvent) => {
      down = { x: e.clientX, y: e.clientY };
    };
    const onUp = (e: PointerEvent) => {
      const d = down;
      down = null;
      const { pickMode: pm, showSplit: ss, onPickCutPoint: cb } = pickRef.current;
      if (!d || !pm || ss || !cb || e.button !== 0) return;
      if (Math.hypot(e.clientX - d.x, e.clientY - d.y) >= 5) return;
      const camera = cameraRef.current;
      const group = modelGroupRef.current;
      const canvas = el.querySelector("canvas");
      if (!camera || !group || !canvas) return;
      const rect = canvas.getBoundingClientRect();
      const ndc = new THREE.Vector2(
        ((e.clientX - rect.left) / rect.width) * 2 - 1,
        -((e.clientY - rect.top) / rect.height) * 2 + 1,
      );
      const rc = new THREE.Raycaster();
      rc.setFromCamera(ndc, camera);
      const hit = rc.intersectObjects(group.children, false)[0];
      if (!hit) return;
      const { cx = 0, cy = 0, zBase = 0 } = group.userData;
      const nrm = hit.face?.normal ?? new THREE.Vector3(0, 1, 0);
      cb(
        [hit.point.x + cx, -hit.point.z + cy, hit.point.y + zBase],
        [nrm.x, -nrm.z, nrm.y],
      );
    };
    el.addEventListener("pointerdown", onDown);
    el.addEventListener("pointerup", onUp);
    return () => {
      el.removeEventListener("pointerdown", onDown);
      el.removeEventListener("pointerup", onUp);
    };
  }, []);

  const handleResetCamera = () => {
    const camera = cameraRef.current;
    const controls = controlsRef.current;
    if (!camera || !controls) return;
    const { center, radius } = frameTargetRef.current;
    const dist = radius * 2.45;
    camera.position.set(dist * 0.72, center.y + dist * 0.48, dist * 0.78);
    controls.target.copy(center);
    controls.update();
  };

  return (
    <div
      className="relative flex-1 h-full overflow-hidden select-none"
      style={{ background: "var(--viewport-bg)" }}
      onDoubleClick={handleResetCamera}
    >
      <div ref={containerRef} className={`w-full h-full ${pickMode ? "cursor-crosshair" : "cursor-grab active:cursor-grabbing"}`}
      />

      {pickMode && !showSplit && (
        <div className="pointer-events-none absolute inset-x-0 top-4 flex justify-center px-4">
          <div
            className="px-3.5 py-1.5 rounded-full text-xs font-medium shadow-md border text-center"
            style={{
              background: "var(--studio-accent-soft)",
              borderColor: "var(--studio-accent)",
              color: "var(--studio-accent-ink)",
            }}
          >
            {lang === "vi"
              ? "Chạm trực tiếp vào cổ, vai, tay hoặc chân trên mô hình để đặt vùng cắt (ESC để thoát)"
              : "Click directly on the neck, shoulder, arm, or leg to place a cut disc (ESC to exit)"}
          </div>
        </div>
      )}

      {/* Loading shimmer badge */}
      {loading && (
        <div
          className="absolute top-4 left-4 flex items-center gap-2.5 px-3.5 py-2 rounded-full text-xs font-medium shadow-sm border"
          style={{
            background: "var(--studio-surface)",
            borderColor: "var(--studio-border)",
            color: "var(--studio-ink)",
          }}
        >
          <span
            className="w-2 h-2 rounded-full animate-pulse"
            style={{ background: "var(--studio-accent)" }}
          />
          {lang === "vi" ? "Đang nạp & phân tích hình học…" : "Loading & analyzing geometry…"}
        </div>
      )}

      {/* Empty state overlay */}
      {children}

      {/* Floating Bottom Viewport Toolbar (only when a model is loaded) */}
      {activeParts.length > 0 && (
        <div className="pointer-events-none absolute inset-x-0 bottom-4 flex flex-col items-center gap-2 px-4">
          <div
            className="pointer-events-auto flex flex-wrap items-center gap-1.5 px-2 py-1.5 rounded-full border shadow-md"
            style={{
              background: "var(--studio-surface)",
              borderColor: "var(--studio-border)",
            }}
          >
            {splitParts && splitParts.length > 0 && (
              <>
                <div
                  className="flex items-center p-0.5 rounded-full"
                  style={{ background: "var(--studio-well)" }}
                >
                  <button
                    type="button"
                    onClick={() => onToggleSplitView(false)}
                    className="studio-btn px-2.5 py-1 rounded-full text-xs font-medium"
                    style={{
                      background: !showSplit ? "var(--studio-surface)" : "transparent",
                      color: !showSplit ? "var(--studio-ink)" : "var(--studio-ink-secondary)",
                      boxShadow: !showSplit ? "0 1px 2px rgba(0,0,0,0.08)" : "none",
                    }}
                  >
                    {t.originalView}
                  </button>
                  <button
                    type="button"
                    onClick={() => onToggleSplitView(true)}
                    className="studio-btn px-2.5 py-1 rounded-full text-xs font-medium flex items-center gap-1"
                    style={{
                      background: showSplit ? "var(--studio-accent)" : "transparent",
                      color: showSplit ? "#ffffff" : "var(--studio-ink-secondary)",
                    }}
                  >
                    <SplitSquareVertical className="w-3.5 h-3.5" />
                    {t.splitView}
                  </button>
                </div>

                {showSplit && (
                  <div className="flex items-center gap-2 px-2">
                    <span className="text-[11px] font-medium" style={{ color: "var(--studio-ink-secondary)" }}>
                      {t.explode}
                    </span>
                    <input
                      type="range"
                      min={0}
                      max={60}
                      step={1}
                      value={explodeMm}
                      onChange={(e) => onExplodeChange(Number(e.target.value))}
                      className="studio-slider w-24"
                    />
                    <span className="font-mono-num text-[11px] w-11 text-right" style={{ color: "var(--studio-ink)" }}>
                      {explodeMm} mm
                    </span>
                  </div>
                )}

                <div className="w-px h-4 mx-0.5" style={{ background: "var(--studio-border)" }} />
              </>
            )}

            <button
              type="button"
              onClick={() => setWireframe((w) => !w)}
              className="studio-btn flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-medium"
              style={{
                background: wireframe ? "var(--studio-accent-soft)" : "transparent",
                color: wireframe ? "var(--studio-accent-ink)" : "var(--studio-ink-secondary)",
              }}
              title={t.wireframe}
            >
              <Grid3x3 className="w-3.5 h-3.5" />
              {t.wireframe}
            </button>

            <button
              type="button"
              onClick={() => setShowPlate((p) => !p)}
              className="studio-btn flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-medium"
              style={{
                background: showPlate ? "var(--studio-well)" : "transparent",
                color: showPlate ? "var(--studio-ink)" : "var(--studio-ink-secondary)",
              }}
              title={t.plate}
            >
              <Layers className="w-3.5 h-3.5" />
              {t.plate}
            </button>

            <button
              type="button"
              onClick={handleResetCamera}
              className="studio-btn flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-medium"
              style={{ color: "var(--studio-ink-secondary)" }}
              title={t.resetCam}
            >
              <RotateCcw className="w-3.5 h-3.5" />
              {t.resetCam}
            </button>
          </div>

          <div
            className="text-[11px] px-2.5 py-0.5 rounded-full"
            style={{ color: "var(--studio-ink-muted)" }}
          >
            {t.hint}
          </div>
        </div>
      )}
    </div>
  );
};
