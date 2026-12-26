import { Box3, Mesh, Ray, Triangle, Vector3 } from 'three';

/** Preview parts are non-indexed and only translated. Bucket by triangle centroid, but test
 * each bucket's real bounds so even a large triangle straddling several cells is pickable. */
export function surfacePicker(mesh: Mesh) {
  const position = mesh.geometry.getAttribute('position');
  const cells = new Map<number, {bounds: Box3; faces: number[]}>();
  mesh.geometry.computeBoundingBox();
  const bounds = mesh.geometry.boundingBox!;
  const scale = bounds.getSize(new Vector3());
  const cell = Math.max(1e-6, Math.max(scale.x,scale.y,scale.z) / 32);
  const a = new Vector3(), b = new Vector3(), c = new Vector3(), center = new Vector3();
  function triangle(i:number) {
    a.fromBufferAttribute(position,i);
    b.fromBufferAttribute(position,i+1);
    c.fromBufferAttribute(position,i+2);
  }
  for (let i=0; i+2<position.count; i+=3) {
    triangle(i);
    center.copy(a).add(b).add(c).divideScalar(3).sub(bounds.min).divideScalar(cell).floor();
    const key = center.x + center.y * 64 + center.z * 4096;
    let bin = cells.get(key);
    if (!bin) cells.set(key,bin = {bounds:new Box3(), faces:[]});
    bin.faces.push(i);
    bin.bounds.expandByPoint(a).expandByPoint(b).expandByPoint(c);
  }
  const bins = [...cells.values()];
  return (worldRay: Ray) => {
    if (!mesh.visible) return null;
    const ray = worldRay.clone();
    ray.origin.sub(mesh.position);
    const point = new Vector3(), normal = new Vector3(), hit = new Vector3();
    let distance = Infinity;
    for (const bin of bins) {
      if (!ray.intersectsBox(bin.bounds)) continue;
      for (const i of bin.faces) {
        triangle(i);
        if (!ray.intersectTriangle(a,b,c,true,hit)) continue;
        const d = ray.origin.distanceTo(hit);
        if (d >= distance) continue;
        distance = d;
        point.copy(hit).add(mesh.position);
        Triangle.getNormal(a,b,c,normal);
      }
    }
    return Number.isFinite(distance) ? {point,normal,distance,mesh} : null;
  };
}

// At whole-model scale 24 control points can fit on a 60px-wide collar. Keep their
// visual footprint small without shrinking the independent pointer hit region.
export function knotRadiusPx(active:boolean, mmPerPixel:number) {
  return active ? 6 : Math.min(4.5, Math.max(2.2, .86 / mmPerPixel));
}

type Point = [number,number,number];
export type Offset = {cx:number; cy:number; zBase:number};
export function toScene([x,y,z]: Point, {cx,cy,zBase}: Offset) {
  return new Vector3(x - cx,z - zBase,cy - y);
}
export function toCad({x,y,z}: Vector3, {cx,cy,zBase}: Offset): Point {
  return [x + cx,cy - z,y + zBase];
}

export function canSubmitSeam(knots: Point[], closed: boolean) {
  return closed && knots.length >= 4 && knots.length <= 128 && knots.every(p => p.every(Number.isFinite)) &&
    new Set(knots.map(p => p.join(','))).size === knots.length;
}

/** The insertion axis is independent of surface edits. Preserve knot order, never project onto a plane. */
export function changeKnot(knots: Point[], index: number, point: Point | null, insert = false) {
  if (!Number.isInteger(index) || index < 0 || index >= knots.length + Number(insert)) return null;
  const stroke = knots.slice();
  if (point) stroke.splice(index, insert ? 0 : 1,point);
  else stroke.splice(index,1);
  if (!canSubmitSeam(stroke,true)) return null;
  const origin: Point = [0,0,0];
  for (const p of stroke) for (let i=0;i<3;i++) origin[i] += p[i] / stroke.length;
  return {stroke,origin};
}

/** Explode translates the mesh; the joint centre itself always comes from its split report. */
export function jointPair(center: Point, offset: Offset, torsoTranslation: Vector3, partTranslation: Vector3) {
  const p = toScene(center,offset);
  return {socket:p.clone().add(torsoTranslation), peg:p.add(partTranslation)};
}

