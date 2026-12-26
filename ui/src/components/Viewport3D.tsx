import React, { useEffect, useRef, useState } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { Grid3x3, Layers, Maximize2, RotateCcw, SplitSquareVertical } from "lucide-react";
import type {
  CutSpecDto,
  JointSiteDto,
  Lang,
  PreviewPartDto,
  ThemeMode,
  ViewportTool,
} from "../lib/types";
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
  tool?: ViewportTool;
  onPickCutPoint?: (
    cadPoint: [number, number, number],
    cadNormal: [number, number, number],
  ) => void;
  onBrushStroke?: (
    points: [number, number, number][],
    normals: [number, number, number][],
    viewDir: [number, number, number],
    closedContour?: boolean,
  ) => void;
  onSelectCut?: (id: number) => void;
  onUpdateCut?: (id: number, patch: Partial<CutSpecDto>) => void;
  onBrushTooShort?: () => void;
  loading?: boolean;
  children?: React.ReactNode; // empty state overlay
}

const PLATE_MM = 260;
const PART_COLORS_LIGHT = [0xd8d3c6, 0x52779b, 0x5f856e, 0xb86f52, 0xc7a35a, 0x846a8c];
const PART_COLORS_DARK = [0xc8c3b8, 0x678cb0, 0x709980, 0xc97f62, 0xd4b068, 0x997da1];

function disposeGroup(g: THREE.Group) {
  while (g.children.length > 0) {
    const c = g.children[0];
    g.remove(c);
    if (c instanceof THREE.Mesh) {
      c.geometry.dispose();
      (c.material as THREE.Material).dispose();
    }
  }
}

type GizmoRole = "move-surface" | "move-normal" | "tilt";

interface GizmoDrag {
  cutId: number;
  role: GizmoRole;
  pointerId: number;
  planeNormal: THREE.Vector3;
  originThree: THREE.Vector3;
  startOriginCad: [number, number, number];
  startNormalCad: [number, number, number];
  startNormalThree: THREE.Vector3;
  gripDir: THREE.Vector3;
  radius: number;
  zBase: number;
}

interface DraftSeg {
  three: THREE.Vector3[];
  cad: [number, number, number][];
  nrm: [number, number, number][];
}

type BrushMode = "draw" | "erase";
const ERASE_RADIUS = 4.5;

const cloneSegs = (segs: DraftSeg[]): DraftSeg[] =>
  segs.map((s) => ({ three: [...s.three], cad: [...s.cad], nrm: [...s.nrm] }));

