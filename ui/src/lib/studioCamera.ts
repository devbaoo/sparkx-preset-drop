import { Box3, MathUtils, PerspectiveCamera, Quaternion, Spherical, Vector3 } from 'three';

/** Resolve on press (not move): releasing Shift mid-orbit must not start panning. */
export function navigationMode(e: {button: number; shiftKey?: boolean; ctrlKey?: boolean; metaKey?: boolean}, empty = false) {
  if (e.button === 1) return e.shiftKey ? 'orbit' : 'pan';
  if (e.button === 2) return e.shiftKey ? 'snap' : 'orbit';
  if (e.button === 0 && empty && (e.ctrlKey || e.metaKey)) return 'orbit';
  return null;
}

function update(camera: PerspectiveCamera, target: Vector3) {
  camera.lookAt(target);
  camera.updateMatrixWorld();
}

/** Scale the whole eye-to-target segment around the actual hit, not around the viewport centre. */
export function zoomAt(camera: PerspectiveCamera, target: Vector3, hit: Vector3, factor: number) {
  const distance = camera.position.distanceTo(target);
  const ratio = MathUtils.clamp(distance * factor, 2, camera.far * .8) / distance;
  camera.position.lerp(hit, 1 - ratio);
  target.lerp(hit, 1 - ratio);
  update(camera,target);
}

export function panBy(camera: PerspectiveCamera, target: Vector3, dx: number, dy: number, height: number) {
  const scale = 2 * camera.position.distanceTo(target) * Math.tan(MathUtils.degToRad(camera.fov / 2)) / Math.max(1,height);
  const delta = new Vector3(-dx,dy,0).applyQuaternion(camera.quaternion).multiplyScalar(scale);
  camera.position.add(delta);
  target.add(delta);
  update(camera,target);
}

/** Rotate both eye and target so a panned pivot stays on its original screen pixel. */
export function orbitAt(camera: PerspectiveCamera, target: Vector3, pivot: Vector3, yaw: number, pitch: number, snap: boolean) {
  const sphere = new Spherical().setFromVector3(camera.position.clone().sub(target));
  sphere.theta += yaw;
  sphere.phi = MathUtils.clamp(sphere.phi + pitch, 0, Math.PI);
  if (snap) {
    const step = Math.PI / 4;
    sphere.theta = Math.round(sphere.theta / step) * step;
    sphere.phi = Math.round(sphere.phi / step) * step;
  }
  sphere.makeSafe();
  const rotation = new Quaternion().setFromEuler(camera.rotation.clone().set(sphere.phi - Math.PI / 2,sphere.theta,0,'YXZ'))
    .multiply(camera.quaternion.clone().invert());
  const centre = pivot.clone();
  for (const p of [camera.position,target]) p.sub(centre).applyQuaternion(rotation).add(centre);
  update(camera,target);
}

/** Fit all eight corners in camera space, including changes in aspect ratio and depth. */
export function frame(camera: PerspectiveCamera, target: Vector3, box: Box3, direction: Vector3, margin = 1.08) {
  if (box.isEmpty() || !direction.lengthSq()) return;
  const dir = direction.clone().normalize();
  if (Math.abs(dir.y) > .999999) dir.z = 1e-5;
  const center = box.getCenter(new Vector3());
  camera.position.copy(center).add(dir);
  update(camera, center);
  const inverse = camera.quaternion.clone().invert();
  const slope = Math.tan(MathUtils.degToRad(camera.fov / 2));
  let distance = 3;
  for (const x of [box.min.x,box.max.x]) for (const y of [box.min.y,box.max.y]) for (const z of [box.min.z,box.max.z]) {
    const p = new Vector3(x,y,z).sub(center).applyQuaternion(inverse);
    distance = Math.max(distance, p.z + Math.max(2,margin * Math.max(Math.abs(p.x) / camera.aspect, Math.abs(p.y)) / slope));
  }
  camera.far = Math.max(4000, distance * 4);
  camera.updateProjectionMatrix();
  target.copy(center);
  camera.position.copy(target).addScaledVector(dir,distance);
  update(camera,target);
}