export function endsDrag(start: {pointerId:number;x:number;y:number}, event: Pick<PointerEvent,'pointerId'|'clientX'|'clientY'>, cancelled: boolean) {
  return !cancelled && start.pointerId === event.pointerId && Math.hypot(event.clientX - start.x,event.clientY - start.y) >= 3;
}

// A closure is a real edit: undoing it should reopen, not erase the final anchor.
export function createDraftHistory<T>() {
  type Entry = { paths:T[]; closed:boolean };
  const entries: Entry[] = [{paths:[], closed:false}];
  let index=0;
  return {
    get canUndo() { return index > 0; },
    get canRedo() { return index < entries.length-1; },
    push(paths:T[],closed:boolean) {
      entries.length = index+1;
      entries.push({paths,closed});
      index++;
    },
    undo() { return index>0 ? entries[--index] : null; },
    redo() { return index+1<entries.length ? entries[++index] : null; },
  };
}

/** Fast, explicitly indicative skin tint. Weld the preview's shared positions once.
 * Flood only the connected positive branch nearest the guide: a different branch
 * crossing the insertion plane must not light up. The native cutter is authoritative. */
export function draftSurface(positions:Float32Array) {
  const count=positions.length/3;
  const ids=new Uint32Array(count), first=new Int32Array(count).fill(-1), next=new Int32Array(count);
  const vertices:number[]=[];
  const hash=new Map<number,number>();
  const words=new Uint32Array(positions.buffer,positions.byteOffset,positions.length);
  // Buckets resolve 32-bit collisions by checking all three actual coordinates.
  const chain=new Int32Array(count).fill(-1);
  for(let i=0;i<count;i++) {
    const k=3*i;
    const key=Math.imul(words[k],73856093)^Math.imul(words[k+1],19349663)^Math.imul(words[k+2],83492791);
    let id=hash.get(key) ?? -1;
    while(id>=0) {
      const j=vertices[id];
      if(positions[k]===positions[j] && positions[k+1]===positions[j+1] && positions[k+2]===positions[j+2]) break;
      id=chain[id];
    }
    if(id<0) {
      id=vertices.length;vertices.push(k);chain[id]=hash.get(key) ?? -1;hash.set(key,id);
    }
    ids[i]=id;next[i]=first[id];first[id]=i;
  }
  const signs=new Float32Array(vertices.length), queue=new Uint32Array(vertices.length);
  return (origin:Vector3,normal:Vector3,knots:Vector3[])=>{
    const mask=new Uint8Array(count);
    if(knots.length<4) return mask;
    const maxRadius2=knots.reduce((r,p)=>Math.max(r,p.distanceToSquared(origin)),0);
    const delta=new Vector3();
    const heights=knots.map(p=>delta.copy(p).sub(origin).dot(normal));
    let start=-1, nearest=Infinity;
    for(let i=0;i<vertices.length;i++) {
      const p=delta.fromArray(positions,vertices[i]);
      const distance=p.distanceToSquared(knots[0]);
      const radius=p.distanceToSquared(origin);
      let signed=p.sub(origin).dot(normal);
      // Local height field only near the rim. Interior of the branch uses its outward direction.
      if(radius<maxRadius2*2.25 && Math.abs(signed)<Math.sqrt(maxRadius2)*.75) {
        let num=0,den=0;
        p.add(origin);
        for(let j=0;j<knots.length;j++) {
          const weight=1/Math.max(.0001,p.distanceToSquared(knots[j]));
          num+=weight*heights[j];den+=weight;
        }
        signed-=num/den;
      }
      signs[i]=signed;
      if(signed>0 && distance<nearest) {start=i;nearest=distance;}
    }
    if(start<0) return mask;
    let head=0,tail=0;
    queue[tail++]=start; signs[start]=0;
    while(head<tail) {
      const v=queue[head++];
      for(let e=first[v];e>=0;e=next[e]) {
        mask[e]=1;
        const base=e-e%3;
        for(let j=base;j<base+3;j++) {
          const n=ids[j];
          if(signs[n]>0) { signs[n]=0;queue[tail++]=n; }
        }
      }
    }
    return mask;
  };
}
