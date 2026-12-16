import {
  BufferGeometry, Color, DoubleSide, DynamicDrawUsage, Float32BufferAttribute, LineBasicMaterial, LineSegments,
  Mesh, MeshBasicMaterial, OrthographicCamera, PerspectiveCamera, Raycaster, Scene, Vector2, Vector3, WebGLRenderer,
} from "three";
import { box, coarseTicks, type SurfaceModel } from "./surface";
import { studioAxis } from "./workspace";
import { palettes, type Palette, type Position } from "./document";

import { cameraName, type CameraView } from "./chart";

type Options={shading:string;delta:boolean;wire:boolean;reference?:SurfaceModel};
const deltaScale=palette(["#4b95fc","#8993a1","#ff5e6d"]);

type Point = [number, number, number];

function palette(stops:string[]) {
  const colors = stops.map(s => new Color(s));
  return Array.from({ length: 256 }, (_, i) => {
    const at = i / 255 * (colors.length - 1);
    const k = Math.min(Math.floor(at), colors.length - 2);
    return colors[k].clone().lerp(colors[k + 1], at - k);
  });
}
const scales=Object.fromEntries(Object.entries(palettes).map(([name,colors])=>[name,palette(colors)]));

function repeats(axis: number[]) {
  let count = 0;
  for (let i = 1; i < axis.length; i++) if (axis[i] === axis[i - 1]) count++;
  return count;
}

function updateGeometry(surface: BufferGeometry, lines: BufferGeometry, m: SurfaceModel, lut: Color[], smooth:boolean) {
  const xs = m.x.mesh, ys = m.y.mesh, h = m.heights;
  // Crossings of two vertical steps have wire edges but no face.
  const quads = (xs.length - 1) * (ys.length - 1) - repeats(xs) * repeats(ys);
  const edges = xs.length * (ys.length - 1) + ys.length * (xs.length - 1);
  if (surface.attributes.position?.count !== quads * 6 || lines.attributes.position?.count !== edges * 2) {
    surface.dispose();
    lines.dispose();
    const vertices = (count: number) => new Float32BufferAttribute(count * 3, 3).setUsage(DynamicDrawUsage);
    surface.setAttribute("position", vertices(quads * 6));
    surface.setAttribute("color", vertices(quads * 6));
    lines.setAttribute("position", vertices(edges * 2));
  }
  const faces = surface.attributes.position, colors = surface.attributes.color, wire = lines.attributes.position;
  // Store Y edges first so an orthographic side projection can omit the
  // coincident depth lines without regenerating the mesh on camera changes.
  let f = 0, vertical = 0, horizontal = xs.length * (ys.length - 1) * 2;
  function vertex(height:number){
    const ratio=m.high===m.low?.5:(height-m.low)/(m.high-m.low);
    const color=lut[Math.max(0,Math.min(255,Math.round(ratio*255)))];
    colors.setXYZ(f++,color.r,color.g,color.b);
  }
  for (let r = 0; r + 1 < ys.length; r++) {
    for (let c = 0; c + 1 < xs.length; c++) {
      const x = xs[c], right = xs[c + 1], y = ys[r], bottom = ys[r + 1];
      const a = m.z(h[r][c]), b = m.z(h[r][c + 1]);
      const d = m.z(h[r + 1][c]), e = m.z(h[r + 1][c + 1]);
      // Keep the wire on the quad edges only, including vertical steps.
      wire.setXYZ(horizontal++, x, y, a).setXYZ(horizontal++, right, y, b);
      wire.setXYZ(vertical++, x, y, a).setXYZ(vertical++, x, bottom, d);
      if (c + 2 === xs.length) wire.setXYZ(vertical++, right, y, b).setXYZ(vertical++, right, bottom, e);
      if (r + 2 === ys.length) wire.setXYZ(horizontal++, x, bottom, d).setXYZ(horizontal++, right, bottom, e);
      if (x === right && y === bottom) continue;
      faces.setXYZ(f, x, y, a).setXYZ(f + 1, right, y, b).setXYZ(f + 2, x, bottom, d);
      faces.setXYZ(f + 3, right, y, b).setXYZ(f + 4, right, bottom, e).setXYZ(f + 5, x, bottom, d);
      const mean = (h[r][c] + h[r][c + 1] + h[r + 1][c] + h[r + 1][c + 1]) / 4;
      if(smooth){
        vertex(h[r][c]);vertex(h[r][c+1]);vertex(h[r+1][c]);
        vertex(h[r][c+1]);vertex(h[r+1][c+1]);vertex(h[r+1][c]);
      }else for(let i=0;i<6;i++)vertex(mean);
    }
  }
  faces.needsUpdate = colors.needsUpdate = wire.needsUpdate = true;
  // Both picking and frustum culling use these bounds after an edit.
  surface.computeBoundingSphere();
  lines.computeBoundingSphere();
}

