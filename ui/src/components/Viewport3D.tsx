import React, { useEffect, useRef, useState } from "react";
import * as THREE from "three";
import { Grid3x3, Layers, Maximize2, Home, Plus, Minus, RotateCcw, Check, X, Crosshair } from "lucide-react";
import { navigationMode, zoomAt, orbitAt, panBy, frame } from "../lib/studioCamera.ts";
import { canSubmitSeam, changeKnot, createDraftHistory, draftSurface, knotRadiusPx, endsDrag, jointPair, surfacePicker, toCad, toScene, type Offset } from "../lib/studioGeometry.ts";
import { seamName, partName } from "../lib/splitCopy";
import type { SplitReportDto } from "../lib/types";
import type { BrushAction } from "../lib/shortcuts.ts";
import type {
  BrushShape,
  CameraPreset,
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
    closedContour?: boolean | null,
    kind?: "seam",
  ) => Promise<boolean>;
  onSelectCut?: (id: number | null) => void;
  isolatedPart?: number | null;
  onIsolatePart?: (id:number|null)=>void;
  hiddenPartIds?: number[];
  hiddenCutIds?: number[];
  selectedPartId?: number | null;
  onSelectPart?: (id: number | null) => void;
  selectedPointIndex?: number | null;
  onSelectPoint?: (index: number | null) => void;
  onPointDragMm?: (value: number | null) => void;
  showJoints?: boolean;
  splitActive?: boolean;
  resultIsSurface?: boolean;
  pointMoveReq?: { seq:number; deltaMm:number } | null;
  jointFocusReq?: { seq:number; partIndex:number } | null;
  reports?: SplitReportDto[];
  onUpdateCut?: (id: number, patch: Partial<CutSpecDto>) => void;
  onBrushTooShort?: () => void;
  cameraViewReq?: { view: CameraPreset; seq: number } | null;
  wireframe?: boolean;
  onToggleWireframe?: () => void;
  showPlate?: boolean;
  onTogglePlate?: () => void;
  brushActionReq?: { action: BrushAction; seq: number } | null;
  onBrushDraftState?: (state: { hasStrokes: boolean; canUndo: boolean; canRedo: boolean }) => void;
  loading?: boolean;
  children?: React.ReactNode; // empty state overlay
}

const PLATE_MM = 260;
const PART_COLORS_LIGHT = [0xd8d3c6, 0x52779b, 0x5f856e, 0xb86f52, 0xc7a35a, 0x846a8c];
const PART_COLORS_DARK = [0xc8c3b8, 0x678cb0, 0x709980, 0xc97f62, 0xd4b068, 0x997da1];


type Point = [number, number, number];
const EMPTY_IDS: number[] = [];
const EMPTY_REPORTS: SplitReportDto[] = [];
const HOME = new THREE.Vector3(.72,.48,.78);
const UP = new THREE.Vector3(0,1,0);
const axis = ([x,y,z]: Point) => new THREE.Vector3(x,z,-y).normalize();
const cadDir = ({x,y,z}: THREE.Vector3): Point => [x,-z,y];
const segment = (): DraftSeg => ({three:[],cad:[],nrm:[]});
const orange = 0xffa136;

function disposeGroup(group: THREE.Object3D) {
  group.traverse(o => {
    if (!(o instanceof THREE.Mesh || o instanceof THREE.Line)) return;
    o.geometry.dispose();
    for (const mat of Array.isArray(o.material) ? o.material : [o.material]) mat.dispose();
  });
  group.clear();
}

function knotMesh(point: THREE.Vector3, index: number, active: boolean) {
  const mesh = new THREE.Mesh(new THREE.SphereGeometry(1,14,10),
    new THREE.MeshBasicMaterial({color:active ? orange : 0xfff6e6,toneMapped:false}));
  mesh.position.copy(point);
  const rim = new THREE.Mesh(new THREE.RingGeometry(active ? .79 : .62, 1.04, 24),
    new THREE.MeshBasicMaterial({color:0x633209,toneMapped:false}));
  rim.position.z=.8;
  mesh.add(rim);
  mesh.userData = {index, active};
  return mesh;
}

type GizmoRole = "move-surface" | "move-normal" | "tilt";

interface DraftSeg {
  three: THREE.Vector3[];
  cad: [number, number, number][];
  nrm: [number, number, number][];
}

