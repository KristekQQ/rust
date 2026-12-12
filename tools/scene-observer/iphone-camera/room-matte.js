// Stabilize the segmented foreground before comparing it with the optional empty room.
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
        uniform sampler2D camera,room,mask,previousCamera,previousMatte;
        uniform vec2 stepPx;
        uniform vec3 gain,bias;
        uniform bool hasReference,hasHistory;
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
            float sourceAlpha=texture2D(mask,uv).a;
            if(sourceAlpha<.01){gl_FragColor=vec4(0.);return;}
            float a=sourceAlpha;
            if(hasHistory && a>=.12 && a<.94){
                float history=texture2D(previousMatte,vec2(uv.x,1.-uv.y)).a;
                if(history>=.76 && history>a+.04){
                    vec3 move=abs(texture2D(camera,uv).rgb-texture2D(previousCamera,uv).rgb);
                    float motion=max(max(move.r,move.g),move.b);
                    if(motion<.13){
                        // Keep history inside the current silhouette when its interior fades.
                        vec2 x=vec2(stepPx.x*2.,0.),y=vec2(0.,stepPx.y*2.);
                        float core=min(a,min(texture2D(mask,uv+x).a,texture2D(mask,uv-x).a));
                        core=min(core,min(texture2D(mask,uv+y).a,texture2D(mask,uv-y).a));
                        float still=1.-smoothstep(.055,.13,motion);
                        a=mix(a,history-.04,still*smoothstep(.12,.28,core));
                    }
                }
            }
            float d=hasReference?change(uv):1.;
            if(d<.15){
                // A confidently filled patch can be a dark shirt against a dark wall.
                // Keep the stricter room test at the silhouette and on isolated specks.
                vec2 offset=stepPx*2.;
                float core=min(sourceAlpha,min(texture2D(mask,uv+offset).a,texture2D(mask,uv-offset).a));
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
    const textures=['camera','room','mask','previousCamera','previousMatte'].map((name,i)=>{
        const tex=gl.createTexture();gl.activeTexture(gl.TEXTURE0+i);gl.bindTexture(gl.TEXTURE_2D,tex);
        gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR);gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.LINEAR);
        for(const param of [gl.TEXTURE_WRAP_S,gl.TEXTURE_WRAP_T])gl.texParameteri(gl.TEXTURE_2D,param,gl.CLAMP_TO_EDGE);
        gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,1,1,0,gl.RGBA,gl.UNSIGNED_BYTE,null);
        gl.uniform1i(gl.getUniformLocation(program,name),i);return tex;
    });
    const steps=gl.getUniformLocation(program,'stepPx'), gain=gl.getUniformLocation(program,'gain'), bias=gl.getUniformLocation(program,'bias');
    const hasReference=gl.getUniformLocation(program,'hasReference'),hasHistory=gl.getUniformLocation(program,'hasHistory');
    function upload(i,source){
        gl.activeTexture(gl.TEXTURE0+i);gl.bindTexture(gl.TEXTURE_2D,textures[i]);
        gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,source);
    }
    const sample=document.createElement('canvas'); sample.width=24;sample.height=32;
    const sampler=sample.getContext('2d',{willReadFrequently:true});
    function pixels(source){sampler.drawImage(source,0,0,24,32);return sampler.getImageData(0,0,24,32).data;}
    let reference=null,ratio=0,sampledAt=-Infinity,previousAt=-Infinity,historyWidth=0,historyHeight=0;
    function setReference(image){
        upload(1,image);reference=pixels(image);ratio=(image.naturalWidth||image.width)/(image.naturalHeight||image.height);
        sampledAt=previousAt=-Infinity;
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
    return {setReference,reset(){previousAt=-Infinity;},apply(image,mask,now){
        if(gl.isContextLost()){previousAt=-Infinity;return mask;}
        const useReference=reference!==null && Math.abs(mask.width/mask.height-ratio)<=.02;
        if(historyWidth!==mask.width||historyHeight!==mask.height){
            output.width=historyWidth=mask.width;output.height=historyHeight=mask.height;
            gl.activeTexture(gl.TEXTURE4);gl.bindTexture(gl.TEXTURE_2D,textures[4]);
            gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,output.width,output.height,0,gl.RGBA,gl.UNSIGNED_BYTE,null);
            previousAt=-Infinity;
        }
        if(useReference&&now-sampledAt>400){adjustExposure(image);sampledAt=now;}
        gl.viewport(0,0,output.width,output.height);gl.uniform2f(steps,1/output.width,1/output.height);
        const interval=now-previousAt;
        const useHistory=interval>0 && interval<=200;
        gl.uniform1i(hasReference,useReference);
        gl.uniform1i(hasHistory,useHistory);
        upload(0,image);upload(2,mask);
        gl.activeTexture(gl.TEXTURE3);
        gl.bindTexture(gl.TEXTURE_2D,useHistory?textures[3]:textures[0]);
        gl.drawArrays(gl.TRIANGLES,0,3);
        gl.activeTexture(gl.TEXTURE4);
        // History remains in framebuffer coordinates. It is sampled with Y flipped above.
        gl.copyTexSubImage2D(gl.TEXTURE_2D,0,0,0,0,0,output.width,output.height);
        const previousCamera=textures[3];
        textures[3]=textures[0];textures[0]=previousCamera;
        previousAt=now;
        return output;
    }};
}
const roomMatte=createRoomMatte();
async function loadRoomReference(){
    const saved=localStorage.getItem('camera.emptyRoom.rear1x');
    if(!saved)return;
    const image=new Image();image.src=saved;
    await image.decode();roomMatte?.setReference(image);
}
loadRoomReference().catch(console.warn);