export function createRenderer(canvas: HTMLCanvasElement, axes: HTMLCanvasElement, dot: HTMLElement, xPin: HTMLElement, yPin: HTMLElement) {
  const ctx = axes.getContext("2d")!;
  const renderer = new WebGLRenderer({ canvas, alpha: true, antialias: true });
  const scene = new Scene();
  const perspective=new PerspectiveCamera(),ortho=new OrthographicCamera();
  let camera:PerspectiveCamera|OrthographicCamera=perspective;
  const mesh = new Mesh(new BufferGeometry(), new MeshBasicMaterial({
    side: DoubleSide, vertexColors: true, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1,
  }));
  const wire = new LineSegments(new BufferGeometry(), new LineBasicMaterial({ color: "#15171b" }));
  const overlay=new LineSegments(new BufferGeometry(),new LineBasicMaterial({transparent:true,opacity:.58,depthTest:false}));
  scene.add(mesh,wire,overlay);
  let lastOverlay:SurfaceModel|undefined;
  let lastSmooth=false;
  function updateOverlay(model:SurfaceModel|undefined){
    overlay.visible=!!model;
    if(model===lastOverlay)return;
    lastOverlay=model;
    overlay.geometry.dispose();
    overlay.geometry=new BufferGeometry();
    if(!model)return;
    const {heights:h,x:{mesh:x},y:{mesh:y},z}=model;
    const points=new Float32BufferAttribute(((x.length-1)*y.length+(y.length-1)*x.length)*6,3);
    let i=0;
    const point=(r:number,c:number)=>points.setXYZ(i++,x[c],y[r],z(h[r][c]));
    for(let r=0;r<y.length;r++)for(let c=0;c<x.length;c++){
      if(c){point(r,c-1);point(r,c);}
      if(r){point(r-1,c);point(r,c);}
    }
    overlay.geometry.setAttribute("position",points);
  }
  let width = 0, height = 0;
  let current: SurfaceModel | undefined;
  let currentPalette: Color[] | undefined;
  let axesKey = "";
  let corner:Point=[0,0,0];
  let view="Isometric";

  function project(p: Point) {
    const v = new Vector3(...p).project(camera);
    return { x: (v.x + 1) * width / 2, y: (1 - v.y) * height / 2 };
  }

  // Placing the three distant panes behind the transparent WebGL layer keeps
  // ticks crisp at fractional DPI and leaves the data visible during orbit.
  function drawAxes(m: SurfaceModel, names: string[], nav: CameraView, style: CSSStyleDeclaration) {
    const tone = (name: string) => style.getPropertyValue("--" + name).trim();
    const line = tone("line"), bar = tone("bar"), dim = tone("dim"), text = tone("text"), mono = tone("mono");
    // Editing a height usually leaves the projected grid and captions intact.
    const key = JSON.stringify([width, height, renderer.getPixelRatio(), nav, camera.type, m.x.ticks, m.y.ticks, m.limits,
      names, style.fontSize, style.fontFamily, mono, line, bar, dim, text]);
    if (key === axesKey) return;
    axesKey = key;
    const x = Math.sign(camera.position.x || 1) * box.x / 2;
    const y = Math.sign(camera.position.y || 1) * box.y / 2;
    const z = Math.sign(camera.position.z || 1) * box.z / 2;
    corner=[x,y,-z];
    ctx.clearRect(0, 0, width, height);
    ctx.strokeStyle = line;
    ctx.fillStyle = bar;
    ctx.lineWidth = 1;
    function path(...points: Point[]) {
      ctx.beginPath();
      for (const p of points) {
        const { x, y } = project(p);
        ctx.lineTo(x, y);
      }
      if (points.length === 4) {
        ctx.closePath();
        ctx.fill();
      }
      ctx.stroke();
    }
    ctx.globalAlpha = 0.75;
    path([-x, -y, -z], [x, -y, -z], [x, y, -z], [-x, y, -z]);
    path([-x, -y, -z], [-x, y, -z], [-x, y, z], [-x, -y, z]);
    path([-x, -y, -z], [x, -y, -z], [x, -y, z], [-x, -y, z]);
    const fontSize = Math.max(10, parseFloat(style.fontSize) * 0.9);
    ctx.font = fontSize + "px " + mono;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillStyle = dim;
    const used: { x: number; y: number; half: number }[] = [];
    function label(p: Point, text: string, right = false) {
      const q = project(p);
      const half = ctx.measureText(text).width / 2;
      if (right) q.x += half + 6;
      else q.y += Math.sign(z) * fontSize * 1.42;
      if (q.x < half || q.x > width - half || q.y < fontSize / 2 || q.y > height - fontSize / 2) return false;
      if (used.some(b => Math.abs(q.x - b.x) < half + b.half + 7 && Math.abs(q.y - b.y) < fontSize + 2)) return false;
      used.push({ ...q, half });
      ctx.globalAlpha = 1;
      ctx.fillText(text, q.x, q.y);
      ctx.globalAlpha = 0.55;
      return true;
    }
    ctx.globalAlpha = 0.55;
    // In a head-on view the depth axis projects onto one corner.
    view = cameraName(nav);
    function breakpoints(ticks:SurfaceModel["x"]["ticks"],horizontal:boolean){
      const right=!horizontal && view==="Top";
      const labels=studioAxis(ticks.map(t=>t.value));
      function paint(i:number){
        const {at,value,label:caption}=ticks[i];
        const point:Point=horizontal?[at,y,-z]:[x,at,-z];
        if(label(point,caption??(value===0?"0":labels[i]),right)){
          if(horizontal)path(point,[at,-y,-z],[at,-y,z]);
          else path(point,[-x,at,-z],[-x,at,z]);
        }
        const q=project(point);
        ctx.fillRect(q.x-.5,q.y-.5,right?4:1,right?1:4*Math.sign(z));
      }
      // Reserve room for the bounds first, then progressively fill the gaps.
      paint(0);
      const last=ticks.length-1;
      if(last)paint(last);
      function fill(a:number,b:number){
        if(b-a<=1)return;
        const mid=Math.floor((a+b)/2);
        paint(mid);
        fill(a,mid);
        fill(mid,b);
      }
      fill(0,last);
    }
    if(view!=="Side")breakpoints(m.x.ticks,true);
    if(view!=="Front")breakpoints(m.y.ticks,false);
    const side = project([x, -y, 0]).x > project([-x, y, 0]).x ? [x, -y] : [-x, y];
    for (const value of coarseTicks(m.limits.min, m.limits.max, 5, false)) {
      const at = m.z(value);
      path([x, -y, at], [-x, -y, at], [-x, y, at]);
      if (view !== "Top") label([side[0], side[1], at], String(value), true);
    }
    ctx.globalAlpha = 1;
    // Follow the near edges, as in Qt. The footer carries the same full
    // captions when an edge is too short or pans outside the viewport.
    ctx.fillStyle = text;
    ctx.font = style.fontSize + " " + style.fontFamily;
    function caption(a:Point, b:Point, text:string, gap:number, fallback:string) {
      let p = project(a), q = project(b);
      if (p.x > q.x) [p,q] = [q,p];
      const angle = Math.atan2(q.y-p.y,q.x-p.x);
      const available=Math.hypot(q.x-p.x,q.y-p.y)*1.15;
      if(ctx.measureText(text).width>available)text=fallback;
      const length = ctx.measureText(text).width;
      if(length>available)return;
      const cx = (p.x+q.x)/2 - Math.sin(angle)*gap;
      const cy = (p.y+q.y)/2 + Math.cos(angle)*gap;
      const w = Math.abs(Math.cos(angle))*length/2 + fontSize*.55;
      const h = Math.abs(Math.sin(angle))*length/2 + fontSize*.55;
      if (cx<w || cx>width-w || cy<h || cy>height-h) return;
      ctx.save();
      ctx.translate(cx,cy);
      ctx.rotate(angle);
      ctx.fillText(text,0,0);
      ctx.restore();
    }
    const gap = Math.sign(z)*fontSize*3.05;
    const maxTick = Math.max(0,...used.map(t=>t.half*2));
    const verticalGap = maxTick + fontSize*1.8;
    if (view !== "Side") caption([-x,y,-z], [x,y,-z], names[0], gap, "X");
    if (view === "Top") {
      caption([x,y,-z], [x,-y,-z], names[1], verticalGap,"Y");
      return;
    }
    if (view !== "Front") caption([x,-y,-z], [x,y,-z], names[1], gap,"Y");
    const [sx,sy] = side;
    const tilt = project([sx,sy,box.z/2]).x < project([sx,sy,-box.z/2]).x ? -1 : 1;
    caption([sx,sy,-box.z/2], [sx,sy,box.z/2], names[2], tilt*verticalGap,"Z");
  }

  function draw(model: SurfaceModel, nav: CameraView, paletteName:Palette, names:string[],options:Options) {
    const w = canvas.clientWidth, h = canvas.clientHeight;
    if (!w || !h) return;
    const dpr = window.devicePixelRatio;
    if (width !== w || height !== h || renderer.getPixelRatio() !== dpr) {
      width = w;
      height = h;
      renderer.setDrawingBufferSize(w, h, dpr);
      axes.width = Math.round(w * dpr);
      axes.height = Math.round(h * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    }
    const lut=options.delta?deltaScale:scales[paletteName];
    const smooth=options.shading==="Smooth";
    if (current !== model || currentPalette !== lut || smooth!==lastSmooth) {
      updateGeometry(mesh.geometry,wire.geometry,model,lut,smooth);
      lastSmooth=smooth;
      current = model;
      currentPalette = lut;
    }
    mesh.visible=options.shading!=="Wireframe";
    wire.visible=options.wire || !mesh.visible;
    const theme=getComputedStyle(canvas);
    const side=mesh.visible && nav.orthographic && cameraName(nav)==="Side";
    wire.geometry.setDrawRange(0,side ? model.x.mesh.length*(model.y.mesh.length-1)*2 : Infinity);
    wire.material.color.set(theme.getPropertyValue(side || !mesh.visible?"--chart":"--bg").trim());
    overlay.material.color.set(theme.getPropertyValue("--warn").trim());
    updateOverlay(options.reference);
    camera=nav.orthographic?ortho:perspective;
    const az = nav.azimuth * Math.PI / 180, el = nav.elevation * Math.PI / 180;
    const style = theme;
    const em = parseFloat(style.fontSize);
    const room = h >= 18*em && w >= 24*em;
    const scale = Math.max(1, Math.min((w-em*(room?7:3))/1.8, (h-em*(room?4:1.5))/1.7));
    const distance = 0.92 * 10;
    camera.position.set(Math.cos(el) * Math.cos(az), Math.cos(el) * Math.sin(az), Math.sin(el)).multiplyScalar(distance);
    camera.up.set(-Math.sin(el) * Math.cos(az), -Math.sin(el) * Math.sin(az), Math.cos(el));
    camera.lookAt(0, 0, 0);
    if(camera instanceof PerspectiveCamera){
      camera.aspect=w/h;
      camera.fov=Math.atan(h/(2*distance*scale))*360/Math.PI;
    }else{
      camera.right=w/(2*scale);camera.left=-camera.right;
      camera.top=h/(2*scale);camera.bottom=-camera.top;
    }
    camera.zoom = nav.zoom;
    camera.updateProjectionMatrix();
    const dy=nav.dy-(room?.06:0);
    if(nav.orthographic){
      camera.projectionMatrix.elements[12]+=2*nav.dx;
      camera.projectionMatrix.elements[13]-=2*dy;
    }else{
      camera.projectionMatrix.elements[8]-=2*nav.dx;
      camera.projectionMatrix.elements[9]+=2*dy;
    }
    camera.projectionMatrixInverse.copy(camera.projectionMatrix).invert();
    renderer.render(scene, camera);
    drawAxes(model, names, nav, style);
  }

  function mark(selection:Position|null) {
    dot.hidden = !current || selection?.row == null || selection.col == null;
    xPin.hidden=dot.hidden || view==="Side";
    yPin.hidden=dot.hidden || view==="Front";
    if (current && selection?.row != null && selection.col != null) {
      const [x,y,z]=current.point(selection.row, selection.col);
      const move=(el:HTMLElement,point:Point)=>{
        const p=project(point);
        el.style.transform=`translate(${p.x}px,${p.y}px) translate(-50%, -50%)`;
      };
      move(dot,[x,y,z]);
      move(xPin,[x,corner[1],corner[2]]);
      move(yPin,[corner[0],y,corner[2]]);
    }
  }

  function pick(clientX: number, clientY: number) {
    const rect = canvas.getBoundingClientRect();
    const ray = new Raycaster();
    ray.setFromCamera(new Vector2(
      2 * (clientX - rect.left) / rect.width - 1,
      1 - 2 * (clientY - rect.top) / rect.height,
    ), camera);
    const hit = ray.intersectObject(mesh)[0];
    return hit && current?.pick(hit.point.x, hit.point.y);
  }

  function dispose() {
    overlay.geometry.dispose();
    overlay.material.dispose();
    mesh.material.dispose();
    wire.material.dispose();
    wire.geometry.dispose();
    mesh.geometry.dispose();
    renderer.dispose();
    renderer.forceContextLoss();
  }

  return { draw, mark, pick, dispose };
}