type BrushMode = "draw" | "erase";
const ERASE_RADIUS = 4.5;
const BRUSH_SPACING_MM = 1.0;
const SNAP_DEG = 5;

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
  const geo = new THREE.TubeGeometry(curve, Math.min(pts.length * 6, 900), 0.40, 6, closed);
  const mesh = new THREE.Mesh(
    geo,
    new THREE.MeshBasicMaterial({ color, depthTest: true, transparent: true, opacity, toneMapped: false }),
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
  cameraViewReq,
  wireframe: wireframeProp,
  onToggleWireframe,
  showPlate: showPlateProp,
  onTogglePlate,
  brushActionReq,
  onBrushDraftState,
  loading,
  isolatedPart = null, onIsolatePart, selectedPartId = null, selectedPointIndex = null,
  onSelectPart, onSelectPoint, onPointDragMm, showJoints = false, splitActive = true,
  hiddenPartIds = EMPTY_IDS, hiddenCutIds = EMPTY_IDS, reports = EMPTY_REPORTS,
  pointMoveReq, jointFocusReq, resultIsSurface = false,
  children,
}) => {
  const activeParts = showSplit && splitParts && splitParts.length > 0 ? splitParts : parts;
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [wireframeLocal, setWireframe] = useState(false);
  const [showPlateLocal, setShowPlate] = useState(true);
  const wireframe = wireframeProp ?? wireframeLocal;
  const showPlate = showPlateProp ?? showPlateLocal;
  const toggleWireframe = onToggleWireframe ?? (() => setWireframe((w) => !w));
  const togglePlate = onTogglePlate ?? (() => setShowPlate((p) => !p));

  const [glError, setGlError] = useState<string | null>(null);

  const rendererRef = useRef<THREE.WebGLRenderer | null>(null);
  const sceneRef = useRef<THREE.Scene | null>(null);
  const cameraRef = useRef<THREE.PerspectiveCamera | null>(null);
  const modelGroupRef = useRef<THREE.Group | null>(null);
  const plateGroupRef = useRef<THREE.Group | null>(null);
  const cutPlaneRef = useRef<THREE.Mesh | null>(null);
  const jointGroupRef = useRef<THREE.Group | null>(null);
  const discGroupRef = useRef<THREE.Group | null>(null);
  const partMeshesRef = useRef<{mesh:THREE.Mesh;dir:Point;pick:ReturnType<typeof surfacePicker>}[]>([]);
  const strokeGroupRef = useRef<THREE.Group | null>(null);
  const liveStrokeRef = useRef<THREE.Group | null>(null);
  const brushCursorRef = useRef<THREE.Group | null>(null);
  const draftStrokesRef = useRef<DraftSeg[]>([]);
  const history = useRef(createDraftHistory<DraftSeg>());
  const manualFront = useRef(false);
  const faceFocus = useRef<{id:number;box:THREE.Box3;dir:THREE.Vector3}|null>(null);
  const lastDraftKeyRef = useRef("");
  const draftStateCbRef = useRef(onBrushDraftState);
  draftStateCbRef.current = onBrushDraftState;
  const [brushMode, setBrushMode] = useState<BrushMode>("draw");
  const [brushShape, setBrushShape] = useState<BrushShape>("auto");
  const [draftInfo, setDraftInfo] = useState({ pts: 0, strokes: 0, undo: 0 });

  const target = useRef(new THREE.Vector3(0,45,0)).current;
  const front = useRef(new THREE.Vector3(0,0,1)).current;
  const render = useRef<() => void>(()=>{});
  const zoomLabel = useRef<HTMLSpanElement>(null);
  const baseDistance = useRef(1);
  const axesRef = useRef<SVGSVGElement>(null);
  const insetRef = useRef<HTMLButtonElement>(null);
  const inset2Ref = useRef<HTMLButtonElement>(null);
  const [warning,setWarning] = useState("");
  const [busy,setBusy] = useState(false);
  const submitting = useRef(false);
  const [dragHud,setDragHud] = useState<{text:string; x:number;y:number} | null>(null);
  const [temp,setTemp] = useState<CutSpecDto | null>(null);
  const [hoveredGizmo,setHoveredGizmo] = useState<GizmoRole | null>(null);
  const [menu,setMenu] = useState<{x:number;y:number} | null>(null);
  const [closed,setClosed] = useState(false);
  const closedRef = useRef(false);
  const drawing = !showSplit && (tool === 'brush' || tool === 'seam');
  const vi = lang === 'vi';
  const t = COPY[lang].viewport;
  const visibleCuts = React.useMemo(() => !splitActive || showSplit ? [] : cutSpecs
    .filter(c=>c.enabled && !hiddenCutIds.includes(c.id))
    .map(c=>temp?.id===c.id?temp:c),[cutSpecs,temp,showSplit,splitActive,hiddenCutIds]);
  const selected = visibleCuts.find(c=>c.id===selectedCutId);
  const seam = selected?.stroke_kind==='seam' ? selected : undefined;
  const activeIndex = selectedPartId != null && selectedPartId > 0 ? selectedPartId : 1;
  const mating = showSplit && resultIsSurface && showJoints && isolatedPart == null &&
    !hiddenPartIds.includes(0) && !hiddenPartIds.includes(activeIndex) ? reports[activeIndex-1]?.joints[0] : undefined;
  const offset = () => modelGroupRef.current!.userData as Offset;
  const meshFor = (id:number) => partMeshesRef.current.find(p=>p.mesh.userData.id===id)?.mesh;
  const hitOnModel = (ray:THREE.Ray) => {
    let best: ReturnType<ReturnType<typeof surfacePicker>> = null;
    for (const part of partMeshesRef.current) {
      const hit=part.pick(ray);
      if (hit && (!best || hit.distance<best.distance)) best=hit;
    }
    return best;
  };
  const shownBox = (selection = false) => {
    if (selection && selected) {
      const points = selected.stroke?.map(p=>toScene(p,offset()));
      if (points?.length) return new THREE.Box3().setFromPoints(points).expandByScalar(3);
      if (selected.radius_mm) {
        const r=selected.radius_mm*2;
        return new THREE.Box3().setFromCenterAndSize(toScene(selected.origin,offset()),new THREE.Vector3(r,r,r));
      }
    }
    const box = new THREE.Box3();
    for (const {mesh} of partMeshesRef.current) {
      if (!mesh.visible) continue;
      if (selection && selectedPartId===mesh.userData.id) return new THREE.Box3().setFromObject(mesh);
      box.expandByObject(mesh);
    }
    return box;
  };
  const fitView = (view:CameraPreset) => {
    const camera = cameraRef.current;
    if (!camera || !partMeshesRef.current.length) return;
    const right = UP.clone().cross(front);
    const direction = view==='fit' ? camera.position.clone().sub(target) : view==='front' ? front :
      view==='back' ? front.clone().negate() : view==='left' ? right.negate() : view==='right' ? right :
      view==='top' ? UP : view==='bottom' ? UP.clone().negate() : HOME;
    frame(camera,target,shownBox(view==='fit'),direction);
    if (view!=='fit') baseDistance.current = camera.position.distanceTo(target);
    render.current();
  };

  const refreshDraft = () => {
    const segs = draftStrokesRef.current;
    const lg = liveStrokeRef.current;
    if (lg) {
      disposeGroup(lg);
      if (drawing) for (const s of segs) {
        const tube=buildStrokeTube(s.three,orange,1,closedRef.current);
        if (tube) lg.add(tube);
        if (tool==='seam') s.three.forEach((pt,i)=>lg.add(knotMesh(pt,i,i===0)));
      }
      render.current();
    }
    const hasStrokes = segs.length > 0;
    const {canUndo,canRedo} = history.current;
    setDraftInfo({
      pts: segs.reduce((n, s) => n + s.cad.length, 0),
      strokes: segs.length,
      undo: Number(canUndo),
    });
    const key = `${hasStrokes}${canUndo}${canRedo}`;
    if (key !== lastDraftKeyRef.current) {
      lastDraftKeyRef.current = key;
      draftStateCbRef.current?.({ hasStrokes, canUndo, canRedo });
    }
  };

  const clearDraft = () => {
    closedRef.current=false;
    setClosed(false);
    setWarning('');
    draftStrokesRef.current = [];
    history.current=createDraftHistory<DraftSeg>();
    refreshDraft();
  };

  const restoreDraft = (entry:{paths:DraftSeg[];closed:boolean}|null) => {
    if (!entry) return;
    draftStrokesRef.current=entry.paths;
    closedRef.current=entry.closed;
    setClosed(entry.closed);
    setWarning('');
    refreshDraft();
  };
  const storeDraft = (paths:DraftSeg[],closed=false) => {
    history.current.push(paths,closed);
    restoreDraft({paths,closed});
  };
  const undoDraft = () => restoreDraft(history.current.undo());
  const redoDraft = () => restoreDraft(history.current.redo());

  const confirmDraft = async () => {
    if (submitting.current || !onBrushStroke) return;
    const draft = draftStrokesRef.current;
    const segs = draft.filter(s=>s.cad.length);
    const cadPts = segs.flatMap(s=>s.cad);
    const cadNrms = segs.flatMap(s=>s.nrm);
    const isSeam = tool==='seam';
    if (isSeam && !canSubmitSeam(cadPts,closedRef.current)) {
      setWarning(vi?'Đặt 4–128 điểm khác nhau rồi bấm điểm đầu để khép kín.':'Place 4–128 distinct points, then click the first to close.');
      return;
    }
    if (cadPts.length<4) return onBrushTooShort?.();
    const v = cameraRef.current!.getWorldDirection(new THREE.Vector3());
    const closedArg = isSeam ? true : brushShape==='auto' ? null : brushShape==='patch';
    submitting.current=true;
    setBusy(true);
    try {
      const ok=await onBrushStroke(cadPts,cadNrms,cadDir(v),closedArg,isSeam?'seam':undefined);
      if (ok && draftStrokesRef.current===draft) clearDraft();
    } catch (e) { setWarning(String(e)); }
    finally { submitting.current=false; setBusy(false); }
  };
  const current = { menu,tool, showSplit, selected, seam, visibleCuts, selectedPointIndex, drawing, splitActive,
    onSelectCut,onSelectPart,onSelectPoint,onPointDragMm,onUpdateCut,onPickCutPoint,brushMode,vi,fitView,shownBox,
    hitOnModel,refreshDraft,storeDraft,confirmDraft,clearDraft,undoDraft,redoDraft,mating,activeIndex,reports,
    selectedPartId, resultIsSurface, showJoints, isolatedPart };
  const live = useRef(current);
  live.current = current;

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

    const canvas = renderer.domElement;
    canvas.tabIndex = 0;
    canvas.style.touchAction = 'none';
    canvas.setAttribute('aria-label',live.current.vi?'Mô hình 3D':'3D model');
    camera.lookAt(target);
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


    // One WebGL context: scissor the same scene into a rear view, or into both real mating faces.
    const closeup = new THREE.PerspectiveCamera(32,1,.1,4000);
    let rafId = 0;
    const paint = () => {
      rafId=0;
      const w=el.clientWidth, h=el.clientHeight;
      if (!w || !h) return;
      camera.updateMatrixWorld();
      const state=live.current;
      const scaleHandles = (eye:THREE.PerspectiveCamera,height:number)=> {
        const factor=2*Math.tan(THREE.MathUtils.degToRad(eye.fov/2))/height;
        for (const group of [strokeGroup,liveStroke,discGroup]) group.traverse(o=>{
          if (o.userData.index == null) return;
          const mmPerPixel = factor * o.position.distanceTo(eye.position);
          o.quaternion.copy(eye.quaternion);
          o.scale.setScalar(mmPerPixel * knotRadiusPx(o.userData.active, mmPerPixel));
        });
      };
      scaleHandles(camera,h);
      renderer.setViewport(0,0,w,h);
      renderer.setScissorTest(false);
      renderer.render(scene,camera);
      if (zoomLabel.current) zoomLabel.current.textContent=`${Math.round(100*baseDistance.current/camera.position.distanceTo(target))}%`;
      const rotation=camera.quaternion.clone().invert();
      const tips = axesRef.current?.querySelectorAll('g');
      [new THREE.Vector3(1,0,0),new THREE.Vector3(0,0,-1),UP.clone()].forEach((v,i)=>{
        const tip=tips?.[i];
        if (!tip) return;
        v.applyQuaternion(rotation);
        const dx=25*v.x,dy=-25*v.y;
        tip.setAttribute('transform',`translate(${38+dx} ${38+dy})`);
        tip.querySelector('line')?.setAttribute('x2',`${-dx}`);
        tip.querySelector('line')?.setAttribute('y2',`${-dy}`);
      });
      function inset(button:HTMLButtonElement|null,box:THREE.Box3,dir:THREE.Vector3,only?:number) {
        if (!button || !button.offsetWidth) return;
        const width=button.clientWidth,height=button.clientHeight-27;
        const x=button.offsetLeft+1,y=h-button.offsetTop-button.offsetHeight+1;
        if (width<1 || height<1) return;
        closeup.aspect=width/height;
        frame(closeup,new THREE.Vector3(),box,dir,1.23);
        const saved = [...modelGroup.children,plateGroup,jointGroup].map(o=>o.visible);
        plateGroup.visible=jointGroup.visible=false;
        if (only!==undefined) for (const m of modelGroup.children) m.visible=m.userData.id===only;
        scaleHandles(closeup,height);
        renderer.setViewport(x,y,width,height);
        renderer.setScissor(x,y,width,height);
        renderer.setScissorTest(true);
        renderer.render(scene,closeup);
        [...modelGroup.children,plateGroup,jointGroup].forEach((o,i)=>o.visible=saved[i]);
      }
      if (state.seam?.stroke?.length && insetRef.current) {
        const back=target.clone().sub(camera.position);
        back.y*=-1;
        inset(insetRef.current,state.shownBox(true),back);
      } else if (state.mating) {
        const peg=meshFor(state.activeIndex), socket=meshFor(0);
        const report=state.reports[state.activeIndex-1];
        if (peg && socket && report) {
          const pair=jointPair(state.mating.center,offset(),socket.position,peg.position);
          const normal=axis(report.plane_normal);
          const size=Math.max(8,state.mating.radius_mm*3.4);
          const span=new THREE.Vector3(size,size,size);
          inset(insetRef.current,new THREE.Box3().setFromCenterAndSize(pair.socket,span),normal,0);
          inset(inset2Ref.current,new THREE.Box3().setFromCenterAndSize(pair.peg,span),normal.negate(),state.activeIndex);
        }
      } else if (state.showSplit && state.selectedPartId!=null) {
        const mesh=meshFor(state.selectedPartId);
        if (mesh?.visible) inset(insetRef.current,new THREE.Box3().setFromObject(mesh),new THREE.Vector3(-.8,.4,.7),state.selectedPartId);
      }
      renderer.setScissorTest(false);
      renderer.setViewport(0,0,w,h);
      scaleHandles(camera,h);
    };
    render.current=()=>{ if (!rafId) rafId=requestAnimationFrame(paint); };
    const ro = new ResizeObserver(() => {
      if (!el) return;
      const w = Math.max(el.clientWidth, 1);
      const h = Math.max(el.clientHeight, 1);
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      renderer.setSize(w, h);
      render.current();
    });
    ro.observe(el);

    return () => {
      cancelAnimationFrame(rafId);
      ro.disconnect();
      render.current=()=>{};
      disposeGroup(scene);
      partMeshesRef.current=[];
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

    const bgHex = theme === 'dark' ? 0x08090b : 0xf4ede3;
    scene.background = new THREE.Color(bgHex);

    const surface = plateGroup.getObjectByName("plate_surface") as THREE.Mesh | undefined;
    if (surface && surface.material instanceof THREE.MeshStandardMaterial) {
      surface.material.color.setHex(theme === "dark" ? 0x1d1c19 : 0xe3e0d7);
    }
    const oldGrid = plateGroup.getObjectByName("plate_grid");
    if (oldGrid instanceof THREE.GridHelper) { oldGrid.dispose(); plateGroup.remove(oldGrid); }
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
      mesh.userData = { isPartB:part.is_part_b,id:part.part_index, originalColor: geo.getAttribute('color') };
      group.add(mesh);
      partMeshesRef.current.push({mesh,dir:part.explode_dir,pick:surfacePicker(mesh)});
    }
    group.userData={cx,cy,zBase,sizeX:maxX-minX,sizeY:maxY-minY,sizeZ:maxZ-minZ};
  }, [activeParts]);

  // Only rebuild the expensive triangle buffers when changing geometry, never on hover or theme.
  useEffect(()=>{
    for (const {mesh} of partMeshesRef.current) {
      const id=mesh.userData.id;
      const part=activeParts.find(p=>p.part_index===id);
      if (!part || !(mesh.material instanceof THREE.MeshStandardMaterial)) continue;
      const mat=mesh.material;
      const palette=theme==='dark'?PART_COLORS_DARK:PART_COLORS_LIGHT;
      const paletteByPart=[0xc2c2cb,0xffb847,0x72bebe,0x72bebe,0x759acd,0x759acd];
      if (showSplit && resultIsSurface) mat.color.set(paletteByPart[id] ?? palette[id%palette.length]);
      else mat.color.set(mat.vertexColors ? 0xffffff : part.color_hex || palette[id%palette.length]);
      mat.emissive.setHex(showSplit && selectedPartId===id ? 0x36220c : 0x000000);
      mat.wireframe=wireframe;
      mesh.visible=!showSplit || ((isolatedPart===null || id===isolatedPart) && !hiddenPartIds.includes(id));
    }
  },[activeParts,showSplit,theme,resultIsSurface,wireframe,isolatedPart,hiddenPartIds,selectedPartId]);

  // Draft coverage is illustrative, never exported. Cache masks between edits and defer
  // the flood while dragging so the guide and pointer stay responsive on dense models.
  const masks=useRef(new WeakMap<Point[],Uint8Array>());
  useEffect(()=>{
    if (showSplit || partMeshesRef.current.length!==1) return;
    const {mesh}=partMeshesRef.current[0];
    const mat=mesh.material;
    if (!(mat instanceof THREE.MeshStandardMaterial)) return;
    const geometry=mesh.geometry;
    const cuts=splitActive ? cutSpecs.filter(c=>c.enabled && !hiddenCutIds.includes(c.id) && c.stroke_kind==='seam' && c.stroke?.length) : [];
    if (!cuts.length) {
      if (!mesh.userData.tint) return;
      if (mesh.userData.originalColor) geometry.setAttribute('color',mesh.userData.originalColor);
      else geometry.deleteAttribute('color');
      mat.vertexColors=!!mesh.userData.originalColor;
      mat.color.set(mat.vertexColors ? 0xffffff : activeParts[0].color_hex || (theme==='dark'?PART_COLORS_DARK:PART_COLORS_LIGHT)[0]);
      mat.needsUpdate=true;
      mesh.userData.tint=null;
      return;
    }
    const position=geometry.getAttribute('position');
    const flood: ReturnType<typeof draftSurface> = mesh.userData.flood ??= draftSurface(position.array as Float32Array);
    const color: THREE.BufferAttribute=mesh.userData.tint ??=new THREE.BufferAttribute(new Uint8Array(position.count*3),3,true);
    const base=new THREE.Color(0xb9b9bc);
    color.array.fill(Math.round(base.r*255));
    for (const cut of cuts) {
      const knots=cut.stroke!;
      let mask=masks.current.get(knots);
      if (!mask) {
        mask=flood(toScene(cut.origin,offset()),axis(cut.normal),knots.map(p=>toScene(p,offset())));
        masks.current.set(knots,mask);
      }
      const tint=new THREE.Color(cut.id===selectedCutId || cut.label==='Neck' ? 0xffb44a : cut.label.endsWith('hip') ? 0x789cdb : 0x75c9c5);
      const r=Math.round(tint.r*255),g=Math.round(tint.g*255),b=Math.round(tint.b*255);
      for(let i=0;i<mask.length;i++) if(mask[i]) {
        color.array[3*i]=r;color.array[3*i+1]=g;color.array[3*i+2]=b;
      }
    }
    geometry.setAttribute('color',color);
    color.needsUpdate=true;
    mat.color.set(0xffffff);
    if(!mat.vertexColors){mat.vertexColors=true;mat.needsUpdate=true;}
  },[activeParts,showSplit,splitActive,selectedCutId,cutSpecs,hiddenCutIds,theme]);

  // Update explode offset smoothly
  useEffect(() => {
    const k = showSplit ? explodeMm : 0;
    for (const { mesh, dir } of partMeshesRef.current) {
      // CAD (dx, dy, dz) -> Three.js (dx, dz, -dy)
      mesh.position.set(dir[0] * k, dir[2] * k, -dir[1] * k);
    }
  }, [explodeMm, showSplit, activeParts]);


  useEffect(()=>{
    manualFront.current=false;
    faceFocus.current=null;
    front.set(0,0,1);
    clearDraft();
    setMenu(null);
  },[parts]);
  useEffect(()=>{
    const shoulderR=cutSpecs.find(c=>c.stroke_kind==='seam' && c.label==='Right shoulder');
    const shoulderL=cutSpecs.find(c=>c.stroke_kind==='seam' && c.label==='Left shoulder');
    if (!manualFront.current && shoulderR && shoulderL) {
      const across=axis([shoulderL.origin[0]-shoulderR.origin[0],shoulderL.origin[1]-shoulderR.origin[1],0]);
      if (across.lengthSq()>0) front.copy(across.cross(UP).normalize());
    }
    const focus=faceFocus.current;
    if (focus && isolatedPart===focus.id && cameraRef.current) {
      frame(cameraRef.current,target,focus.box,focus.dir);
      faceFocus.current=null;
    } else fitView(manualFront.current || (shoulderR && shoulderL)?'front':'home');
  },[activeParts,isolatedPart,splitActive && cutSpecs.some(c=>c.stroke_kind==='seam' && c.label==='Left shoulder')]);
  useEffect(()=>{
    const group=jointGroupRef.current;
    if (!group) return;
    disposeGroup(group);
    if (!showSplit || !showJoints || !resultIsSurface || !explodeMm) return;
    const fixed=meshFor(0);
    if (!fixed?.visible) return;
    reports.forEach((report,i)=>{
      const loose=meshFor(i+1);
      if (!loose?.visible) return;
      for (const joint of report.joints) {
        const {socket,peg}=jointPair(joint.center,offset(),fixed.position,loose.position);
        const line=new THREE.Line(new THREE.BufferGeometry().setFromPoints([socket,peg]),
          new THREE.LineDashedMaterial({color:i+1===activeIndex ? orange : 0x8496a4,dashSize:1.8,gapSize:1.4,toneMapped:false}));
        line.computeLineDistances();
        group.add(line);
      }
    });
  },[activeParts,isolatedPart,hiddenPartIds,reports,showJoints,showSplit,resultIsSurface,explodeMm,activeIndex]);
  useEffect(()=>{
    if (!jointFocusReq || !showSplit || !resultIsSurface) return;
    const id=jointFocusReq.partIndex, camera=cameraRef.current;
    const report=reports[id-1], joint=report?.joints[0], a=meshFor(0), b=meshFor(id);
    if (!a || !b || !joint || !camera) return;
    const {socket,peg}=jointPair(joint.center,offset(),a.position,b.position);
    const normal=axis(report.plane_normal);
    const dir=front.clone().addScaledVector(normal,-normal.dot(front));
    if (dir.lengthSq()<.01) dir.copy(normal).cross(UP);
    if (dir.lengthSq()<.01) dir.set(1,0,0);
    frame(camera,target,new THREE.Box3().setFromPoints([socket,peg]).expandByScalar(Math.max(7,joint.radius_mm*2)),dir.normalize().addScaledVector(normal,.16));
  },[jointFocusReq?.seq]);
  useEffect(()=>{
    const camera=cameraRef.current;
    const knots=seam?.stroke;
    if (!pointMoveReq || !camera || selectedPointIndex==null || !knots || !seam || !knots[selectedPointIndex]) return;
    const p=toScene(knots[selectedPointIndex],offset());
    const d=pointMoveReq.deltaMm;
    const n=axis(seam.normal);
    const radial=p.clone().sub(toScene(seam.origin,offset()));
    radial.addScaledVector(n,-radial.dot(n)).normalize();
    const probe=p.clone().addScaledVector(n,d).addScaledVector(radial,8);
    const hit=hitOnModel(new THREE.Ray(probe,radial.negate()));
    if (!hit || !Number.isFinite(d) || Math.abs(d)>5 || hit.point.distanceTo(p)>Math.abs(d)*2+1) {
      setWarning(vi?'Không bắt được bề mặt gần điểm này. Hãy kéo trực tiếp.':'No nearby surface. Drag the point directly.');
      return;
    }
    const patch=changeKnot(knots,selectedPointIndex,toCad(hit.point,offset()));
    if (patch) { setWarning(''); onUpdateCut?.(seam.id,patch); }
  },[pointMoveReq?.seq]);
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
    if (drawing || !splitActive || showSplit || !activeParts.length) return;
    const { cx = 0, cy = 0, zBase = 0, sizeX = 100, sizeY = 100, sizeZ = 100 } = mGroup.userData;
    const addGizmos = (g: THREE.Group, cut: CutSpecDto) => {
      const hot = (role: GizmoRole) =>
        hoveredGizmo === role;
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
    for (const cut of visibleCuts) {
      if (cut.stroke_kind==='seam') continue;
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
  },[visibleCuts,selectedCutId,drawing,activeParts,hoveredGizmo,splitActive]);

  useEffect(()=>{
    const g=strokeGroupRef.current;
    if (!g) return;
    disposeGroup(g);
    if (!activeParts.length) return;
    for (const c of visibleCuts) {
      if (!c.stroke || c.stroke.length<2) continue;
      const pts=c.stroke.map(p=>toScene(p,offset()));
      const sel=c.id===selectedCutId;
      const isSeam=c.stroke_kind==='seam';
      const tube=buildStrokeTube(pts,sel?orange:theme==='dark'?0x79dddd:0x00777f,1,isSeam || !!c.closed_contour);
      if (tube) {
        tube.userData={cut:c};
        g.add(tube);
      }
      if (isSeam && sel && !drawing) pts.forEach((p,index)=>{
        const node=knotMesh(p,index,index===selectedPointIndex);
        node.userData.cut=c;
        g.add(node);
      });
    }
  },[visibleCuts,selectedCutId,selectedPointIndex,theme,drawing,activeParts]);
  // All updates are demand-driven, including overlays and camera movement.
  useEffect(()=>render.current());

  // One owner per press. Selection, painting and geometry edits never inherit camera drags.
  useEffect(()=>{
    const dom=rendererRef.current?.domElement;
    const camera=cameraRef.current;
    if (!dom || !camera) return;
    const rc=new THREE.Raycaster();
    const rayAt=(e:MouseEvent)=>{
      const r=dom.getBoundingClientRect();
      rc.setFromCamera(new THREE.Vector2((e.clientX-r.left)/r.width*2-1,1-(e.clientY-r.top)/r.height*2),camera);
      return rc.ray;
    };
    const screen=(point:THREE.Vector3)=>{
      const r=dom.getBoundingClientRect(),p=point.clone().project(camera);
      return new THREE.Vector2(r.left+(1+p.x)*r.width/2,r.top+(1-p.y)*r.height/2);
    };
    const near=(p:THREE.Vector3,e:PointerEvent,radius=11)=>{
      const px=screen(p);
      return Math.hypot(px.x-e.clientX,px.y-e.clientY)<radius;
    };
    const pick=(e:PointerEvent)=>{
      const ray=rayAt(e);
      const hit=hitOnModel(ray);
      const state=live.current;
      if (!state.splitActive || state.showSplit || state.drawing) return {hit};
      const disc=discGroupRef.current!, guide=strokeGroupRef.current!;
      disc.updateMatrixWorld(true);
      const hits=rc.intersectObjects(disc.children,true);
      const gizmo=hits.find(h=>h.object.userData.gizmoRole);
      if (gizmo) return {hit,gizmo};
      const dist=hit?.distance ?? Infinity;
      guide.updateMatrixWorld(true);
      const node=guide.children.filter(o=>o.userData.index!=null && near(o.position,e) &&
        o.position.distanceTo(camera.position)<=dist+Math.max(1,o.scale.x)).sort((a,b)=>
          screen(a.position).distanceToSquared(new THREE.Vector2(e.clientX,e.clientY))-screen(b.position).distanceToSquared(new THREE.Vector2(e.clientX,e.clientY)))[0];
      if (node) return {hit, node};
      const line=rc.intersectObjects(guide.children,false).find(h=>h.object.userData.cut && h.distance<=dist+1.1);
      if (line) return {hit,line};
      const ring=hits.find(h=>h.object.userData.selectCutId!=null && h.distance<=dist);
      return {hit,ring};
    };
    type Pick = ReturnType<typeof pick>;
    type Press = {
      pointerId:number; button:number; x:number;y:number; lastX:number;lastY:number; dragged:boolean;
      mode: ReturnType<typeof navigationMode>; pivot:THREE.Vector3;
      start:Pick; cut?:CutSpecDto; role?:GizmoRole; node?:number;
      patch?:Partial<CutSpecDto>; stroke?:DraftSeg; previous:DraftSeg[]; brush?:BrushMode;
    };
    let press:Press|null=null, raf=0;
    let previousMiddle:{time:number; x:number;y:number}|null=null;
    let pending:PointerEvent|null=null;
    const setHud=(e:PointerEvent,text:string)=>{
      const rect=dom.getBoundingClientRect();
      setDragHud({text,x:Math.min(e.clientX-rect.left+17,rect.width-136),y:Math.max(4,e.clientY-rect.top-40)});
    };
    const onDown=(e:PointerEvent)=>{
      if (press || e.button>2 || !e.isPrimary) return;
      e.preventDefault();
      setMenu(null); setWarning('');
      dom.focus({preventScroll:true});
      const state=live.current;
      const start:Pick=e.button===0 ? pick(e): {hit:null};
      const mode=navigationMode(e,!start.hit && !start.node && !start.gizmo && !start.line && !start.ring);
      const box=state.shownBox();
      const center=box.getCenter(new THREE.Vector3());
      const projected=center.clone().project(camera);
      const pivot=!box.isEmpty() && Math.max(Math.abs(projected.x),Math.abs(projected.y),Math.abs(projected.z))<=1 ? center : target.clone();
      const d:Press={pointerId:e.pointerId,button:e.button,x:e.clientX,y:e.clientY,lastX:e.clientX,lastY:e.clientY,
        mode,pivot,start,dragged:false,previous:draftStrokesRef.current};
      if (!mode && e.button===0 && !submitting.current) {
        if (start.node) {
          d.node=start.node.userData.index;
          d.cut=start.node.userData.cut;
          state.onSelectPoint?.(d.node!);
        } else if (start.gizmo) {
          d.role=start.gizmo.object.userData.gizmoRole;
          d.cut=state.selected;
        } else if (state.drawing && state.tool==='brush') {
          d.brush=state.brushMode;
          d.stroke=segment();
        }
      }
      press=d;
      dom.setPointerCapture(e.pointerId);
      if (d.brush) draw(d,e);
    };
    const draw=(d:Press,e:PointerEvent)=>{
      const hit=hitOnModel(rayAt(e));
      if (!hit || !d.stroke) return;
      if (d.brush==='erase') {
        const segs:DraftSeg[]=[];
        let changed=false;
        for (const path of draftStrokesRef.current) {
          let next=segment();
          for(let i=0;i<path.three.length;i++) {
            if (path.three[i].distanceTo(hit.point)<=ERASE_RADIUS) {
              changed=true;
              if (next.cad.length>1) segs.push(next);
              next=segment();
            } else {
              next.three.push(path.three[i]); next.cad.push(path.cad[i]); next.nrm.push(path.nrm[i]);
            }
          }
          if (next.cad.length>1) segs.push(next);
        }
        if (changed) draftStrokesRef.current=segs;
      } else {
        if ((d.stroke.three.at(-1)?.distanceTo(hit.point) ?? Infinity)<BRUSH_SPACING_MM) return;
        d.stroke.three.push(hit.point); d.stroke.cad.push(toCad(hit.point,offset())); d.stroke.nrm.push(cadDir(hit.normal));
        draftStrokesRef.current=[...d.previous,d.stroke];
      }
      live.current.refreshDraft();
    };
    const moveEdit=(d:Press,e:PointerEvent)=>{
      const cut=d.cut;
      if (!cut) return;
      const ray=rayAt(e);
      const origin=toScene(cut.origin,offset());
      const n=axis(cut.normal);
      const state=live.current;
      let patch:Partial<CutSpecDto>|null=null;
      let label='';
      if (d.node!=null && cut.stroke || d.role==='move-surface') {
        const hit=hitOnModel(ray);
        if (!hit) return;
        const point=toCad(hit.point,offset());
        const from=d.node!=null && cut.stroke ? toScene(cut.stroke[d.node],offset()) : origin;
        // Silhouette or cavity jumps should not pull a knot onto a different limb.
        if (d.node!=null && cut.stroke) {
          const previous=d.patch?.stroke?.[d.node] ?? cut.stroke[d.node];
          if (hit.point.distanceTo(toScene(previous,offset()))>Math.max(5,from.distanceTo(camera.position)*.045)) return;
          patch=changeKnot(cut.stroke,d.node,point);
        } else patch={origin:point};
        const delta=hit.point.clone().sub(from);
        const value = (delta.dot(n) < 0 ? -1 : 1) * delta.length();
        if (d.node != null) state.onPointDragMm?.(value);
        label=`${value<0?'−':'+'}${delta.length().toFixed(2)} mm`;
      } else if (d.role==='move-normal') {
        const a=screen(origin),b=screen(origin.clone().add(n)).sub(a);
        const px=new THREE.Vector2(e.clientX-d.x,e.clientY-d.y);
        const mm=b.lengthSq()>.002 ? px.dot(b)/b.lengthSq() : -px.y*camera.position.distanceTo(origin)*.7/dom.clientHeight;
        const amount= e.ctrlKey || e.altKey ? mm : Math.round(mm*10)/10;
        patch={origin:toCad(origin.clone().addScaledVector(n,amount),offset())};
        label=`${amount.toFixed(2)} mm`;
      } else if (d.role==='tilt' && d.start.gizmo) {
        const grip=d.start.gizmo.point.clone().sub(origin).normalize();
        const plane=new THREE.Plane().setFromNormalAndCoplanarPoint(camera.getWorldDirection(new THREE.Vector3()),d.start.gizmo.point);
        const pt=ray.intersectPlane(plane,new THREE.Vector3());
        if (!pt) return;
        const turn=new THREE.Quaternion().setFromUnitVectors(grip,pt.sub(origin).normalize());
        const angle=2*Math.acos(THREE.MathUtils.clamp(turn.w,-1,1));
        const step=THREE.MathUtils.degToRad(SNAP_DEG);
        if (angle>1e-6 && !e.ctrlKey && !e.altKey) {
          const v=new THREE.Vector3(turn.x,turn.y,turn.z).normalize();
          turn.setFromAxisAngle(v,Math.round(angle/step)*step);
        }
        const moved=n.clone().applyQuaternion(turn).normalize();
        label=`${THREE.MathUtils.radToDeg(n.angleTo(moved)).toFixed(1)}°`;
        patch={normal:cadDir(moved)};
      }
      if (!patch) return;
      d.patch=patch;
      setTemp({...cut,...patch});
      setHud(e,state.vi ? label.replace('.',','):label);
    };
    const motion=(d:Press,e:PointerEvent)=>{
      if (!d.dragged && !endsDrag(d,e,false)) return;
      d.dragged=true;
      const dx=e.clientX-d.lastX, dy=e.clientY-d.lastY;
      d.lastX=e.clientX;d.lastY=e.clientY;
      if (d.mode) {
        if (d.mode==='pan') panBy(camera,target,dx,dy,dom.clientHeight);
        else orbitAt(camera,target,d.pivot,-dx*.008,-dy*.008,false);
        dom.style.cursor=d.mode==='pan'?'move':'grabbing';
        render.current();
      } else if (d.brush) draw(d,e);
      else if (d.cut) moveEdit(d,e);
    };
    const onMove=(e:PointerEvent)=>{
      if (press && e.pointerId!==press.pointerId) return;
      pending=e;
      if (raf) return;
      raf=requestAnimationFrame(()=>{
        raf=0;
        const ev=pending;
        if (!ev) return;
        if (press) { motion(press,ev); return; }
        const state=live.current;
        const cursor=brushCursorRef.current!;
        if (state.drawing) {
          const hit=hitOnModel(rayAt(ev));
          cursor.visible=!!hit;
          if (hit) {
            cursor.position.copy(hit.point);
            cursor.quaternion.setFromUnitVectors(new THREE.Vector3(0,0,1),hit.normal);
            const erase=state.tool==='brush' && state.brushMode==='erase';
            cursor.scale.setScalar(erase?2:state.tool==='seam'?.5:1);
          }
          render.current();
          return;
        }
        if (!state.splitActive || state.showSplit) return;
        const hover=pick(ev);
        const role=hover.gizmo?.object.userData.gizmoRole ?? null;
        setHoveredGizmo(role);
        dom.style.cursor=role || hover.node ? 'grab' : hover.line || hover.ring ? 'pointer' : '';
      });
    };
    const click=(e:PointerEvent,d:Press)=>{
      const state=live.current;
      if (d.button===1) {
        const prev=previousMiddle;
        previousMiddle={time:e.timeStamp,x:e.clientX,y:e.clientY};
        if (prev && e.timeStamp-prev.time<380 && Math.hypot(prev.x-e.clientX,prev.y-e.clientY)<6) {
          previousMiddle=null; state.fitView('home');
        }
        return;
      }
      previousMiddle=null;
      if (d.button===2) {
        const r=dom.getBoundingClientRect();
        setMenu({x:Math.max(2,Math.min(r.width-205,e.clientX-r.left)),y:Math.max(2,Math.min(r.height-200,e.clientY-r.top))});
        return;
      }
      if (submitting.current || !state.splitActive) return;
      const {hit,ring,node,line,gizmo}=d.start;
      if (state.showSplit) {
        const id=hit?.mesh.userData.id ?? null;
        state.onSelectPart?.((e.ctrlKey||e.shiftKey) && id===state.selectedPartId ? null:id);
        return;
      }
      if (state.tool==='seam') {
        if (closedRef.current) return;
        const path=cloneSegs(draftStrokesRef.current)[0] ?? segment();
        if (path.cad.length>=4 && near(path.three[0],e) && (!hit || hit.point.distanceTo(path.three[0])<4)) {
          state.storeDraft([path],true); return;
        }
        if (!hit || path.cad.length>=128) return;
        const cad=toCad(hit.point,offset());
        if (path.three.some(p=>p.distanceTo(hit.point)<.15)) return;
        path.three.push(hit.point); path.cad.push(cad); path.nrm.push(cadDir(hit.normal));
        state.storeDraft([path]);
        return;
      }
      if (node || gizmo) return;
      const cut:CutSpecDto|undefined=line?.object.userData.cut;
      const id=cut?.id ?? ring?.object.userData.selectCutId;
      if (id!=null) {
        if (cut?.stroke_kind==='seam' && cut.stroke && cut.id===state.selected?.id && hit && e.shiftKey) {
          const pts=cut.stroke.map(p=>toScene(p,offset()));
          let best=Infinity,next=0;
          pts.forEach((a,i)=>{
            const p=new THREE.Line3(a,pts[(i+1)%pts.length]).closestPointToPoint(hit.point,true,new THREE.Vector3());
            if (p.distanceToSquared(hit.point)<best) { best=p.distanceToSquared(hit.point);next=i+1; }
          });
          const patch=changeKnot(cut.stroke,next,toCad(hit.point,offset()),true);
          if (patch) { state.onUpdateCut?.(id,patch);state.onSelectPoint?.(next); }
        } else state.onSelectCut?.((e.ctrlKey||e.shiftKey) && id===state.selected?.id ? null:id);
      } else if (hit && state.tool==='pick') state.onPickCutPoint?.(toCad(hit.point,offset()),cadDir(hit.normal));
      else state.onSelectCut?.(null);
    };
    const finish=(e?:PointerEvent)=>{
      const d=press;
      if (!d || (e && e.pointerId!==d.pointerId)) return;
      press=null;
      cancelAnimationFrame(raf);raf=0;pending=null;
      if (e) motion(d,e);
      if (d.brush) {
        const changed=d.brush==='erase' ? draftStrokesRef.current!==d.previous : (d.stroke?.cad.length??0)>1;
        if (e && changed) history.current.push(draftStrokesRef.current,false);
        else draftStrokesRef.current=d.previous;
        live.current.refreshDraft();
      } else if (e && !d.dragged) click(e,d);
      else if (e && d.cut && d.patch && endsDrag(d,e,false)) live.current.onUpdateCut?.(d.cut.id,d.patch);
      else if (e && d.mode==='snap') orbitAt(camera,target,d.pivot,0,0,true);
      if (d.dragged) previousMiddle=null;
      if (d.node != null) live.current.onPointDragMm?.(null);
      setTemp(null);setDragHud(null);
      dom.style.cursor='';
      if (dom.hasPointerCapture(d.pointerId)) dom.releasePointerCapture(d.pointerId);
      render.current();
    };
    const onUp=(e:PointerEvent)=>finish(e);
    const cancel=()=>finish();
    const leave=()=>{ if (brushCursorRef.current) brushCursorRef.current.visible=false;render.current(); };
    const context=(e:Event)=>e.preventDefault();
    const wheel=(e:WheelEvent)=>{
      e.preventDefault();
      if (press) return;
      const ray=rayAt(e);
      const hit=hitOnModel(ray);
      const point=hit?.point ?? ray.intersectPlane(new THREE.Plane().setFromNormalAndCoplanarPoint(camera.getWorldDirection(new THREE.Vector3()),target),new THREE.Vector3());
      if (point) zoomAt(camera,target,point,Math.exp(THREE.MathUtils.clamp(e.deltaY * (e.deltaMode===1?.04:.0013),-.45,.45)));
      render.current();
    };
    const key=(e:KeyboardEvent)=>{
      if (e.isComposing || e.altKey) return;
      if (press && e.key==='Escape') { cancel();e.preventDefault();e.stopImmediatePropagation();return; }
      if (e.target!==dom || press) return;
      if (e.key==='Escape' && live.current.menu) {
        setMenu(null);e.preventDefault();e.stopImmediatePropagation();return;
      }
      if ((e.key==='Delete'||e.key==='Backspace') && !live.current.drawing && live.current.seam?.stroke && live.current.selectedPointIndex!=null) {
        const {seam,selectedPointIndex,onUpdateCut,onSelectPoint}=live.current;
        const patch=changeKnot(seam.stroke!,selectedPointIndex,null);
        if(patch) {onUpdateCut?.(seam.id,patch);onSelectPoint?.(null);}
        else setWarning(live.current.vi?'Cần ít nhất 4 điểm.':'At least 4 points are required.');
        e.preventDefault();e.stopImmediatePropagation();return;
      }
      const dx=e.key==='ArrowLeft'?-1:e.key==='ArrowRight'?1:0;
      const dy=e.key==='ArrowDown'?1:e.key==='ArrowUp'?-1:0;
      if (dx || dy) {
        if (e.ctrlKey || e.metaKey) panBy(camera,target,dx*24,dy*24,dom.clientHeight);
        else {
          const angle=e.shiftKey?Math.PI/2:Math.PI/12;
          orbitAt(camera,target,target,dx*angle,dy*angle,false);
        }
      } else if (['PageUp','PageDown','+','-','='].includes(e.key)) {
        zoomAt(camera,target,target,e.key==='PageDown' || e.key==='-' ? 1.2:1/1.2);
      } else if ((e.ctrlKey||e.metaKey) && e.key==='8' && live.current.selected) {
        frame(camera,target,live.current.shownBox(true),axis(live.current.selected.normal));
      } else return;
      e.preventDefault();e.stopPropagation();render.current();
    };
    dom.addEventListener('pointerdown',onDown);
    dom.addEventListener('pointermove',onMove);
    dom.addEventListener('pointerup',onUp);
    dom.addEventListener('pointercancel',cancel);
    dom.addEventListener('lostpointercapture',cancel);
    dom.addEventListener('pointerleave',leave);
    dom.addEventListener('contextmenu',context);
    dom.addEventListener('wheel',wheel,{passive:false});
    window.addEventListener('keydown',key,true);
    window.addEventListener('blur',cancel);
    return ()=>{
      cancel();cancelAnimationFrame(raf);
      dom.removeEventListener('pointerdown',onDown);
      dom.removeEventListener('pointermove',onMove);
      dom.removeEventListener('pointerup',onUp);
      dom.removeEventListener('pointercancel',cancel);
      dom.removeEventListener('lostpointercapture',cancel);
      dom.removeEventListener('pointerleave',leave);
      dom.removeEventListener('contextmenu',context);
      dom.removeEventListener('wheel',wheel);
      window.removeEventListener('keydown',key,true);
      window.removeEventListener('blur',cancel);
    };
  },[activeParts,tool,showSplit,splitActive]);

  useEffect(()=>{
    // Leaving the workspace hides its draft. Switching back must not lose undo or closure.
    if (!splitActive || drawing) refreshDraft();
    else clearDraft();
    if (brushCursorRef.current) brushCursorRef.current.visible=false;
  },[tool,showSplit,splitActive]);
  // Brush actions from the App-level shortcut dispatcher (keyed on seq; ignores a request present at mount)
  const lastBrushSeqRef = useRef(brushActionReq?.seq ?? 0);
  useEffect(() => {
    if (!brushActionReq || brushActionReq.seq === lastBrushSeqRef.current) return;
    lastBrushSeqRef.current = brushActionReq.seq;
    if (!drawing || busy) return;
    switch (brushActionReq.action) {
      case "draw":
        setBrushMode("draw");
        break;
      case "erase":
        setBrushMode("erase");
        break;
      case "undo":
        undoDraft();
        break;
      case "redo":
        redoDraft();
        break;
      case "clear":
        clearDraft();
        break;
      case 'confirm':
        void confirmDraft();
        break;
    }
  },[brushActionReq?.seq]);
  const lastViewSeqRef = useRef(cameraViewReq?.seq ?? 0);
  useEffect(()=>{
    if (!cameraViewReq || cameraViewReq.seq===lastViewSeqRef.current) return;
    lastViewSeqRef.current=cameraViewReq.seq;
    fitView(cameraViewReq.view);
  },[cameraViewReq?.seq]);
  const zoom=(factor:number)=>{
    if (cameraRef.current) zoomAt(cameraRef.current,target,target,factor);
    render.current();
  };
  const reverse=()=>{
    if (!cameraRef.current) return;
    orbitAt(cameraRef.current,target,target,Math.PI,0,false);
    render.current();
  };
  const focusFace=(peg:boolean)=>{
    if (!mating || !cameraRef.current) return;
    const obj=meshFor(peg ? activeIndex:0);
    if (!obj) return;
    const dir=axis(reports[activeIndex-1].plane_normal).multiplyScalar(peg?-1:1);
    const r=Math.max(mating.radius_mm*3,6);
    const center=toScene(mating.center,offset()).add(obj.position);
    const id=peg?activeIndex:0;
    faceFocus.current={id,box:new THREE.Box3().setFromCenterAndSize(center,new THREE.Vector3(r,r,r)),dir};
    onSelectPart?.(id);
    onIsolatePart?.(id);
  };
  const card='rounded-xl border shadow-sm text-xs font-medium';
  const tone={background:'var(--studio-surface)',borderColor:'var(--studio-border)',color:'var(--studio-ink)'};
  const icon='studio-btn grid place-items-center w-8 h-8 rounded-lg disabled:opacity-40';
  const chip='studio-btn inline-flex items-center gap-1 rounded-lg px-2 py-1.5 disabled:opacity-50';
  const chosen={background:'var(--studio-accent)',color:'var(--studio-on-accent)'};
  const shownPart=activeParts.find(p=>p.part_index===selectedPartId);
  const hasFocus=showSplit && shownPart && !hiddenPartIds.includes(shownPart.part_index) && (isolatedPart==null||isolatedPart===shownPart.part_index);
  const insetLabel=mating ? (vi?'Lỗ nhận':'Socket') : seam ? (seam.label==='Neck' ? (vi?'Sau gáy':'Nape'):(vi?'Mặt đối diện':'Reverse side')) : hasFocus ? partName(shownPart.name,lang):'';

  return (
    <div className="relative flex-1 min-w-0 h-full overflow-hidden select-none" style={{background:'var(--viewport-bg)', containerType:'inline-size'}}
      onPointerDown={()=>setMenu(null)}>
      <div ref={containerRef} className={`w-full h-full ${drawing || tool==='pick'?'cursor-crosshair':'cursor-default'}`} />
      {activeParts.length>0 && !glError && <>
        <div className="absolute top-3 right-3 flex items-start gap-2">
          <button type="button" title={`${t.resetCam} (Home)`} className={icon} onClick={()=>fitView('home')}><Home size={18}/></button>
          <svg ref={axesRef} width="76" height="76" viewBox="0 0 76 76" aria-label={vi?'Trục tọa độ':'View axes'}>
            {['X','Y','Z'].map((letter,i)=>{
              const color=['#fb9285','#90d9aa','#8bbafa'][i];
              const go=()=>{
                const camera=cameraRef.current;
                if (!camera) return;
                const dir=[new THREE.Vector3(1,0,0),new THREE.Vector3(0,0,-1),UP.clone()][i];
                if(camera.position.clone().sub(target).normalize().dot(dir)>.999) dir.negate();
                frame(camera,target,shownBox(),dir);render.current();
              };
              return <g key={letter} role="button" tabIndex={0} aria-label={`${vi?'Nhìn theo trục':'View axis'} ${letter}`} onClick={go}
                className="cursor-pointer" onKeyDown={e=>{if(e.key==='Enter'||e.key===' '){e.preventDefault();e.stopPropagation();go();}}}>
                <line stroke={color} strokeWidth={1.65}/><circle r={9} fill={color}/>
                <text fill="#151a22" fontWeight={700} fontSize={11} textAnchor="middle" y={4}>{letter}</text>
              </g>;
            })}
          </svg>
        </div>
        <div className={`absolute right-4 bottom-4 flex items-center p-1 ${card}`} style={tone}>
          <button className={icon} title={`${t.wireframe} (W)`} aria-pressed={wireframe} style={wireframe?chosen:{}} onClick={toggleWireframe}><Grid3x3 size={16}/></button>
          <button className={icon} title={`${t.plate} (P)`} aria-pressed={showPlate} style={showPlate?chosen:{}} onClick={togglePlate}><Layers size={16}/></button>
          <button className={icon} title={vi?'Thu nhỏ':'Zoom out'} onClick={()=>zoom(1.2)}><Minus size={16}/></button>
          <span ref={zoomLabel} className="tabular-nums text-center min-w-11"/>
          <button className={icon} title={vi?'Phóng to':'Zoom in'} onClick={()=>zoom(1/1.2)}><Plus size={16}/></button>
          <button className={icon} title={vi?'Vừa khung (End / F6)':'Fit (End / F6)'} onClick={()=>fitView('fit')}><Maximize2 size={16}/></button>
        </div>
        {insetLabel && [insetLabel,...(mating?[vi?'Chốt lắp':'Peg']:[])].map((label,i)=><button
          key={i} ref={i===0?insetRef:inset2Ref} type="button" title={label} disabled={!!mating && !onIsolatePart}
          className={`absolute left-4 overflow-hidden text-left ${card}`} style={{width:'clamp(108px,18%,202px)',height:'clamp(92px,21%,184px)',bottom:i===0?'16px':'calc(clamp(92px,21%,184px) + 24px)',borderColor:'var(--studio-border)',background:'transparent'}}
          onClick={()=>mating?focusFace(i===1):seam?reverse():fitView('fit')}>
          <span className="absolute top-0 left-0 right-0 h-[27px] flex items-center justify-between gap-1 px-2" style={tone}>
            <span className="truncate">{label}</span><Maximize2 size={13}/>
          </span>
        </button>)}
        {drawing && <div className={`absolute inset-x-0 mx-auto w-fit max-w-[85%] top-20 flex flex-wrap gap-1 p-1 items-center justify-center ${card}`} style={tone}>
          {tool==='brush' ? <>
            {(['draw','erase'] as BrushMode[]).map(mode=><button key={mode} className={chip} style={mode===brushMode?chosen:{}} onClick={()=>setBrushMode(mode)}>{mode==='draw'?t.brushDraw:t.brushErase}</button>)}
            {(['auto','patch','ring'] as BrushShape[]).map(shape=><button key={shape} className={chip} style={shape===brushShape?chosen:{}} onClick={()=>setBrushShape(shape)}>{shape==='auto'?(vi?'Tự động':'Auto'):shape==='patch'?(vi?'Mảng':'Patch'):(vi?'Vòng':'Ring')}</button>)}
          </> : <span className="px-2">{closed ? (vi?'Đã khép kín':'Closed') : draftInfo.pts<4 ? (vi?'Bấm lên bề mặt để thêm điểm':'Click the surface to add points') : (vi?'Bấm điểm đầu để khép kín':'Click the first point to close')}</span>}
          <span className="px-1 tabular-nums">{draftInfo.pts} {t.brushPoints}</span>
          <button className={icon} disabled={busy || !draftInfo.undo} onClick={undoDraft} title={t.brushUndo}><RotateCcw size={15}/></button>
          <button className={icon} disabled={busy || !draftInfo.strokes} onClick={clearDraft} title={t.brushClear}><X size={15}/></button>
          <button className={chip} style={chosen} disabled={busy || draftInfo.pts<4 || (tool==='seam'&&!closed)} onClick={()=>void confirmDraft()}><Check size={15}/>{vi?'Thêm đường cắt':'Add cut'}</button>
        </div>}
        {visibleCuts.some(c=>c.stroke_kind==='seam') && !drawing && <div className={`absolute left-1/2 -translate-x-1/2 max-w-[44%] pointer-events-none text-center px-2 py-1.5 ${card}`} style={{...tone,bottom:'clamp(16px, 850px - 100cqw, 66px)'}}>
          {seam ? `${seamName(seam.label,lang)} · `:''}{vi?'Màu vùng dự kiến':'Estimated coverage'}{seam && (vi?' · Shift + bấm để thêm điểm':' · Shift + click to add a point')}
        </div>}
        {menu && <div className={`absolute flex flex-col p-1.5 ${card}`} style={{...tone,left:menu.x,top:menu.y}} onPointerDown={e=>e.stopPropagation()}>
          <button className={chip} onClick={()=>{setMenu(null);fitView('fit');}}><Maximize2 size={14}/>{vi?'Vừa vùng chọn':'Fit selection'}</button>
          <button className={chip} onClick={()=>{setMenu(null);reverse();}}><RotateCcw size={14}/>{vi?'Nhìn từ phía sau':'Reverse view'}</button>
          <button className={chip} onClick={()=>{
            const camera=cameraRef.current;
            if (!camera) return;
            const dir=camera.position.clone().sub(target).setY(0);
            if (dir.lengthSq()>.001) { front.copy(dir.normalize());manualFront.current=true; }
            setMenu(null);fitView('front');
          }}><Crosshair size={14}/>{vi?'Đặt làm mặt trước':'Set front view'}</button>
          {seam?.stroke && selectedPointIndex!=null && !drawing && <button className={chip} disabled={seam.stroke.length<=4} onClick={()=>{
            const patch=changeKnot(seam.stroke!,selectedPointIndex,null);
            if (patch) {onUpdateCut?.(seam.id,patch);onSelectPoint?.(null);}
            setMenu(null);
          }}><X size={14}/>{vi?'Xóa điểm':'Remove point'}</button>}
        </div>}
        {dragHud && <div className="absolute rounded-lg pointer-events-none px-3 py-2 text-sm font-bold tabular-nums" style={{...chosen,left:dragHud.x,top:dragHud.y}}>{dragHud.text}</div>}
        {warning && <button role="alert" className={`absolute bottom-32 left-1/2 -translate-x-1/2 p-2 ${card}`} style={tone} onClick={()=>setWarning('')}>{warning}</button>}
      </>}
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
    </div>
  );
};
