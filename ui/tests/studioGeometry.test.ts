import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Vector3, Ray, Mesh, BufferGeometry, Float32BufferAttribute } from 'three';
import * as edit from '../src/lib/studioGeometry.ts';
test('inactive handles stay distinct at full-figure scale, but grow in a close-up',()=>{
  assert.ok(edit.knotRadiusPx(false,.37)<2.6);
  assert.ok(edit.knotRadiusPx(false,.08)>=4);
  assert.ok(edit.knotRadiusPx(true,.37)>5);
});

test('surface picker selects nearest actual visible triangle, including translated parts',()=>{
  const mesh = new Mesh(new BufferGeometry().setAttribute('position',new Float32BufferAttribute([
    1,0,0, 4,0,0, 4,4,0,
    1,0,2, 4,0,2, 4,4,2,
  ],3)));
  mesh.position.set(10,0,1);
  const pick=edit.surfacePicker(mesh);
  const ray=new Ray(new Vector3(12,1,10),new Vector3(0,0,-1));
  assert.deepEqual(pick(ray)?.point.toArray(),[12,1,3]);
  assert.ok(pick(ray)?.normal.equals(new Vector3(0,0,1)));
  mesh.visible=false;
  assert.equal(pick(ray),null);
});

const knots: [number,number,number][] = [[11,10,30],[15,12,32],[15,16,31],[11,18,30]];

test('drag edits a single nonplanar surface anchor, recalculates centroid and leaves the source untouched',()=>{
  const patch = edit.changeKnot(knots,1,[15,12,35]);
  assert.deepEqual(patch.stroke,[[11,10,30],[15,12,35],[15,16,31],[11,18,30]]);
  assert.deepEqual(patch.origin,[13,14,31.5]);
  assert.equal(knots[1][2],32);
  assert.equal(edit.changeKnot(knots,1,null),null);
  const extended=edit.changeKnot(knots,2,[16,14,32],true);
  assert.deepEqual(edit.changeKnot(extended.stroke,2,null).stroke,knots);
});

test('surface draft requires deliberate close and 4–128 finite, non-repeated anchors',()=>{
  assert.equal(edit.canSubmitSeam(knots,false),false);
  assert.equal(edit.canSubmitSeam(knots,true),true);
  assert.equal(edit.canSubmitSeam(knots.slice(1),true),false);
  assert.equal(edit.canSubmitSeam([...knots,knots[0]],true),false);
  assert.equal(edit.canSubmitSeam([...knots,[NaN,2,2]],true),false);
  assert.equal(edit.canSubmitSeam(Array.from({length:129},(_,i)=>[i,0,0]),true),false);
});

test('draft history undoes a closed loop to its open form, then redoes closure',()=>{
  const history=edit.createDraftHistory<number>();
  history.push([1,2,3,4],false);
  history.push([1,2,3,4],true);
  assert.deepEqual(history.undo(),{paths:[1,2,3,4],closed:false});
  assert.deepEqual(history.redo(),{paths:[1,2,3,4],closed:true});
  history.undo();
  history.push([1,2,3,4,5],false);
  assert.equal(history.redo(),null);
});

test('draft user tint picks only the connected branch crossed by its local loop',()=>{
  const square=(x:number,z:number)=>[[x-1,-1,z],[x+1,-1,z],[x+1,1,z],[x-1,1,z]];
  const tube=(x:number)=>{
    const [a,b]=[square(x,-1),square(x,2)];
    return a.flatMap((v,i)=>[v,b[i],a[(i+1)%4],a[(i+1)%4],b[i],b[(i+1)%4]]).flat();
  };
  const mesh=edit.draftSurface(new Float32Array([...tube(0),...tube(6)]));
  const mask=mesh(new Vector3(0,0,0),new Vector3(0,0,1),square(0,0).map(p=>new Vector3(...p)));
  assert.equal(mask[0],0);
  assert.equal(mask[1],1);
  assert.equal(mask[25],0);
});

test('joint focus uses the actual centres of both mating features after independent part translations',()=>{
  const pair=edit.jointPair([120,45,81],{cx:115,cy:51,zBase:2},new Vector3(0,0,0),new Vector3(12,20,-4));
  assert.deepEqual(pair.socket.toArray(),[5,79,6]);
  assert.deepEqual(pair.peg.toArray(),[17,99,2]);
});

test('drags do not commit after cancellation; pointer-up always includes its last sample',()=>{
  const drag={pointerId:3,x:10,y:50};
  assert.equal(edit.endsDrag(drag,{pointerId:4,clientX:12,clientY:90},false), false);
  assert.equal(edit.endsDrag(drag,{pointerId:3,clientX:19,clientY:90},true),false);
  assert.equal(edit.endsDrag(drag,{pointerId:3,clientX:10,clientY:50},false),false);
  assert.equal(edit.endsDrag(drag,{pointerId:3,clientX:30,clientY:50},false),true);
});
