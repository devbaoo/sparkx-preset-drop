import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Box3, PerspectiveCamera, Vector3 } from 'three';
import * as nav from '../src/lib/studioCamera.ts';

const point = (x: number, y: number, z: number) => new Vector3(x, y, z);
function setup() {
  const camera = new PerspectiveCamera(38, 1.5, .1, 4000);
  camera.position.set(0, 0, 300);
  camera.updateMatrixWorld();
  return { camera, target: point(0, 0, 0) };
}

test('Fusion keeps left editing, locks middle pan / Shift+middle orbit / right drag orbit, snaps only Shift+right', () => {
  for (const [button, shiftKey, want] of [[0,false,null],[1,false,'pan'],[1,true,'orbit'],[2,false,'orbit'],[2,true,'snap']] as const) {
    assert.equal(nav.navigationMode({button,shiftKey}), want);
  }
  assert.equal(nav.navigationMode({button:0,ctrlKey:true}, true), 'orbit');
  assert.equal(nav.navigationMode({button:0,ctrlKey:true}, false), null);
});

test('cursor zoom anchors an off-centre surface point in both axes', () => {
  const {camera,target}=setup();
  const hit = point(37,-32,62);
  const before = hit.clone().project(camera);
  nav.zoomAt(camera,target,hit,0.55);
  const after = hit.clone().project(camera);
  assert.ok(Math.hypot(before.x-after.x,before.y-after.y) < 1e-7);
  assert.ok(camera.position.distanceTo(target) < 300);
});

test('upright orbit after panning holds the visible pivot on screen', () => {
  const {camera,target}=setup();
  const pivot = point(35,27,10);
  const before = pivot.clone().project(camera);
  nav.orbitAt(camera,target,pivot,1,.2,false);
  const after = pivot.clone().project(camera);
  assert.ok(Math.hypot(before.x-after.x,before.y-after.y) < 1e-7);
  assert.ok(camera.position.x > 100);
  nav.orbitAt(camera,target,pivot,.09,0,true);
  assert.ok(Math.abs(camera.position.y-target.y)<1e-5);
});

test('fit includes the exploded geometry even on narrow canvases', () => {
  const {camera,target}=setup();
  camera.aspect=.45;
  const box=new Box3(point(-140,0,-28),point(120,300,52));
  nav.frame(camera,target,box,point(1,.25,1));
  for (const x of [-140,120]) for(const y of [0,300]) for(const z of [-28,52]) {
    const p=point(x,y,z).project(camera);
    assert.ok(Math.max(Math.abs(p.x),Math.abs(p.y),Math.abs(p.z))<1);
  }
  assert.deepEqual(target.toArray(),[-10,150,12]);
});
