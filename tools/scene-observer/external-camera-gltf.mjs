const length=v=>Math.hypot(...v);
const dot=(a,b)=>a.reduce((s,x,i)=>s+x*b[i],0);
const cross=(a,b)=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const normalized=v=>{const n=length(v);if(n<1e-8)throw Error('Směr externí kamery je nulový');return v.map(x=>x/n);};

function quaternionFromColumns(x,y,z){
  const m00=x[0],m01=y[0],m02=z[0],m10=x[1],m11=y[1],m12=z[1],m20=x[2],m21=y[2],m22=z[2];
  const trace=m00+m11+m22;let q;
  if(trace>0){const s=Math.sqrt(trace+1)*2;q=[(m21-m12)/s,(m02-m20)/s,(m10-m01)/s,.25*s];}
  else if(m00>m11&&m00>m22){const s=Math.sqrt(1+m00-m11-m22)*2;q=[.25*s,(m01+m10)/s,(m02+m20)/s,(m21-m12)/s];}
  else if(m11>m22){const s=Math.sqrt(1+m11-m00-m22)*2;q=[(m01+m10)/s,.25*s,(m12+m21)/s,(m02-m20)/s];}
  else{const s=Math.sqrt(1+m22-m00-m11)*2;q=[(m02+m20)/s,(m12+m21)/s,.25*s,(m10-m01)/s];}
  return q;
}

export function normalizeExternalCamera(value){
  if(!value||typeof value!=='object')throw Error('Chybí kalibrace externí kamery');
  const vec=(key,n)=>{const v=value[key];if(!Array.isArray(v)||v.length!==n||!v.every(Number.isFinite))throw Error(`Neplatná kalibrace: ${key}`);return v;};
  const eye=vec('eye',3),forward=normalized(vec('forward',3)),sourceUp=vec('up',3);
  const right=normalized(cross(forward,sourceUp));
  const up=normalized(cross(right,forward));
  const width=value.width,height=value.height,fy=value.fy;
  if(![width,height,fy].every(Number.isFinite)||width<=0||height<=0||fy<=0)throw Error('Neplatné rozměry externí kamery');
  if(eye[1]<=0)throw Error('Externí kamera musí být nad podlahou');
  const rotation=quaternionFromColumns(right,up,forward.map(x=>-x));
  return {eye:[...eye],forward,up,width,height,fy,rotation,aspect:width/height,yfov:2*Math.atan(height/(2*fy))};
}

/** Create a camera-only glTF. Its camera node preserves the calibrated roll/up axis. */
export function createExternalCameraGltfUrl(camera){
  const data=normalizeExternalCamera(camera);
  const gltf={asset:{version:'2.0',generator:'scene-observer-external-camera'},scene:0,scenes:[{nodes:[0]}],nodes:[{name:'External calibrated camera',camera:0,translation:data.eye,rotation:data.rotation}],cameras:[{name:'External calibrated camera',type:'perspective',perspective:{aspectRatio:data.aspect,yfov:data.yfov,znear:.01}}]};
  return URL.createObjectURL(new Blob([JSON.stringify(gltf)],{type:'model/gltf+json'}));
}
