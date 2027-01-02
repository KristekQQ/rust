// Simulated XR projection layer backed by real two-layer WebGPU textures.
// Keep each suite's readbacks and validation scope isolated to its own device.
export function gpuBindingClass({width,height,bindings,validationErrors}) {
    return class SimulatedGPUBinding {
        constructor(session,device) {
            this.session=session;this.device=device;this.subimages=[];bindings.push(this);
            this.instanceUploads=0;
            const writeBuffer=device.queue.writeBuffer.bind(device.queue);
            device.queue.writeBuffer=(buffer,...args)=>{if(buffer.label==='imported instance page')this.instanceUploads++;return writeBuffer(buffer,...args);};
            // Observe actual attachment writes and the submit that contains them.
            this.submissions=[];this.presentationWrites=[];this.colorViews=new WeakMap();this.depthViews=new WeakSet();
            const commandLabels=new WeakMap(),commandWrites=new WeakMap(),makeEncoder=device.createCommandEncoder.bind(device),submit=device.queue.submit.bind(device.queue);
            device.createCommandEncoder=(...args)=>{
                const encoder=makeEncoder(...args),writes=[],labels=[],begin=encoder.beginRenderPass.bind(encoder),finish=encoder.finish.bind(encoder);
                encoder.beginRenderPass=descriptor=>{
                    labels.push(descriptor.label??'unnamed');
                    for(const attachment of descriptor.colorAttachments){
                        if(attachment&&this.colorViews.has(attachment.view))writes.push({layer:this.colorViews.get(attachment.view),depthAttached:!!descriptor.depthStencilAttachment,browserDepth:this.depthViews.has(descriptor.depthStencilAttachment?.view)});
                    }
                    return begin(descriptor);
                };
                encoder.finish=(...args)=>{const buffer=finish(...args);commandWrites.set(buffer,writes);commandLabels.set(buffer,labels);return buffer;};
                return encoder;
            };
            device.queue.submit=buffers=>{
                const list=Array.from(buffers),writes=list.flatMap(buffer=>commandWrites.get(buffer)??[]);
                this.submissions.push({buffers:list.length,labels:list.flatMap(buffer=>commandLabels.get(buffer)??[]),writes:writes.length});
                if(writes.length)this.presentationWrites.push(writes);
                submit(list);
            };
            device.addEventListener('uncapturederror',event=>validationErrors.push(String(event.error)));
            device.pushErrorScope('validation');this.scopeOpen=true;
            // The shared simulator emits OpenGL projections. The WebGPU XR runtime emits depth 0..1.
            const schedule=session.requestAnimationFrame.bind(session);
            session.requestAnimationFrame=callback=>schedule((time,frame)=>callback(time,{
                session:frame.session,getPose:(...args)=>frame.getPose(...args),
                getViewerPose:space=>{
                    const pose=frame.getViewerPose(space);if(!pose)return null;
                    return {...pose,views:pose.views.map(view=>{
                        const projectionMatrix=view.projectionMatrix.slice();
                        if(view.eye==='left')projectionMatrix[8]+=this.leftProjectionShift??0;
                        for(let column=0;column<4;column++)projectionMatrix[column*4+2]=(projectionMatrix[column*4+2]+projectionMatrix[column*4+3])/2;
                        return {...view,projectionMatrix};
                    })};
                }
            }));
        }
        createProjectionLayer(options) {
            if(!['rgba8unorm','bgra8unorm','rgba16float'].includes(options.colorFormat))throw new Error(`Unsupported XR projection color format: ${options.colorFormat}`);
            this.options=options;
            const texture=format=>this.device.createTexture({size:[width,height,2],format,usage:GPUTextureUsage.RENDER_ATTACHMENT|GPUTextureUsage.COPY_SRC});
            this.color=texture(options.colorFormat);this.depth=texture(options.depthStencilFormat);
            this.viewCreations={color:0,depth:0};
            const colorView=this.color.createView.bind(this.color),depthView=this.depth.createView.bind(this.depth);
            this.color.createView=descriptor=>{this.viewCreations.color++;const view=colorView(descriptor);this.colorViews.set(view,descriptor?.baseArrayLayer??0);return view;};
            this.depth.createView=descriptor=>{this.viewCreations.depth++;const view=depthView(descriptor);this.depthViews.add(view);return view;};
            // Quest 149 compositor color handles report these three getters as zero.
            // Shadow only JS metadata; createView/readback still use the real GPUTexture.
            this.opaqueMetadata=bindings.length===2;
            if(this.opaqueMetadata)for(const name of ['mipLevelCount','sampleCount','usage'])Object.defineProperty(this.color,name,{configurable:true,value:0});
            return this.layer={textureWidth:width,textureHeight:height,textureArrayLength:2,fixedFoveation:bindings.length===2?null:0};
        }
        getViewSubImage(layer,view) {
            if(layer!==this.layer)throw new Error('Unknown GPU projection layer');
            const index=view.eye==='right'?1:0;this.subimages.push(index);
            return {colorTexture:this.color,depthStencilTexture:this.depth,
                viewport:{x:0,y:0,width,height},
                getViewDescriptor:()=>({dimension:'2d',baseArrayLayer:index,arrayLayerCount:1})};
        }
        async pixels(index) {
            const bytesPerRow=Math.ceil(width*4/256)*256;
            const buffer=this.device.createBuffer({size:bytesPerRow*height,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try {
                const encoder=this.device.createCommandEncoder();
                encoder.copyTextureToBuffer({texture:this.color,origin:[0,0,index]},{buffer,bytesPerRow,rowsPerImage:height},[width,height,1]);
                this.device.queue.submit([encoder.finish()]);await buffer.mapAsync(GPUMapMode.READ);
                const padded=new Uint8Array(buffer.getMappedRange()),data=new Uint8ClampedArray(width*height*4);
                for(let y=0;y<height;y++)data.set(padded.subarray(y*bytesPerRow,y*bytesPerRow+width*4),y*width*4);
                if(this.options.colorFormat.startsWith('bgra'))for(let i=0;i<data.length;i+=4)[data[i],data[i+2]]=[data[i+2],data[i]];
                return new ImageData(data,width,height);
            } finally {buffer.destroy();}
        }
        async checkValidation(test) {
            if(this.scopeOpen){this.scopeOpen=false;const error=await this.device.popErrorScope();if(error)validationErrors.push(String(error));}
            test.assert(validationErrors.length===0,'GPU rendering has no validation errors',validationErrors);
        }
        async depthPixels(index) {
            const bytesPerRow=Math.ceil(width*4/256)*256;
            const buffer=this.device.createBuffer({size:bytesPerRow*height,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
            try {
                const encoder=this.device.createCommandEncoder();
                encoder.copyTextureToBuffer({texture:this.depth,origin:[0,0,index],aspect:'depth-only'},{buffer,bytesPerRow,rowsPerImage:height},[width,height,1]);
                this.device.queue.submit([encoder.finish()]);await buffer.mapAsync(GPUMapMode.READ);
                const padded=new Float32Array(buffer.getMappedRange()),data=new Float32Array(width*height);
                for(let y=0;y<height;y++)data.set(padded.subarray(y*bytesPerRow/4,y*bytesPerRow/4+width),y*width);
                return data;
            } finally {buffer.destroy();}
        }
        destroy(){this.color?.destroy();this.depth?.destroy();}
    };
}
