// Compare the already segmented foreground with a fixed, empty view of this lens.
// The reference is replaced only by an explicit empty-room capture.
function createRoomMatte() {
    const output=document.createElement('canvas');
    const gl=output.getContext('webgl',{alpha:true,antialias:false,depth:false,stencil:false,premultipliedAlpha:true});
    if(!gl)return null;
    const program=gl.createProgram();
    function attach(type,source){
        const shader=gl.createShader(type);
        gl.shaderSource(shader,source);gl.compileShader(shader);
        if(!gl.getShaderParameter(shader,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(shader));
        gl.attachShader(program,shader);
    }
    attach(gl.VERTEX_SHADER,`attribute vec2 p;varying vec2 uv;
        void main(){uv=vec2(p.x*.5+.5,.5-p.y*.5);gl_Position=vec4(p,0.,1.);}`);
    attach(gl.FRAGMENT_SHADER,`precision highp float;
        varying vec2 uv;
        uniform sampler2D camera,room,mask;
        uniform vec2 stepPx;
        uniform vec3 gain,bias;
        float difference(vec3 c,vec2 pos){
            vec3 b=clamp(texture2D(room,pos).rgb*gain+bias,0.,1.);
            vec3 d=abs(c-b);
            return max(max(d.r,d.g),d.b);
        }
        float change(vec2 pos){
            vec3 c=texture2D(camera,pos).rgb;
            float d=difference(c,pos);
            // Stabilization and autofocus can shift a hard desk edge by a few pixels.
            d=min(d,difference(c,pos+vec2(stepPx.x,0.)));
            d=min(d,difference(c,pos-vec2(stepPx.x,0.)));
            d=min(d,difference(c,pos+vec2(0.,stepPx.y)));
            return min(d,difference(c,pos-vec2(0.,stepPx.y)));
        }
        void main(){
            float a=texture2D(mask,uv).a;
            if(a<.01){gl_FragColor=vec4(0.);return;}
            float d=change(uv);
            if(d<.15){
                // A confidently filled patch can be a dark shirt against a dark wall.
                // Keep the stricter room test at the silhouette and on isolated specks.
                vec2 offset=stepPx*2.;
                float core=min(a,min(texture2D(mask,uv+offset).a,texture2D(mask,uv-offset).a));
                core=min(core,min(texture2D(mask,uv+vec2(offset.x,-offset.y)).a,
                                  texture2D(mask,uv+vec2(-offset.x,offset.y)).a));
                float support=smoothstep(.86,.99,core);
                float upper=mix(.15,.075,support);
                if(d<upper)d=max(d,change(uv+stepPx*1.7));
                if(d<upper)d=max(d,change(uv-stepPx*1.7));
                a*=smoothstep(mix(.055,.031,support),upper,d);
            }
            gl_FragColor=vec4(a);
        }`);
    gl.linkProgram(program);
    if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(program));
    gl.useProgram(program);
    const vbo=gl.createBuffer();gl.bindBuffer(gl.ARRAY_BUFFER,vbo);
    gl.bufferData(gl.ARRAY_BUFFER,new Float32Array([-1,-1,3,-1,-1,3]),gl.STATIC_DRAW);
    const p=gl.getAttribLocation(program,'p');gl.enableVertexAttribArray(p);gl.vertexAttribPointer(p,2,gl.FLOAT,false,0,0);
    const textures=['camera','room','mask'].map((name,i)=>{
        const tex=gl.createTexture();gl.activeTexture(gl.TEXTURE0+i);gl.bindTexture(gl.TEXTURE_2D,tex);
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR);gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.LINEAR);
        for(const param of [gl.TEXTURE_WRAP_S,gl.TEXTURE_WRAP_T])gl.texParameteri(gl.TEXTURE_2D,param,gl.CLAMP_TO_EDGE);
        gl.uniform1i(gl.getUniformLocation(program,name),i);return tex;
    });
    const steps=gl.getUniformLocation(program,'stepPx'), gain=gl.getUniformLocation(program,'gain'), bias=gl.getUniformLocation(program,'bias');
    function upload(i,source){
        gl.activeTexture(gl.TEXTURE0+i);gl.bindTexture(gl.TEXTURE_2D,textures[i]);
        gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,source);
    }
    const sample=document.createElement('canvas'); sample.width=24;sample.height=32;
    const sampler=sample.getContext('2d',{willReadFrequently:true});
    function pixels(source){sampler.drawImage(source,0,0,24,32);return sampler.getImageData(0,0,24,32).data;}
    let reference=null,ratio=0,sampledAt=-Infinity;
    function setReference(image){
        upload(1,image);reference=pixels(image);ratio=(image.naturalWidth||image.width)/(image.naturalHeight||image.height);
        sampledAt=-Infinity;
    }
    function adjustExposure(image){
        const current=pixels(image), gains=[],offsets=[];
        for(let c=0;c<3;c++){
            const ratios=[],residual=[];
            for(let i=c;i<reference.length;i+=4){
                if(reference[i]>28 && reference[i]<219 && current[i]<248)ratios.push(current[i]/reference[i]);
            }
            ratios.sort((a,b)=>a-b);
            const g=Math.min(1.7,Math.max(.55,ratios[ratios.length>>1]||1));
            for(let i=c;i<reference.length;i+=4)residual.push(current[i]-reference[i]*g);
            residual.sort((a,b)=>a-b);gains.push(g);offsets.push(Math.max(-24,Math.min(24,residual[residual.length>>1]))/255);
        }
        gl.uniform3fv(gain,gains);gl.uniform3fv(bias,offsets);
    }
    return {setReference,apply(image,mask,now){
        if(!reference || Math.abs(mask.width/mask.height-ratio)>.02 || gl.isContextLost())return mask;
        if(output.width!==mask.width||output.height!==mask.height){output.width=mask.width;output.height=mask.height;}
        if(now-sampledAt>400){adjustExposure(image);sampledAt=now;}
        gl.viewport(0,0,output.width,output.height);gl.uniform2f(steps,1/output.width,1/output.height);
        upload(0,image);upload(2,mask);gl.drawArrays(gl.TRIANGLES,0,3);
        return output;
    }};
}
const roomMatte=createRoomMatte();
async function loadRoomReference(){
    const saved=localStorage.getItem('camera.emptyRoom.rear1x');
    const image=new Image();image.src=saved||'room-reference.jpg';
    await image.decode();roomMatte?.setReference(image);
}
loadRoomReference().catch(console.warn);