function buildStrokeTube(
  pts: THREE.Vector3[],
  color: number,
  opacity: number,
  closed = false,
): THREE.Mesh | null {
  if (pts.length < 2) return null;
  const curve = new THREE.CatmullRomCurve3(pts, closed);
  const geo = new THREE.TubeGeometry(curve, Math.min(pts.length * 3, 600), 0.9, 6, closed);
  const mesh = new THREE.Mesh(
    geo,
    new THREE.MeshBasicMaterial({ color, depthTest: false, transparent: true, opacity }),
  );
  mesh.renderOrder = 999;
  return mesh;
}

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
  tool = "orbit",
  onPickCutPoint,
  onBrushStroke,
  onSelectCut,
  onUpdateCut,
  onBrushTooShort,
  loading,
  children,
}) => {
  const activeParts = showSplit && splitParts && splitParts.length > 0 ? splitParts : parts;
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [wireframe, setWireframe] = useState(false);
  const [showPlate, setShowPlate] = useState(true);

  const [glError, setGlError] = useState<string | null>(null);

  const rendererRef = useRef<THREE.WebGLRenderer | null>(null);
  const sceneRef = useRef<THREE.Scene | null>(null);
  const cameraRef = useRef<THREE.PerspectiveCamera | null>(null);
  const controlsRef = useRef<OrbitControls | null>(null);
  const modelGroupRef = useRef<THREE.Group | null>(null);
  const plateGroupRef = useRef<THREE.Group | null>(null);
  const cutPlaneRef = useRef<THREE.Mesh | null>(null);
  const jointGroupRef = useRef<THREE.Group | null>(null);
  const discGroupRef = useRef<THREE.Group | null>(null);
  const partMeshesRef = useRef<{ mesh: THREE.Mesh; dir: [number, number, number] }[]>([]);
  const strokeGroupRef = useRef<THREE.Group | null>(null);
  const liveStrokeRef = useRef<THREE.Group | null>(null);
  const brushCursorRef = useRef<THREE.Group | null>(null);
  const orbitModRef = useRef(false);
  const drawingRef = useRef(false);
  const draftStrokesRef = useRef<DraftSeg[]>([]);
  const undoStackRef = useRef<DraftSeg[][]>([]);
  const [brushMode, setBrushMode] = useState<BrushMode>("draw");
  const [draftInfo, setDraftInfo] = useState({ pts: 0, strokes: 0, undo: 0 });
  const orbitDragRef = useRef(false);
  const pickRef = useRef({ tool, showSplit, brushMode, onPickCutPoint, onBrushStroke, onBrushTooShort });
  pickRef.current = { tool, showSplit, brushMode, onPickCutPoint, onBrushStroke, onBrushTooShort };

  // Rebuild the glowing draft tubes + dashed closing preview and sync counters
  const refreshDraft = () => {
    const segs = draftStrokesRef.current;
    const lg = liveStrokeRef.current;
    if (lg) {
      disposeGroup(lg);
      for (const s of segs) {
        const tube = buildStrokeTube(s.three, 0xf59e0b, 0.95);
        if (tube) lg.add(tube);
      }
      const all = segs.flatMap((s) => s.three);
      if (all.length >= 6) {
        const line = new THREE.Line(
          new THREE.BufferGeometry().setFromPoints([all[all.length - 1], all[0]]),
          new THREE.LineDashedMaterial({
            color: 0xfbbf24,
            dashSize: 2,
            gapSize: 1.5,
            depthTest: false,
            transparent: true,
            opacity: 0.7,
          }),
        );
        line.computeLineDistances();
        line.renderOrder = 998;
        lg.add(line);
      }
    }
    setDraftInfo({
      pts: segs.reduce((n, s) => n + s.cad.length, 0),
      strokes: segs.length,
      undo: undoStackRef.current.length,
    });
  };

  const clearDraft = () => {
    draftStrokesRef.current = [];
    undoStackRef.current = [];
    refreshDraft();
  };

  const undoDraft = () => {
    const prev = undoStackRef.current.pop();
    if (!prev) return;
    draftStrokesRef.current = prev;
    refreshDraft();
  };

  const confirmDraft = () => {
    const segs = draftStrokesRef.current.filter((s) => s.cad.length > 0);
    const cadPts = segs.flatMap((s) => s.cad);
    const cadNrms = segs.flatMap((s) => s.nrm);
    if (cadPts.length < 4) {
      onBrushTooShort?.();
      return;
    }
    const v = new THREE.Vector3();
    cameraRef.current?.getWorldDirection(v);
    const a = cadPts[cadPts.length - 1];
    const b = cadPts[0];
    const gap = Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    if (gap > 0.5) {
      const na = cadNrms[cadNrms.length - 1];
      const nb = cadNrms[0];
      const steps = Math.max(1, Math.round(gap / 3));
      for (let i = 1; i <= steps; i++) {
        const f = i / steps;
        cadPts.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f]);
        const m = new THREE.Vector3(
          na[0] + (nb[0] - na[0]) * f,
          na[1] + (nb[1] - na[1]) * f,
          na[2] + (nb[2] - na[2]) * f,
        ).normalize();
        cadNrms.push([m.x, m.y, m.z]);
      }
    }
    clearDraft();
    onBrushStroke?.(cadPts, cadNrms, [v.x, -v.z, v.y], true);
  };
  const draftActionsRef = useRef({ refreshDraft, clearDraft });
  draftActionsRef.current = { refreshDraft, clearDraft };
  const gizmoRef = useRef({ tool, showSplit, partCount: activeParts.length, cutSpecs, onSelectCut, onUpdateCut });
  gizmoRef.current = { tool, showSplit, partCount: activeParts.length, cutSpecs, onSelectCut, onUpdateCut };
  const suppressPickRef = useRef(false);
  const activeGizmoDragRef = useRef<GizmoDrag | null>(null);
  const [hoveredGizmo, setHoveredGizmo] = useState<GizmoRole | null>(null);
  const [activeDragState, setActiveDragState] = useState<{ cutId: number; role: GizmoRole } | null>(null);
  const [dragHud, setDragHud] = useState<{ zMm: number; tiltDeg: number } | null>(null);
  const frameTargetRef = useRef<{ center: THREE.Vector3; radius: number }>({
    center: new THREE.Vector3(0, 40, 0),
    radius: 120,
  });

  const t = COPY[lang].viewport;

  // Initialize Three.js scene once
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;

    // Create the renderer first so a WebGL failure leaves every scene ref null (dependent effects bail out).
    let renderer: THREE.WebGLRenderer;
    try {
      const probe = document.createElement("canvas");
      if (!(probe.getContext("webgl2") || probe.getContext("webgl"))) {
        throw new Error("WebGL unavailable");
      }
      renderer = new THREE.WebGLRenderer({
        antialias: true,
        alpha: false,
        powerPreference: "high-performance",
      });
    } catch (err) {
      setGlError(err instanceof Error ? err.message : String(err));
      return;
    }
    rendererRef.current = renderer;
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setSize(el.clientWidth, el.clientHeight);
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.08;
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    el.appendChild(renderer.domElement);

    const onContextLost = (e: Event) => {
      e.preventDefault();
      setGlError("WebGL context lost");
    };
    const onContextRestored = () => setGlError(null);
    renderer.domElement.addEventListener("webglcontextlost", onContextLost);
    renderer.domElement.addEventListener("webglcontextrestored", onContextRestored);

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

    const strokeGroup = new THREE.Group();
    scene.add(strokeGroup);
    strokeGroupRef.current = strokeGroup;
    const liveStroke = new THREE.Group();
    scene.add(liveStroke);
    liveStrokeRef.current = liveStroke;

    // 3D surface pen cursor (brush mode): dot + normal-aligned ring
    const brushCursor = new THREE.Group();
    const cursorMat = (color: number) =>
      new THREE.MeshBasicMaterial({ color, depthTest: false, transparent: true, side: THREE.DoubleSide });
    const penDot = new THREE.Mesh(new THREE.SphereGeometry(1.1, 16, 16), cursorMat(0xf97316));
    const penRing = new THREE.Mesh(new THREE.RingGeometry(2.0, 2.4, 40), cursorMat(0xffffff));
    penDot.renderOrder = 1002;
    penRing.renderOrder = 1002;
    brushCursor.add(penDot, penRing);
    brushCursor.visible = false;
    scene.add(brushCursor);
    brushCursorRef.current = brushCursor;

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
      if (rendererRef.current) renderer.render(scene, camera);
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
      renderer.domElement.removeEventListener("webglcontextlost", onContextLost);
      renderer.domElement.removeEventListener("webglcontextrestored", onContextRestored);
      renderer.dispose();
      rendererRef.current = null;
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
      if (part.normals && part.normals.length === converted.length) {
        const nrm = new Float32Array(part.normals.length);
        // CAD normal (nx, ny, nz) -> Three.js (nx, nz, -ny)
        for (let i = 0; i < nrm.length; i += 3) {
          nrm[i] = part.normals[i];
          nrm[i + 1] = part.normals[i + 2];
          nrm[i + 2] = -part.normals[i + 1];
        }
        geo.setAttribute("normal", new THREE.BufferAttribute(nrm, 3));
      } else {
        geo.computeVertexNormals();
      }

      let mat: THREE.MeshStandardMaterial;
      if (part.vertex_colors && part.vertex_colors.length === converted.length) {
        geo.setAttribute("color", new THREE.BufferAttribute(new Float32Array(part.vertex_colors), 3));
        mat = new THREE.MeshStandardMaterial({
          color: 0xffffff,
          vertexColors: true,
          roughness: 0.5,
          metalness: 0.07,
          wireframe,
        });
      } else {
        mat = new THREE.MeshStandardMaterial({
          color: part.color_hex
            ? new THREE.Color(part.color_hex)
            : palette[part.part_index % palette.length],
          roughness: 0.5,
          metalness: 0.07,
          wireframe,
        });
      }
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
      (c.material as THREE.Material | undefined)?.dispose();
    }

    // Joint markers are intentionally not rendered: floating orange spheres in the split view
    // were mistaken for stray cut markers.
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
    if (tool === "brush" || showSplit || activeParts.length === 0) return;
    const { cx = 0, cy = 0, zBase = 0, sizeX = 100, sizeY = 100, sizeZ = 100 } = mGroup.userData;
    const addGizmos = (g: THREE.Group, cut: CutSpecDto) => {
      const hot = (role: GizmoRole) =>
        hoveredGizmo === role || activeDragState?.role === role;
      const mk = (geo: THREE.BufferGeometry, color: number, role: GizmoRole) => {
        const m = new THREE.Mesh(
          geo,
          new THREE.MeshBasicMaterial({ color, depthTest: false, transparent: true, opacity: 0.95 }),
        );
        m.renderOrder = 1000;
        m.userData = { gizmoRole: role, cutId: cut.id };
        return m;
      };
      g.add(mk(new THREE.SphereGeometry(3.4, 16, 16), hot("move-surface") ? 0xfbbf24 : 0xf8fafc, "move-surface"));
      const normalCol = hot("move-normal") ? 0xfbbf24 : 0xf59e0b;
      const shaft = mk(new THREE.CylinderGeometry(1.2, 1.2, 18, 10), normalCol, "move-normal");
      shaft.rotation.x = Math.PI / 2;
      shaft.position.z = 19;
      const tip = mk(new THREE.ConeGeometry(3.4, 8, 14), normalCol, "move-normal");
      tip.rotation.x = Math.PI / 2;
      tip.position.z = 30;
      g.add(shaft, tip);
      const tiltCol = hot("tilt") ? 0xfbbf24 : 0x38bdf8;
      const gr = Math.min(cut.radius_mm ?? 36, 44);
      g.add(mk(new THREE.TorusGeometry(gr, 0.95, 8, 64), tiltCol, "tilt"));
      const grip = mk(new THREE.SphereGeometry(3, 12, 12), tiltCol, "tilt");
      grip.position.set(gr, 0, 0);
      g.add(grip);
    };
    for (const cut of cutSpecs) {
      if (!cut.enabled) continue;
      const selected = cut.id === selectedCutId;
      const color = selected ? 0xd97706 : 0x9a6b32;
      const n = new THREE.Vector3(cut.normal[0], cut.normal[2], -cut.normal[1]).normalize();
      const g = new THREE.Group();
      g.position.set(cut.origin[0] - cx, cut.origin[2] - zBase, -(cut.origin[1] - cy));
      g.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), n);
      if (cut.radius_mm == null) {
        const span = Math.max(Math.hypot(sizeX, sizeY, sizeZ) * 1.15, 80);
        const geo = new THREE.PlaneGeometry(span, span);
        const plane = new THREE.Mesh(
          geo,
          new THREE.MeshBasicMaterial({
            color,
            transparent: true,
            opacity: selected ? 0.26 : 0.1,
            side: THREE.DoubleSide,
            depthWrite: false,
          }),
        );
        const border = new THREE.LineSegments(
          new THREE.EdgesGeometry(geo),
          new THREE.LineBasicMaterial({ color, transparent: true, opacity: selected ? 0.95 : 0.55 }),
        );
        g.add(plane, border);
        g.add(new THREE.ArrowHelper(new THREE.Vector3(0, 0, 1), new THREE.Vector3(), 28, color, 6, 4));
        if (selected) addGizmos(g, cut);
        dg.add(g);
        continue;
      }
      const r = cut.radius_mm;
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
      disc.userData = { selectCutId: cut.id };
      ring.userData = { selectCutId: cut.id };
      g.add(disc, ring);
      // arrow along local +Z (= cut normal)
      g.add(new THREE.ArrowHelper(new THREE.Vector3(0, 0, 1), new THREE.Vector3(), Math.min(r * 0.5, 22) + 6, color, 5, 3));
      if (selected) addGizmos(g, cut);
      dg.add(g);
    }
  }, [cutSpecs, selectedCutId, showSplit, activeParts, hoveredGizmo, activeDragState, tool]);

  // Direct 3D gizmo drag + disc click-select (capture phase so it pre-empts orbit/pick/brush)
  useEffect(() => {
    const dom = rendererRef.current?.domElement;
    if (!dom) return;
    const raycaster = new THREE.Raycaster();
    let selectDown: { x: number; y: number; id: number } | null = null;
    let pending: { x: number; y: number } | null = null;
    let raf = 0;

    const setRay = (cx: number, cy: number) => {
      const camera = cameraRef.current;
      if (!camera) return false;
      const rect = dom.getBoundingClientRect();
      raycaster.setFromCamera(
        new THREE.Vector2(((cx - rect.left) / rect.width) * 2 - 1, -((cy - rect.top) / rect.height) * 2 + 1),
        camera,
      );
      return true;
    };
    const enabled = () => {
      const { tool: tl, showSplit: ss, partCount } = gizmoRef.current;
      return tl !== "brush" && !ss && partCount > 0;
    };
    // First gizmo handle hit, else nearest selectable disc not occluded by the model
    const pickAt = (cx: number, cy: number) => {
      const dg = discGroupRef.current;
      if (!dg || !setRay(cx, cy)) return null;
      dg.updateMatrixWorld(true);
      const hits = raycaster.intersectObjects(dg.children, true);
      const gz = hits.find((h) => h.object.userData.gizmoRole);
      if (gz) return { gizmo: gz.object.userData as { gizmoRole: GizmoRole; cutId: number }, hitPoint: gz.point.clone() };
      const sel = hits.find((h) => h.object.userData.selectCutId != null);
      if (!sel) return null;
      const mg = modelGroupRef.current;
      const mh = mg ? raycaster.intersectObjects(mg.children, false)[0] : undefined;
      if (mh && mh.distance < sel.distance) return null;
      return { selectCutId: sel.object.userData.selectCutId as number };
    };

    const finish = () => {
      cancelAnimationFrame(raf);
      raf = 0;
      pending = null;
      const d = activeGizmoDragRef.current;
      if (!d) return;
      activeGizmoDragRef.current = null;
      setDragHud(null);
      setActiveDragState(null);
      if (controlsRef.current) controlsRef.current.enabled = true;
      dom.style.cursor = "";
      try {
        if (dom.hasPointerCapture(d.pointerId)) dom.releasePointerCapture(d.pointerId);
      } catch {
        /* already released */
      }
    };

    const onCaptureDown = (e: PointerEvent) => {
      selectDown = null;
      if (e.button !== 0 || !enabled()) return;
      const hit = pickAt(e.clientX, e.clientY);
      if (!hit) return;
      if (hit.selectCutId != null) {
        selectDown = { x: e.clientX, y: e.clientY, id: hit.selectCutId };
        return;
      }
      const { gizmoRole: role, cutId } = hit.gizmo!;
      const cut = gizmoRef.current.cutSpecs.find((c) => c.id === cutId);
      const mg = modelGroupRef.current;
      const camera = cameraRef.current;
      if (!cut || !mg || !camera) return;
      e.stopPropagation();
      e.stopImmediatePropagation();
      e.preventDefault();
      const { cx = 0, cy = 0, zBase = 0 } = mg.userData;
      const originThree = new THREE.Vector3(cut.origin[0] - cx, cut.origin[2] - zBase, -(cut.origin[1] - cy));
      const startNormalThree = new THREE.Vector3(cut.normal[0], cut.normal[2], -cut.normal[1]).normalize();
      const planeNormal = new THREE.Vector3();
      camera.getWorldDirection(planeNormal);
      // grip = exact grabbed point on the ring, so the first move has zero jump
      const gripDir = hit.hitPoint!.clone().sub(originThree);
      if (role !== "tilt" || gripDir.lengthSq() < 1e-6) {
        gripDir.set(1, 0, 0).applyQuaternion(
          new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 0, 1), startNormalThree),
        );
      }
      gripDir.normalize();
      if (controlsRef.current) controlsRef.current.enabled = false;
      try {
        dom.setPointerCapture(e.pointerId);
      } catch {
        /* pointer already gone */
      }
      activeGizmoDragRef.current = {
        cutId,
        role,
        pointerId: e.pointerId,
        planeNormal,
        originThree,
        startOriginCad: [...cut.origin] as [number, number, number],
        startNormalCad: [...cut.normal] as [number, number, number],
        startNormalThree,
        gripDir,
        radius: Math.min(cut.radius_mm ?? 36, 44),
        zBase,
      };
      setActiveDragState({ cutId, role });
      setHoveredGizmo(null);
      dom.style.cursor = "grabbing";
    };

    const applyDrag = () => {
      raf = 0;
      const d = activeGizmoDragRef.current;
      const p = pending;
      const mg = modelGroupRef.current;
      const camera = cameraRef.current;
      pending = null;
      if (!d || !p || !mg || !camera || !setRay(p.x, p.y)) return;
      const { cx = 0, cy = 0, zBase = 0 } = mg.userData;
      const toCad = (v: THREE.Vector3): [number, number, number] => [v.x + cx, -v.z + cy, v.y + zBase];
      const { onUpdateCut: upd } = gizmoRef.current;
      const ray = raycaster.ray;
      let zMm = d.startOriginCad[2] - zBase;
      let tiltN = d.startNormalThree;

      if (d.role === "move-normal") {
        const n = d.startNormalThree;
        const w0 = d.originThree.clone().sub(ray.origin);
        const b = n.dot(ray.direction);
        const dd = n.dot(w0);
        const ee = ray.direction.dot(w0);
        const denom = 1 - b * b;
        if (Math.abs(denom) < 1e-6) return;
        const tt = THREE.MathUtils.clamp((b * ee - dd) / denom, -1500, 1500);
        const o = d.originThree.clone().addScaledVector(n, tt);
        const cad = toCad(o);
        zMm = cad[2] - zBase;
        upd?.(d.cutId, { origin: cad });
      } else if (d.role === "move-surface") {
        const mh = raycaster.intersectObjects(mg.children, false)[0];
        let pt: THREE.Vector3 | null = mh ? mh.point.clone() : null;
        if (!pt) {
          pt = ray.intersectPlane(new THREE.Plane().setFromNormalAndCoplanarPoint(d.planeNormal, d.originThree), new THREE.Vector3());
        }
        if (!pt) return;
        const cad = toCad(pt);
        zMm = cad[2] - zBase;
        upd?.(d.cutId, { origin: cad });
      } else {
        const sphere = new THREE.Sphere(d.originThree, d.radius);
        let pt = ray.intersectSphere(sphere, new THREE.Vector3());
        if (!pt) {
          pt = ray.intersectPlane(new THREE.Plane().setFromNormalAndCoplanarPoint(d.planeNormal, d.originThree), new THREE.Vector3());
        }
        if (!pt) return;
        const dir = pt.sub(d.originThree);
        if (dir.lengthSq() < 1e-6) return;
        dir.normalize();
        // rotate the start normal by the grip's swing: continuous, no hemisphere flips
        const q = new THREE.Quaternion().setFromUnitVectors(d.gripDir, dir);
        tiltN = d.startNormalThree.clone().applyQuaternion(q).normalize();
        upd?.(d.cutId, { normal: [tiltN.x, -tiltN.z, tiltN.y] });
      }
      setDragHud({
        zMm,
        tiltDeg: THREE.MathUtils.radToDeg(Math.acos(THREE.MathUtils.clamp(tiltN.y, -1, 1))),
      });
    };

    const onMove = (e: PointerEvent) => {
      if (activeGizmoDragRef.current) {
        pending = { x: e.clientX, y: e.clientY };
        if (!raf) raf = requestAnimationFrame(applyDrag);
        return;
      }
      if (e.buttons !== 0 || !enabled()) {
        setHoveredGizmo((h) => (h ? null : h));
        return;
      }
      const hit = pickAt(e.clientX, e.clientY);
      const role = hit?.gizmo ? hit.gizmo.gizmoRole : null;
      setHoveredGizmo((h) => (h === role ? h : role));
      dom.style.cursor = role ? "grab" : "";
    };

    const onCaptureUp = (e: PointerEvent) => {
      const sd = selectDown;
      selectDown = null;
      if (activeGizmoDragRef.current) {
        finish();
        return;
      }
      if (!sd || e.button !== 0 || !enabled()) return;
      if (Math.hypot(e.clientX - sd.x, e.clientY - sd.y) >= 5) return;
      suppressPickRef.current = true;
      gizmoRef.current.onSelectCut?.(sd.id);
    };

    dom.addEventListener("pointerdown", onCaptureDown, { capture: true });
    dom.addEventListener("pointermove", onMove);
    dom.addEventListener("pointerup", onCaptureUp, { capture: true });
    dom.addEventListener("pointercancel", finish);
    dom.addEventListener("lostpointercapture", finish);
    return () => {
      finish();
      dom.removeEventListener("pointerdown", onCaptureDown, { capture: true });
      dom.removeEventListener("pointermove", onMove);
      dom.removeEventListener("pointerup", onCaptureUp, { capture: true });
      dom.removeEventListener("pointercancel", finish);
      dom.removeEventListener("lostpointercapture", finish);
    };
  }, []);

  // Click-to-place: raycast on click (not on orbit drags)
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    let down: { x: number; y: number } | null = null;
    let drawPointerId = -1;
    let previewRaf = 0;
    let hoverRaf = 0;
    let hoverPos: { x: number; y: number } | null = null;
    const canvasEl = () => el.querySelector("canvas");

    const raycastAt = (clientX: number, clientY: number) => {
      const camera = cameraRef.current;
      const group = modelGroupRef.current;
      const canvas = el.querySelector("canvas");
      if (!camera || !group || !canvas) return null;
      const rect = canvas.getBoundingClientRect();
      const ndc = new THREE.Vector2(
        ((clientX - rect.left) / rect.width) * 2 - 1,
        -((clientY - rect.top) / rect.height) * 2 + 1,
      );
      const rc = new THREE.Raycaster();
      rc.setFromCamera(ndc, camera);
      const hit = rc.intersectObjects(group.children, false)[0];
      if (!hit) return null;
      const { cx = 0, cy = 0, zBase = 0 } = group.userData;
      const nm = new THREE.Matrix3().getNormalMatrix(hit.object.matrixWorld);
      const wn = (hit.face?.normal ?? new THREE.Vector3(0, 1, 0)).clone().applyMatrix3(nm).normalize();
      return {
        hit,
        wn,
        cad: [hit.point.x + cx, -hit.point.z + cy, hit.point.y + zBase] as [number, number, number],
        cadN: [wn.x, -wn.z, wn.y] as [number, number, number],
      };
    };

    let activeSeg: DraftSeg | null = null;
    let lastPx = { x: 0, y: 0 };
    let eraseChanged = false;

    const drawLive = () => {
      previewRaf = 0;
      draftActionsRef.current.refreshDraft();
    };

    const eraseAt = (r: NonNullable<ReturnType<typeof raycastAt>>) => {
      const center = r.hit.point;
      const out: DraftSeg[] = [];
      let changed = false;
      for (const s of draftStrokesRef.current) {
        let cur: DraftSeg = { three: [], cad: [], nrm: [] };
        const flush = () => {
          if (cur.three.length >= 2) out.push(cur);
          cur = { three: [], cad: [], nrm: [] };
        };
        for (let i = 0; i < s.three.length; i++) {
          if (s.three[i].distanceTo(center) <= ERASE_RADIUS) {
            changed = true;
            flush();
          } else {
            cur.three.push(s.three[i]);
            cur.cad.push(s.cad[i]);
            cur.nrm.push(s.nrm[i]);
          }
        }
        flush();
      }
      if (changed) {
        draftStrokesRef.current = out;
        eraseChanged = true;
        if (!previewRaf) previewRaf = requestAnimationFrame(drawLive);
      }
    };

    const releaseCapture = () => {
      try {
        if (drawPointerId >= 0 && el.hasPointerCapture(drawPointerId)) el.releasePointerCapture(drawPointerId);
      } catch {
        /* already released */
      }
    };

    const brushActive = () => pickRef.current.tool === "brush" && !pickRef.current.showSplit;

    const showCursor = (r: ReturnType<typeof raycastAt>) => {
      const bc = brushCursorRef.current;
      if (!bc) return;
      if (!r || !brushActive() || orbitModRef.current) {
        bc.visible = false;
        return;
      }
      const erasing = pickRef.current.brushMode === "erase";
      ((bc.children[0] as THREE.Mesh).material as THREE.MeshBasicMaterial).color.setHex(erasing ? 0xf87171 : 0xf97316);
      bc.scale.setScalar(erasing ? ERASE_RADIUS / 2.2 : 1);
      bc.position.copy(r.hit.point).addScaledVector(r.wn, 0.25);
      bc.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), r.wn);
      bc.visible = true;
    };

    const setOrbitMod = (on: boolean) => {
      orbitModRef.current = on;
      const controls = controlsRef.current;
      if (controls) {
        controls.mouseButtons = {
          LEFT: (on ? THREE.MOUSE.ROTATE : brushActive() ? null : THREE.MOUSE.ROTATE) as THREE.MOUSE,
          MIDDLE: THREE.MOUSE.DOLLY,
          RIGHT: brushActive() ? THREE.MOUSE.ROTATE : THREE.MOUSE.PAN,
        };
      }
      const canvas = canvasEl();
      if (canvas) canvas.style.cursor = on ? "grab" : "";
      if (on && brushCursorRef.current) brushCursorRef.current.visible = false;
    };

    const isOrbitKey = (e: KeyboardEvent) => e.code === "Space" || e.key === "Alt";

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (pickRef.current.tool === "brush" && draftStrokesRef.current.length > 0) {
          e.preventDefault();
          releaseCapture();
          drawingRef.current = false;
          activeSeg = null;
          draftActionsRef.current.clearDraft();
        }
        return;
      }
      if (!isOrbitKey(e) || e.repeat || !brushActive()) return;
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") return;
      e.preventDefault();
      setOrbitMod(true);
      if (drawingRef.current) {
        drawingRef.current = false;
        releaseCapture();
        stageStroke();
        orbitDragRef.current = true;
      }
    };

    const onKeyUp = (e: KeyboardEvent) => {
      if (isOrbitKey(e) && orbitModRef.current) {
        e.preventDefault();
        setOrbitMod(false);
      }
    };

    const onBlur = () => {
      if (orbitModRef.current) setOrbitMod(false);
    };

    const onDown = (e: PointerEvent) => {
      down = { x: e.clientX, y: e.clientY };
      const { tool: tl, showSplit: ss } = pickRef.current;
      if (tl !== "brush" || ss) return;
      if (orbitModRef.current || e.button !== 0) return;
      drawingRef.current = true;
      drawPointerId = e.pointerId;
      lastPx = { x: e.clientX, y: e.clientY };
      const r = raycastAt(e.clientX, e.clientY);
      undoStackRef.current.push(cloneSegs(draftStrokesRef.current));
      if (pickRef.current.brushMode === "erase") {
        activeSeg = null;
        eraseChanged = false;
        if (r) eraseAt(r);
      } else {
        const s: DraftSeg = { three: [], cad: [], nrm: [] };
        if (r) {
          s.three.push(r.hit.point.clone().addScaledVector(r.wn, 0.35));
          s.cad.push(r.cad);
          s.nrm.push(r.cadN);
        }
        activeSeg = s;
        draftStrokesRef.current = [...draftStrokesRef.current, s];
      }
      try {
        el.setPointerCapture(e.pointerId);
      } catch {
        /* pointer may already be released */
      }
    };

    const onMove = (e: PointerEvent) => {
      if (!brushActive()) return;
      const erasing = pickRef.current.brushMode === "erase";
      if (!drawingRef.current || orbitModRef.current || (!erasing && !activeSeg)) {
        if (orbitModRef.current) return;
        hoverPos = { x: e.clientX, y: e.clientY };
        if (!hoverRaf) {
          hoverRaf = requestAnimationFrame(() => {
            hoverRaf = 0;
            if (hoverPos && !drawingRef.current) showCursor(raycastAt(hoverPos.x, hoverPos.y));
          });
        }
        return;
      }
      if (Math.hypot(e.clientX - lastPx.x, e.clientY - lastPx.y) < 3) return;
      lastPx = { x: e.clientX, y: e.clientY };
      const r = raycastAt(e.clientX, e.clientY);
      showCursor(r);
      if (!r) return;
      if (erasing) {
        eraseAt(r);
        return;
      }
      activeSeg!.three.push(r.hit.point.clone().addScaledVector(r.wn, 0.35));
      activeSeg!.cad.push(r.cad);
      activeSeg!.nrm.push(r.cadN);
      if (!previewRaf) previewRaf = requestAnimationFrame(drawLive);
    };

    const onLeave = () => {
      hoverPos = null;
      if (brushCursorRef.current) brushCursorRef.current.visible = false;
    };

    // Releasing the mouse only stages the stroke; the cut is created by the Confirm button
    const stageStroke = () => {
      const erasing = pickRef.current.brushMode === "erase";
      if (erasing ? !eraseChanged : !activeSeg || activeSeg.three.length < 2) {
        // nothing meaningful happened: drop the stub and its undo snapshot
        if (!erasing && activeSeg) {
          draftStrokesRef.current = draftStrokesRef.current.filter((s) => s !== activeSeg);
        }
        undoStackRef.current.pop();
      }
      activeSeg = null;
      eraseChanged = false;
      cancelAnimationFrame(previewRaf);
      previewRaf = 0;
      draftActionsRef.current.refreshDraft();
    };

    const onUp = (e: PointerEvent) => {
      if (orbitDragRef.current) {
        orbitDragRef.current = false;
        down = null;
        return;
      }
      if (brushActive()) {
        down = null;
        if (orbitModRef.current || !drawingRef.current) return;
        drawingRef.current = false;
        releaseCapture();
        stageStroke();
        return;
      }
      const d = down;
      down = null;
      if (suppressPickRef.current) {
        suppressPickRef.current = false;
        return;
      }
      const { tool: tl, showSplit: ss, onPickCutPoint: cb } = pickRef.current;
      if (!d || tl !== "pick" || ss || !cb || e.button !== 0) return;
      if (Math.hypot(e.clientX - d.x, e.clientY - d.y) >= 5) return;
      const r = raycastAt(e.clientX, e.clientY);
      if (r) cb(r.cad, r.cadN);
    };
    el.addEventListener("pointerdown", onDown);
    el.addEventListener("pointermove", onMove);
    el.addEventListener("pointerup", onUp);
    const onCancel = () => {
      // keep what was drawn so far as a staged stroke
      if (drawingRef.current) stageStroke();
      drawingRef.current = false;
      orbitDragRef.current = false;
      releaseCapture();
    };
    el.addEventListener("pointercancel", onCancel);
    el.addEventListener("pointerleave", onLeave);
    window.addEventListener("keydown", onKeyDown, { capture: true });
    window.addEventListener("keyup", onKeyUp, { capture: true });
    window.addEventListener("blur", onBlur);
    return () => {
      cancelAnimationFrame(previewRaf);
      cancelAnimationFrame(hoverRaf);
      el.removeEventListener("pointerdown", onDown);
      el.removeEventListener("pointermove", onMove);
      el.removeEventListener("pointerup", onUp);
      el.removeEventListener("pointercancel", onCancel);
      el.removeEventListener("pointerleave", onLeave);
      window.removeEventListener("keydown", onKeyDown, { capture: true });
      window.removeEventListener("keyup", onKeyUp, { capture: true });
      window.removeEventListener("blur", onBlur);
    };
  }, []);

  // Leaving brush mode (or entering split view) discards any draft and hides the pen cursor
  useEffect(() => {
    if (tool === "brush" && !showSplit) return;
    drawingRef.current = false;
    orbitDragRef.current = false;
    draftActionsRef.current.clearDraft();
    if (brushCursorRef.current) brushCursorRef.current.visible = false;
  }, [tool, showSplit]);

  // Brush mode frees LEFT for painting; right-drag keeps orbiting
  useEffect(() => {
    const controls = controlsRef.current;
    if (!controls) return;
    if (tool === "brush" && !showSplit) {
      controls.mouseButtons = {
        LEFT: null as unknown as THREE.MOUSE,
        MIDDLE: THREE.MOUSE.DOLLY,
        RIGHT: THREE.MOUSE.ROTATE,
      };
    } else {
      controls.mouseButtons = {
        LEFT: THREE.MOUSE.ROTATE,
        MIDDLE: THREE.MOUSE.DOLLY,
        RIGHT: THREE.MOUSE.PAN,
      };
    }
  }, [tool, showSplit]);

  // Saved strokes of enabled cuts
  useEffect(() => {
    const sg = strokeGroupRef.current;
    const mGroup = modelGroupRef.current;
    if (!sg || !mGroup) return;
    disposeGroup(sg);
    if (showSplit || activeParts.length === 0) return;
    const { cx = 0, cy = 0, zBase = 0 } = mGroup.userData;
    for (const c of cutSpecs) {
      if (!c.enabled || !c.stroke || c.stroke.length < 2) continue;
      const sel = c.id === selectedCutId;
      const pts = c.stroke.map((p) => new THREE.Vector3(p[0] - cx, p[2] - zBase, -(p[1] - cy)));
      const tube = buildStrokeTube(pts, sel ? 0xf59e0b : 0x9a6b32, sel ? 0.95 : 0.55, !!c.closed_contour);
      if (tube) sg.add(tube);
    }
  }, [cutSpecs, selectedCutId, showSplit, activeParts]);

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
      onDoubleClick={tool === "brush" ? undefined : handleResetCamera}
    >
      <div ref={containerRef} className={`w-full h-full ${tool === "pick" || tool === "brush" ? "cursor-crosshair" : "cursor-grab active:cursor-grabbing"}`}
      />

      {(tool === "pick" || tool === "brush") && !showSplit && !dragHud && (
        <div className="pointer-events-none absolute inset-x-0 top-4 flex flex-col items-center gap-2 px-4">
          <div
            className="px-3.5 py-1.5 rounded-full text-xs font-medium shadow-md border text-center"
            style={{
              background: "var(--studio-accent-soft)",
              borderColor: "var(--studio-accent)",
              color: "var(--studio-accent-ink)",
            }}
          >
            {tool === "brush" ? t.brushHint : t.pickHint}
          </div>
          {tool === "brush" && (
            <div
              className="pointer-events-auto flex flex-wrap items-center justify-center gap-1.5 px-2 py-1.5 rounded-xl border shadow-md text-xs"
              style={{ background: "var(--studio-surface)", borderColor: "var(--studio-border, var(--studio-accent))", color: "var(--studio-ink)" }}
              onDoubleClick={(e) => e.stopPropagation()}
            >
              {(["draw", "erase"] as BrushMode[]).map((m) => (
                <button
                  key={m}
                  type="button"
                  onClick={() => setBrushMode(m)}
                  className="px-2.5 py-1 rounded-lg border font-medium"
                  style={{
                    background: brushMode === m ? "var(--studio-accent)" : "transparent",
                    color: brushMode === m ? "#fff" : "inherit",
                    borderColor: "var(--studio-accent)",
                  }}
                >
                  {m === "draw" ? t.brushDraw : t.brushErase}
                </button>
              ))}
              <button
                type="button"
                disabled={draftInfo.undo === 0}
                onClick={undoDraft}
                className="px-2.5 py-1 rounded-lg border disabled:opacity-40"
                style={{ borderColor: "var(--studio-accent)" }}
              >
                {t.brushUndo}
              </button>
              <button
                type="button"
                disabled={draftInfo.strokes === 0}
                onClick={clearDraft}
                className="px-2.5 py-1 rounded-lg border disabled:opacity-40"
                style={{ borderColor: "var(--studio-accent)" }}
              >
                {t.brushClear}
              </button>
              <span className="tabular-nums opacity-70 px-1">
                {draftInfo.pts} {t.brushPoints}
              </span>
              <button
                type="button"
                disabled={draftInfo.pts < 4}
                onClick={confirmDraft}
                className="px-3 py-1 rounded-lg font-semibold disabled:opacity-40"
                style={{ background: "var(--studio-accent)", color: "#fff" }}
              >
                {t.brushConfirm}
              </button>
            </div>
          )}
        </div>
      )}

      {dragHud && (
        <div className="pointer-events-none absolute inset-x-0 top-4 flex justify-center px-4">
          <div
            className="px-3.5 py-1.5 rounded-full text-xs font-semibold shadow-md border tabular-nums"
            style={{
              background: "var(--studio-surface)",
              borderColor: "var(--studio-accent)",
              color: "var(--studio-ink)",
            }}
          >
            Z {dragHud.zMm.toFixed(1)} mm · {dragHud.tiltDeg.toFixed(1)}°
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
          {t.loading}
        </div>
      )}

      {/* WebGL failure fallback */}
      {glError && (
        <div className="absolute inset-0 flex items-center justify-center p-6">
          <div
            className="w-full max-w-sm p-5 rounded-2xl border shadow-lg text-center space-y-2"
            style={{ background: "var(--studio-surface)", borderColor: "var(--studio-border)" }}
          >
            <div className="text-sm font-semibold" style={{ color: "var(--studio-ink)" }}>
              {t.glError}
            </div>
            <p className="text-[11px] break-words" style={{ color: "var(--studio-ink-muted)" }}>
              {glError}
            </p>
          </div>
        </div>
      )}

      {/* Empty state overlay */}
      {children}

      {/* Floating Bottom Viewport Toolbar (only when a model is loaded) */}
      {activeParts.length > 0 && !glError && (
        <div className="pointer-events-none absolute inset-x-0 bottom-4 flex flex-col items-center gap-2 px-4">
          <div
            className="pointer-events-auto flex flex-wrap items-center justify-center gap-1.5 px-2 py-1.5 max-w-full rounded-3xl border shadow-md"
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
            className="hidden min-[1100px]:block text-[11px] px-2.5 py-0.5 rounded-full"
            style={{ color: "var(--studio-ink-muted)" }}
          >
            {t.hint}
          </div>
        </div>
      )}
    </div>
  );
};
