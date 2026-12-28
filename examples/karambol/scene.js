import init,{Demo} from './karambol_web.js';

/** @param {HTMLCanvasElement} canvas @param {() => void} repaint */
export async function createScene(canvas,repaint){
    await init();
    const scene=await Demo.create(canvas);
    function resize(){
        if(canvas.hidden||canvas.dataset.presenting)return;
        const w=canvas.clientWidth,h=canvas.clientHeight;
        if(!w||!h)return;
        const scale=Math.min(window.devicePixelRatio||1,2,2048/w,1600/h);
        scene.resize(Math.round(w*scale),Math.round(h*scale));
        requestAnimationFrame(repaint);
    }
    new ResizeObserver(resize).observe(canvas);
    resize();
    return {scene,resize};
}
